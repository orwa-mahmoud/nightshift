//! `ns start-helper`: hand one item of a running shift to a helper worker, or to its reviewer.
//! One verdict per line; a refusal is followed by its repair. Exit 0 started, 1 refused, 2 usage.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::leaving::Why;
use nightshift_domain::punch::{items, ItemState};
use nightshift_domain::team::Team;
use nightshift_domain::worker_choice::launch_choice;
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::{
    control, gate_usage, helpers, hosts, prefs, receipts, records, recovery, shift_log,
    shift_records, usage, work_target, worker, workspace,
};

const USAGE: &str = include_str!("../../usage/start-helper.txt");

/// The role of a run that builds one item, as its name carries it.
const HELPER_ROLE: &str = nightshift_domain::run_records::BUILDER;

#[derive(Default)]
struct Opts {
    project: PathBuf,
    item: String,
    host: String,
    parent: String,
    review: bool,
    /// The lane of the item's several attempts this helper works, from 1; 0 for none.
    attempt: u32,
    /// The lane this helper judges the item's attempts in, from 1; 0 for none.
    judge: u32,
    model: String,
    effort: String,
    worker: String,
    /// The agent id of a subagent of the coordinator's own session that works the item.
    subagent: String,
    extra: Vec<String>,
}

/// Removes the helper's worktree at `wt`, through the checkout `co` when it is there.
fn remove_worktree(co: &Path, wt: &str) {
    if co.as_os_str().is_empty() || !co.is_dir() {
        remove(Path::new(wt));
        return;
    }
    git(co, &["worktree", "remove", "--force", wt]);
    if Path::new(wt).exists() {
        remove(Path::new(wt));
    }
    git(co, &["worktree", "prune"]);
}

/// Deletes the helper's `branch` in the checkout `co` when it has no commit past `base` and is
/// not checked out; answers the branch when it is kept because it has one.
fn drop_branch(co: &Path, branch: String, base: &str) -> String {
    let tip = git(
        co,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .unwrap_or_default();
    let current = git(co, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default();
    if !tip.is_empty() && tip == base && branch != current {
        git(co, &["branch", "-D", &branch]);
        return String::new();
    }
    if tip.is_empty() {
        String::new()
    } else {
        branch
    }
}

impl Opts {
    /// Keeps the value of a valued flag in the option it names.
    fn set(&mut self, flag: &str, v: String) {
        match flag {
            "--project" => self.project = PathBuf::from(v),
            "--item" => self.item = v,
            "--host" => self.host = v,
            "--run" => self.parent = v,
            "--model" => self.model = v,
            "--effort" => self.effort = v,
            "--subagent" => self.subagent = v,
            _ => self.worker = v,
        }
    }

    /// The role this helper runs as, as its folder and run name spell it.
    fn role(&self) -> String {
        use nightshift_domain::run_records::HelperRole;
        if self.review {
            HelperRole::Review
        } else if self.attempt > 0 {
            HelperRole::Attempt(self.attempt)
        } else if self.judge > 0 {
            HelperRole::Judge(self.judge)
        } else {
            HelperRole::Helper
        }
        .word()
    }

    /// Whether the role reads and reports without changing the work: a reviewer or a judge.
    fn reads_only(&self) -> bool {
        self.review || self.judge > 0
    }

    /// The flag that names the role again on a retry.
    fn role_flag(&self) -> String {
        if self.review {
            " --review".to_owned()
        } else if self.attempt > 0 {
            format!(" --attempt {}", self.attempt)
        } else if self.judge > 0 {
            format!(" --judge {}", self.judge)
        } else {
            String::new()
        }
    }
}

fn usage_error(message: &str) -> u8 {
    eprintln!("start-helper: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let o = parse_flags(args)?;
    if o.item.is_empty()
        || !o
            .item
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err(usage_error(
            "--item needs the item id, the letters and digits of its <!-- id: --> comment",
        ));
    }
    if u8::from(o.review) + u8::from(o.attempt > 0) + u8::from(o.judge > 0) > 1 {
        return Err(usage_error(
            "--review, --attempt and --judge name three different roles; pass one",
        ));
    }
    check_worker(&o)?;
    if !o.subagent.is_empty() {
        if o.host != "claude" {
            return Err(usage_error(
                "--subagent names a Claude Code subagent; pass --host claude",
            ));
        }
        if !o.extra.is_empty() {
            return Err(usage_error(
                "a subagent is already running; arguments after -- are not used",
            ));
        }
        if !o
            .subagent
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(usage_error(
                "--subagent needs the agent id the Agent tool returned",
            ));
        }
    }
    Ok(o)
}

/// The options the arguments set, as given; the exit status when they ask for the usage or are
/// not ones the verb takes.
fn parse_flags(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::host_project(),
        ..Opts::default()
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--attempt" | "--judge" => {
                let lane = args
                    .get(i + 1)
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|n| (1..=999).contains(n));
                let Some(lane) = lane else {
                    return Err(usage_error(&format!("{a} needs the lane's number, from 1")));
                };
                if a == "--attempt" {
                    o.attempt = lane;
                } else {
                    o.judge = lane;
                }
                i += 2;
            }
            "--project" | "--item" | "--host" | "--run" | "--model" | "--effort" | "--worker"
            | "--subagent" => {
                let Some(v) = args.get(i + 1).cloned() else {
                    return Err(usage_error(&format!("{a} needs a value")));
                };
                o.set(a, v);
                i += 2;
            }
            "--review" => {
                o.review = true;
                i += 1;
            }
            "--" => {
                o.extra = args[i + 1..].to_vec();
                break;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            _ => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
    }
    Ok(o)
}

/// Checks who runs the helper: a host Nightshift knows, or a custom worker, which takes no host,
/// model, effort or extra arguments.
fn check_worker(o: &Opts) -> Result<(), u8> {
    if o.worker.is_empty() {
        if hosts::known(&o.host) {
            return Ok(());
        }
        return Err(usage_error(&super::unknown_host()));
    }
    if !o.host.is_empty() {
        return Err(usage_error("--worker and --host cannot both be set"));
    }
    if !worker::custom_name_ok(&o.worker) {
        return Err(usage_error("--worker needs the name from workers.custom"));
    }
    if !o.model.is_empty() || !o.effort.is_empty() || !o.extra.is_empty() {
        return Err(usage_error("a custom worker runs the command in rules.json; --model, --effort and extra arguments are not added"));
    }
    Ok(())
}

fn ok(line: &str) {
    println!("ok {line}");
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn remove(path: &Path) {
    let gone = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = gone {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("start-helper: {} was not removed: {e}", path.display());
        }
    }
}

/// One shell word, as bash's `%q` writes it.
fn quoted(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_owned();
    }
    arg.chars().fold(String::new(), |mut out, c| {
        if !(c.is_ascii_alphanumeric() || "_./:=@%+,-".contains(c)) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// The helper being started, and what it takes back when a step fails.
struct Helper<'a> {
    o: &'a Opts,
    parent: Site,
    site: Site,
    name: String,
    /// The item's line in the punch list, which names its receipt.
    label: String,
    dir: PathBuf,
    resume: bool,
    model: String,
    effort: String,
}

impl Helper<'_> {
    fn worktree_field(&self, key: &str) -> String {
        self.site
            .path("shift-worktree")
            .and_then(|r| records::field(&r, key))
            .unwrap_or_default()
    }

    /// Take back the run folder, its worktree, and its branch when that has no commit of its
    /// own. A resumed helper keeps everything. Returns a branch kept because it has a commit.
    fn undo(&self) -> String {
        if self.resume {
            if let Some(armed) = self.site.path("armed") {
                remove(&armed);
            }
            return String::new();
        }
        let (wt, branch, base, checkout) = (
            self.worktree_field("path"),
            self.worktree_field("branch"),
            self.worktree_field("base"),
            self.worktree_field("checkout"),
        );
        let ws = self.site.workspace().display().to_string();
        let co = Path::new(&checkout);
        if !wt.is_empty() && wt != ws && wt != checkout && Path::new(&wt).exists() {
            remove_worktree(co, &wt);
        }
        let kept = if co.is_dir() && !branch.is_empty() && !base.is_empty() {
            drop_branch(co, branch, &base)
        } else {
            String::new()
        };
        remove(&self.dir);
        if let Some(up) = self.dir.parent() {
            if fs::read_dir(up).is_ok_and(|mut e| e.next().is_none()) {
                remove(up);
            }
        }
        kept
    }

    /// Whether the helper already there ended and left no work.
    fn spent(&self) -> bool {
        if !nightshift_infra::state_dir::is_plain_folder(&self.dir) || self.site.is_live() {
            return false;
        }
        let (wt, branch, base, checkout) = (
            self.worktree_field("path"),
            self.worktree_field("branch"),
            self.worktree_field("base"),
            self.worktree_field("checkout"),
        );
        if !wt.is_empty()
            && Path::new(&wt).is_dir()
            && git(Path::new(&wt), &["status", "--porcelain"]).is_some_and(|s| !s.is_empty())
        {
            return false;
        }
        if branch.is_empty() || checkout.is_empty() || !Path::new(&checkout).is_dir() {
            return true;
        }
        let tip = git(
            Path::new(&checkout),
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .unwrap_or_default();
        tip.is_empty() || tip == base
    }

    /// The agent, model and effort it runs on, as a `Worker:` line writes them.
    fn seat_words(&self) -> String {
        nightshift_domain::worker_seats::render(&nightshift_domain::worker_seats::Seat::Host {
            host: self.o.host.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
        })
    }

    fn log(&self, line: &str) {
        if let Err(e) = shift_log::append(&self.parent, line) {
            eprintln!("start-helper: the shift log was not written: {e}");
        }
    }

    fn retry(&self) -> String {
        let o = self.o;
        let mut cmd = if o.worker.is_empty() {
            format!(
                "ns start-helper --item {} --host {}",
                quoted(&o.item),
                quoted(&o.host)
            )
        } else {
            format!(
                "ns start-helper --item {} --worker {}",
                quoted(&o.item),
                quoted(&o.worker)
            )
        };
        cmd.push_str(&o.role_flag());
        for (flag, v) in [("--model", &self.model), ("--effort", &self.effort)] {
            if !v.is_empty() {
                cmd.push(' ');
                cmd.push_str(flag);
                cmd.push(' ');
                cmd.push_str(&quoted(v));
            }
        }
        cmd.push_str(" --");
        for a in &o.extra {
            cmd.push(' ');
            cmd.push_str(&quoted(a));
        }
        cmd
    }
}

/// The parent shift, checked: a run that keeps runs, on shift, not a helper, with no stop order.
fn parent_site(o: &Opts) -> Result<Site, u8> {
    let Ok(ws) = workspace::workspace_root(&o.project) else {
        return Err(super::refuse(
            &format!("workspace no workspace at {}", o.project.display()),
            Some("run Setup in the project first"),
        ));
    };
    let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
    if !nightshift_infra::state_dir::is_plain_folder(&ns) {
        return Err(super::refuse(
            &format!("workspace no .nightshift/ at {}", ws.display()),
            Some("run Setup in the project first"),
        ));
    }
    let named = (!o.parent.is_empty()).then(|| o.parent.clone());
    let probe = Site::open(&ws, None).map_err(|_| {
        super::refuse(
            &format!("workspace no .nightshift/ at {}", ws.display()),
            Some("run Setup in the project first"),
        )
    })?;
    if !probe.keeps_shifts() {
        return Err(super::refuse("layout this workspace keeps one shift at a time", Some("preview the move to run folders with ns migrate-state, make it with --apply, then run this again")));
    }
    let site = Site::choose(&ws, named).map_err(|e| {
        super::refuse(
            &format!("run {e}"),
            Some("name the shift that hands the item out with --run or NIGHTSHIFT_RUN"),
        )
    })?;
    let parent = site.selected_shift().unwrap_or_default();
    if site.layout().helper_field(&parent, "parent").is_some() {
        return Err(super::refuse(
            &format!("run {parent} is itself a helper"),
            Some("hand items out from the shift that started it"),
        ));
    }
    if !site.is_live() {
        return Err(super::refuse(
            &format!("run {parent} is not on shift"),
            Some("start the shift first; a helper works an item of a running shift"),
        ));
    }
    if site.path("stop").is_some_and(|s| s.exists()) {
        return Err(super::refuse(
            &format!("stop a stop-work order is in place for {parent}, so no helper starts"),
            Some("start the shift again first"),
        ));
    }
    Ok(site)
}

/// The model and effort this role runs with: the command's, else the role's in the rules.
fn role_choice(site: &Site, o: &Opts) -> Result<(String, String), u8> {
    let key = if o.reads_only() {
        "reviewer"
    } else {
        nightshift_domain::run_records::BUILDER
    };
    let role = |field: &str| {
        let v = prefs::pref(
            site,
            nightshift_domain::rules::AGENTS_BLOCK,
            &format!("{key}.{field}"),
        );
        if v == "null" {
            String::new()
        } else {
            v
        }
    };
    let model = if o.model.is_empty() {
        role("model")
    } else {
        o.model.clone()
    };
    let effort = if o.effort.is_empty() {
        role("effort")
    } else {
        o.effort.clone()
    };
    if !model.is_empty() || !effort.is_empty() {
        if let Err(e) = launch_choice(
            &nightshift_infra::hosts::spelling(&o.host),
            &model,
            &effort,
            &o.extra,
        ) {
            return Err(super::refuse(
                &format!("worker {e}"),
                Some("change the model or the effort, then run this again"),
            ));
        }
    }
    Ok((model, effort))
}

/// An ended helper with work is resumed in place: its ending and stop order lifted, armed again.
fn resume(h: &mut Helper, running: &str) -> Result<(), u8> {
    if h.site.is_live() {
        return Err(super::refuse(
            &format!("helper {} already exists", h.name),
            Some(running),
        ));
    }
    let Some(rel) = nightshift_domain::layout::shift_dir(h.site.state(), &h.name) else {
        return Err(super::refuse(
            &format!("helper {} already exists", h.name),
            Some(running),
        ));
    };
    h.resume = true;
    let lock_dir = h
        .site
        .state()
        .root()
        .join(rel)
        .join(nightshift_domain::layout::RUNTIME_FOLDER)
        .join(".resume-lock");
    let Some(held) = PidLock::acquire(&lock_dir, 20) else {
        h.resume = false;
        return Err(super::refuse(
            &format!("helper {} could not claim its run folder", h.name),
            Some("check its status and try again"),
        ));
    };
    if h.site.is_live() {
        drop(held);
        h.resume = false;
        return Err(super::refuse(
            &format!("helper {} already exists", h.name),
            Some(running),
        ));
    }
    for key in ["ended", "stop"] {
        if let Some(p) = h.site.path(key) {
            remove(&p);
        }
    }
    let armed = h.site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        drop(held);
        h.resume = false;
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    drop(held);
    Ok(())
}

/// The helper's run folder, made or resumed, and its record written.
fn claim(h: &mut Helper, legacy: &Path) -> Result<(), u8> {
    let running = "check its status; a helper that is still running is left as it is";
    // A worker that crashed ended nothing: its run is closed first, so the item can go on.
    if nightshift_infra::helpers::abandoned(&h.parent, &h.name) {
        nightshift_infra::helpers::left(&h.site, Why::Crashed, None);
        h.log(&format!(
            "helper {} ended without clocking out; its item is handed out again",
            h.name
        ));
        if !nightshift_infra::shift_end::end(&h.site, "its worker ended early") {
            return Err(super::refuse(
                &format!("helper {} ended early and could not be closed", h.name),
                Some("run ns doctor, then run this again"),
            ));
        }
    }
    if h.spent() {
        h.undo();
        ok(&format!(
            "helper {} already done - it had ended with no work; cleared it to start again",
            h.name
        ));
    }
    let exists = |p: &Path| fs::symlink_metadata(p).is_ok();
    if exists(&h.dir) || exists(legacy) {
        resume(h, running)?;
    }
    if !h.resume {
        make_run_dir(h, running)?;
    }
    let record = h.site.path("helper").unwrap_or_default();
    let text = record_text(h);
    let written = record
        .parent()
        .is_some_and(|d| fs::create_dir_all(d).is_ok())
        && nightshift_infra::write::replace(&record, &text).is_ok();
    if !written {
        h.undo();
        return Err(super::refuse(
            &format!(
                "helper could not write its record {}",
                h.site.name("helper")
            ),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    Ok(())
}

/// Makes the helper's new run folder; one another start made first is refused as `running`.
fn make_run_dir(h: &Helper, running: &str) -> Result<(), u8> {
    if let Some(up) = h.dir.parent() {
        if fs::create_dir_all(up).is_err() {
            return Err(super::refuse(
                &format!("helper could not make {}", up.display()),
                Some("check that .nightshift/ is writable, then run this again"),
            ));
        }
    }
    let Err(e) = fs::create_dir(&h.dir) else {
        return Ok(());
    };
    if fs::symlink_metadata(&h.dir).is_ok() {
        return Err(super::refuse(
            &format!("helper {} already exists", h.name),
            Some(running),
        ));
    }
    Err(super::refuse(
        &format!("helper could not make {}: {e}", h.dir.display()),
        Some("check that .nightshift/ is writable, then run this again"),
    ))
}

/// The helper's record: its parent run and item, its role when it is not a plain helper, the
/// seat that works its lane, and its custom worker.
fn record_text(h: &Helper) -> String {
    let mut text = format!(
        "parent={}\nitem={}\n",
        h.parent.selected_shift().unwrap_or_default(),
        h.o.item
    );
    let role = h.o.role();
    if role != HELPER_ROLE {
        text.push_str("role=");
        text.push_str(&role);
        text.push('\n');
    }
    if h.o.attempt > 0 || h.o.judge > 0 {
        // Who works the lane, for the record of the item's attempts.
        let seat = if h.o.worker.is_empty() {
            h.seat_words()
        } else {
            h.o.worker.clone()
        };
        text.push_str("seat=");
        text.push_str(&seat);
        text.push('\n');
    }
    if !h.o.worker.is_empty() {
        text.push_str("worker=");
        text.push_str(&h.o.worker);
        text.push('\n');
    }
    text
}

/// The helper's worktree, made by the Start worktree phase from the parent's current commit.
fn worktree(h: &Helper) -> Result<PathBuf, u8> {
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .args(["start-preflight", "--project"])
        .arg(h.site.workspace())
        .args(["--phase", "worktree"])
        .env("NIGHTSHIFT_RUN", &h.name)
        .stdin(Stdio::null())
        .output();
    let (good, text) = match out {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, e.to_string()),
    };
    for line in text.lines() {
        if ["warn ", "refuse ", "explain ", "repair ", "ok worktree "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            println!("{line}");
        }
    }
    if !good {
        h.undo();
        return Err(super::refuse(
            "worktree the helper has no worktree",
            Some("fix what the worktree step named, then run this again"),
        ));
    }
    let Ok(work) = work_target::work_target(&h.site) else {
        h.undo();
        return Err(super::refuse(
            "worktree the helper's work target cannot be resolved",
            Some("run ns doctor, then run this again"),
        ));
    };
    if work_target::work_target(&h.parent).ok().as_ref() == Some(&work) {
        h.undo();
        let parent = h.parent.selected_shift().unwrap_or_default();
        return Err(super::refuse(
            &format!("worktree {parent} works without a worktree of its own, so a helper would write the same files"),
            Some("set shift.isolation to worktree in the run's rules file and start the shift again, or work the item in the shift itself"),
        ));
    }
    Ok(work)
}

fn prompt(h: &Helper) -> String {
    let (name, item) = (&h.name, &h.o.item);
    let parent = h.parent.selected_shift().unwrap_or_default();
    if h.o.attempt > 0 {
        let lane = h.o.attempt;
        let begin = if h.resume {
            format!("resuming attempt {lane} at item {item}. Continue from the work already in this worktree, commits and uncommitted files included; do not start over")
        } else {
            format!("attempt {lane} at item {item}, one of several made apart from each other")
        };
        return format!("Nightshift attempt: you are run {name}, a helper of the shift {parent}, {begin}. As the Helpers section of the nightshift skill says under Several attempts: read the item with ns punch-list item {item}, work it fully in this worktree and commit on this branch. Do not write the item's receipt and never tick it: write your own account, what you built, the checks you ran with their results and what you did not verify, to the file ns attempts account --item {item} --lane {lane} prints. Then stop.");
    }
    if h.o.judge > 0 {
        let lane = h.o.judge;
        return format!("Nightshift judge: you are run {name}, judge {lane} of the attempts at item {item} of the shift {parent}, as the Helpers section of the nightshift skill says under Several attempts. Read the item with ns punch-list item {item} and list the attempts with ns attempts show --item {item}: each has a branch and its own account. Compare them against the item's criteria, checks and evidence, reading each branch's changes. Change no file of the work and make no commit. Record your verdict with ns attempts judge --item {item} --recommend --take <attempt> [--with <attempts>] --by \"judge {lane}\" --why \"<your reasons>\", then stop.");
    }
    // The shift's own records are outside the helper's worktree, so it is told where they are.
    let receipt = format!(
        "write the item's receipt in the file {}",
        receipts::path(&h.parent, &h.label, Some(item)).display()
    );
    let snags = h.parent.path("snag-log").unwrap_or_default();
    let snags = snags.display();
    match (h.o.review, h.resume) {
        (false, false) => format!("Nightshift helper: you are run {name}, a helper of the shift {parent}. Work only item {item} of its punch list, in this worktree, as the Helpers section of the nightshift skill says: read it with ns punch-list item {item}, commit on this branch, {receipt}, never tick it, then stop."),
        (false, true) => format!("Nightshift helper: you are run {name}, a helper of the shift {parent}, resuming item {item}. Continue from the work already in this worktree, commits and uncommitted files included; do not start over. As the Helpers section of the nightshift skill says: read the item with ns punch-list item {item}, commit on this branch, {receipt}, never tick it, then stop."),
        (true, false) => format!("Nightshift reviewer: you are run {name}, the reviewer of item {item} of the shift {parent}, as the Helpers section of the nightshift skill says. Read the item with ns punch-list item {item}, the changes that made it in this worktree, its receipt and any evidence. Change no file and make no commit. Append each finding, or that you found none, to the shift's snag log, {snags}, then stop."),
        (true, true) => format!("Nightshift reviewer: you are run {name}, the reviewer of item {item} of the shift {parent}, resuming that review, as the Helpers section of the nightshift skill says. Continue from what is already in this worktree. Read the item with ns punch-list item {item}, the changes that made it in this worktree, its receipt and any evidence. Change no file and make no commit. Append each finding, or that you found none, to the shift's snag log, {snags}, then stop."),
    }
}

/// Start the helper's worker: a custom one from the rules, or the host's headless CLI.
fn launch(
    h: &Helper,
    custom: Option<&worker::Custom>,
    work: &Path,
    scope: &str,
    program: &str,
) -> Result<u32, u8> {
    let o = h.o;
    let armed = h.site.path("armed").unwrap_or_default();
    let disarm = || remove(&armed);
    let exe = std::env::current_exe().unwrap_or_default();
    let parent = h.parent.selected_shift().unwrap_or_default();
    let text = prompt(h);
    if let Some(c) = custom {
        return worker::custom_launch(&h.site, &exe, c, work, &text, &parent).map_err(|_| {
            disarm();
            super::refuse(
                "worker the custom worker could not be started",
                Some(&format!(
                    "check that {} is on PATH; the helper's worktree {} is left as it is",
                    c.bin,
                    work.display()
                )),
            )
        });
    }
    let project_env = hosts::field(&o.host, "PROJECT_ENV").unwrap_or_default();
    let project_env = project_env.split_whitespace().next().unwrap_or("");
    let out = h.site.path("worker-output").unwrap_or_default();
    let spec = worker::Spec {
        ns: &exe,
        host: &o.host,
        work,
        project_env,
        output: &out,
        scope,
        prompt: &text,
        model: &h.model,
        effort: &h.effort,
        extra: &o.extra,
        env: &[],
        connection: "",
    };
    worker::start_background(&h.site, &spec).map_err(|e| {
        disarm();
        let (why, repair) = e.words(&o.host, program);
        super::refuse(
            &format!("worker {why}"),
            Some(&format!(
                "{repair}; the helper's worktree {} is left as it is",
                work.display()
            )),
        )
    })
}

/// A host CLI that exits at once never worked the item: it is cleared and refused.
fn settle(h: &Helper, pid: u32) -> Result<(), u8> {
    if nightshift_infra::worker::stays_up(pid) {
        return Ok(());
    }
    let out = h.site.path("worker-output").unwrap_or_default();
    let msg = worker::cli_text(&out);
    let (why, said) =
        nightshift_infra::helpers::leaving(1, &nightshift_infra::helpers::last_words(&out));
    nightshift_infra::helpers::left(&h.site, why, said);
    h.log(&format!("helper {} exited at once: {msg}", h.name));
    let verdict = format!("worker the {} CLI exited at once: {msg}", h.o.host);
    if h.resume {
        h.undo();
        return Err(super::refuse(&verdict, Some(&format!("the worktree and branch were left as they are; read the message and the CLI's --help, add the option after --, and retry: {}", h.retry()))));
    }
    let kept = h.undo();
    if !kept.is_empty() {
        return Err(super::refuse(
            &verdict,
            Some(&format!(
                "its branch {kept} has a commit of its own and was kept"
            )),
        ));
    }
    let punch = h
        .parent
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let retry = format!(
        "read the message and the CLI's --help, add the option after --, and retry: {}",
        h.retry()
    );
    let repair = nightshift_infra::helpers::taken_over_by(&punch, &h.o.item, &h.o.host)
        .map_or_else(|| retry.clone(), |fallback| format!("hand the item to its fallback: {fallback}; only when the message asks for an option, {retry}"));
    Err(super::refuse(&verdict, Some(&repair)))
}

/// The host program a helper's worker runs, at the launch scope; a custom worker has none.
fn host_program(h: &Helper, custom: Option<&worker::Custom>) -> Result<(String, String), u8> {
    let o = h.o;
    Ok(if custom.is_some() {
        (String::new(), String::new())
    } else {
        let scope = recovery::effective_scope(&h.parent, &o.host);
        let program = match worker::program(&h.parent, &o.host, &scope) {
            Ok(p) => p,
            Err(e) => {
                h.undo();
                return Err(super::refuse(
                    &format!("worker {e}"),
                    Some("work the item in the shift itself"),
                ));
            }
        };
        if hosts::on_path(&program).is_none() {
            h.undo();
            return Err(super::refuse(
                &format!("worker {program} is not installed or not on PATH"),
                Some(&format!(
                    "install and sign in to the {} CLI, or work the item in the shift itself",
                    o.host
                )),
            ));
        }
        (scope, program)
    })
}

/// A subagent of the coordinator's own session works the item: it is the helper's worker, recorded
/// as one, with nothing launched. It began when its transcript did, else now.
fn declare(h: &Helper, work: &Path) -> Result<(), u8> {
    let o = h.o;
    let began = helpers::transcript_of_subagent(&h.parent, &o.subagent)
        .and_then(|t| helpers::transcript_began(&t))
        .and_then(|at| {
            nightshift_infra::clock::local_time(at, nightshift_infra::clock::Precision::Second)
        })
        .unwrap_or_else(|| {
            nightshift_infra::clock::local_now(nightshift_infra::clock::Precision::Second)
        });
    let line = |key: &str, value: &str| {
        if value.is_empty() {
            String::new()
        } else {
            format!("{key}={value}\n")
        }
    };
    let record = format!(
        "host={}\nsubagent={}\n{}{}started={began}\n",
        o.host,
        o.subagent,
        line("model", &h.model),
        line("effort", &h.effort)
    );
    let result = h.site.path("worker-result").unwrap_or_default();
    if fs::write(&result, record).is_err() {
        return Err(super::refuse(
            &format!("worker-result could not write {}", result.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    let verb = if h.resume { "resumed" } else { "started" };
    h.log(&format!(
        "helper {} {verb} on item {} (subagent {}, worktree {}) · {}",
        h.name,
        o.item,
        o.subagent,
        work.display(),
        h.seat_words()
    ));
    ok(&format!(
        "subagent {} works {} in {}",
        o.subagent,
        h.name,
        work.display()
    ));
    Ok(())
}

/// A stop order that arrived while the worker started reaches it now; a host CLI that exited at
/// once is refused; a started worker is logged.
fn finish(h: &Helper, custom: bool, pid: u32, work: &Path) -> Result<(), u8> {
    let o = h.o;
    let stopped = h.parent.path("stop").is_some_and(|s| s.exists())
        || h.site.path("stop").is_some_and(|s| s.exists());
    if stopped {
        if let Err(e) = control::helper_stop(&h.parent, &h.name, "stopped with its shift") {
            eprintln!("start-helper: {e}");
        }
        return Err(super::refuse(
            &format!(
                "stop a stop-work order arrived while {} was starting, so it was stopped",
                h.name
            ),
            Some("start the shift again before handing items out"),
        ));
    }
    let verb = if h.resume { "resumed" } else { "started" };
    // Written before the worker has settled: one that leaves at once has still held the item.
    h.log(&format!(
        "helper {} {verb} on item {} (pid {pid}, worktree {}){}",
        h.name,
        o.item,
        work.display(),
        if custom {
            format!(" · {}", o.worker)
        } else {
            format!(" · {}", h.seat_words())
        }
    ));
    if !custom {
        settle(h, pid)?;
    }
    ok(&format!(
        "worker started for {} (pid {pid}) in {}",
        h.name,
        work.display()
    ));
    if h.resume {
        ok(&format!("resumed {} in its worktree", h.name));
    }
    Ok(())
}

/// Refuses a helper beyond what the punch list's `Helpers:` line allows: more at once than it says,
/// or more of one agent than it names. An agent the line does not name is an item's own choice or
/// its fallback, and counts in the total alone, as does whoever takes an item over from one that
/// dropped out.
fn room_for(h: &Helper, list: &str) -> Result<(), u8> {
    let Some(allowed) = Team::of(list).helpers else {
        return Ok(());
    };
    if h.o.role() != HELPER_ROLE {
        return Ok(());
    }
    if allowed.at_once == 0 {
        return Err(super::refuse(
            "helpers this run works without helpers, as its Helpers line says",
            Some("work the item in the shift itself"),
        ));
    }
    let parent = h.parent.selected_shift().unwrap_or_default();
    let prefix = format!("{parent}-{HELPER_ROLE}-");
    let working: Vec<String> = helpers::of(&h.parent, &parent)
        .into_iter()
        .filter(|name| name.starts_with(&prefix) && *name != h.name)
        .filter(|name| helpers::running(&h.parent, name))
        .collect();
    let full = |words: &str| {
        Err(super::refuse(
            &format!("helpers {words}, as the run's Helpers line says"),
            Some("keep working; start it when one of them ends, which ns status shows"),
        ))
    };
    let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    if count(working.len()) >= allowed.at_once {
        return full(&format!(
            "{} of at most {} are working",
            working.len(),
            allowed.at_once
        ));
    }
    let log = h
        .parent
        .path("shift-log")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    if helpers::dropped_out(&log, &h.name) {
        return Ok(());
    }
    let Some(wanted) = allowed.wanted(&h.o.host, &h.model) else {
        return Ok(());
    };
    let field =
        |name: &str, key: &str| helpers::worker_result(&h.parent, name, key).unwrap_or_default();
    let same = working
        .iter()
        .filter(|name| {
            field(name, "host") == h.o.host
                && allowed.same_seat(&h.o.host, &h.model, &field(name, "model"))
        })
        .count();
    if count(same) >= wanted {
        let seat =
            nightshift_domain::worker_seats::render(&nightshift_domain::worker_seats::Seat::Host {
                host: h.o.host.clone(),
                model: h.model.clone(),
                effort: String::new(),
            });
        return full(&format!("{same} of {wanted} on {seat} are working"));
    }
    Ok(())
}

fn start(o: &Opts) -> Result<(), u8> {
    let parent = parent_site(o)?;
    let parent_run = parent.selected_shift().unwrap_or_default();
    let list = parent
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let Some(label) = items(&list)
        .into_iter()
        .find(|i| i.state == ItemState::Open && i.id == o.item)
        .map(|i| i.label)
    else {
        return Err(super::refuse(
            &format!(
                "item no open item with id {} in {}",
                o.item,
                parent.name("punch-list")
            ),
            Some("pass the id of an open item, from its <!-- id: --> comment"),
        ));
    };
    let custom = if o.worker.is_empty() {
        None
    } else {
        Some(worker::custom_load(&parent, &o.worker).map_err(|e| {
            super::refuse(&format!("worker {e}"), Some("define it under workers.custom in rules.json, or work the item in the shift itself"))
        })?)
    };
    let (model, effort) = if custom.is_some() {
        (String::new(), String::new())
    } else {
        role_choice(&parent, o)?
    };
    let role = o.role();
    let name = format!("{parent_run}-{role}-{}", o.item);
    if !nightshift_domain::layout::shift_name_ok(&name) {
        return Err(super::refuse(
            &format!("helper {name} is not a run folder name"),
            None,
        ));
    }
    let Some(parent_rel) = nightshift_domain::layout::shift_dir(parent.state(), &parent_run) else {
        return Err(super::refuse(
            &format!("run {parent_run} has no folder"),
            Some("start the shift first; a helper works an item of a running shift"),
        ));
    };
    let ns = parent.state().root().to_path_buf();
    let mut h = Helper {
        o,
        site: parent.for_shift(&name),
        dir: ns
            .join(&parent_rel)
            .join(nightshift_domain::layout::AGENTS_FOLDER)
            .join(format!("{role}-{}", o.item)),
        parent,
        name,
        label,
        resume: false,
        model,
        effort,
    };
    room_for(&h, &list)?;
    let legacy = ns
        .join(nightshift_domain::layout::SHIFTS_FOLDER)
        .join(&h.name);
    claim(&mut h, &legacy)?;
    let launched = if o.subagent.is_empty() {
        Some(host_program(&h, custom.as_ref())?)
    } else {
        None
    };
    ok(&format!("helper {}", h.name));
    let work = worktree(&h)?;
    let armed = h.site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    if shift_records::receipts_enabled(&h.site)
        && (gate_usage::mark_arm(&h.site, &[]).is_err()
            || usage::set_active(&h.site, Some(&h.label)).is_err())
    {
        h.log(&format!("helper {}: its usage could not be armed, so item {}'s receipt will not show its time and tokens", h.name, o.item));
    }
    let Some((scope, program)) = launched else {
        return declare(&h, &work);
    };
    let pid = launch(&h, custom.as_ref(), &work, &scope, &program)?;
    finish(&h, custom.is_some(), pid, &work)
}

/// `ns start-helper --project DIR --item ID --host HOST|--worker NAME [--run PARENT] [--review]
/// [--model NAME] [--effort LEVEL] [-- CLI-arg...]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    match start(&o) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
