//! `ns start-run`: start a named plan as a run of its own, in this conversation or in the
//! background. One verdict per line; a refusal is followed by its repair.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::naming::slug;
use nightshift_domain::plan::owner_template;
use nightshift_domain::punch::{self, shift_name, ItemState};
use nightshift_domain::run_choices::Choices;
use nightshift_domain::team::Team;
use nightshift_domain::worker_choice::launch_choice;
use nightshift_domain::worker_seats::{render, Seat};
use nightshift_infra::process::{recorded, Alive};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::{
    archive, clock, hosts, lease, plan_record, policy_write, records, recovery, rules_check, runs,
    scaffold, shift_log, trail, work_target, worker, workspace,
};

const USAGE: &str = include_str!("../../usage/start-run.txt");

/// What the caller asked for.
#[derive(Default)]
struct Opts {
    project: PathBuf,
    plan: String,
    background: bool,
    host: String,
    settings: String,
    branch: String,
    model: String,
    effort: String,
    extra: Vec<String>,
}

fn usage_error(message: &str) -> u8 {
    eprintln!("start-run: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::host_project(),
        ..Opts::default()
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let slot = match a {
            "--model" => Some(&mut o.model),
            "--effort" => Some(&mut o.effort),
            "--plan" => Some(&mut o.plan),
            "--host" => Some(&mut o.host),
            "--settings" => Some(&mut o.settings),
            "--branch" => Some(&mut o.branch),
            _ => None,
        };
        if let Some(slot) = slot {
            let Some(v) = args.get(i + 1) else {
                return Err(usage_error(&format!("{a} needs a value")));
            };
            v.clone_into(slot);
            i += 2;
            continue;
        }
        match a {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage_error("--project needs a value"));
                };
                o.project = PathBuf::from(v);
                i += 2;
            }
            "--background" => {
                o.background = true;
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
    o.plan = o.plan.replace(['\r', '\n'], "");
    if o.plan.trim().is_empty() {
        return Err(usage_error("--plan is required"));
    }
    if !o.host.is_empty() && !hosts::known(&o.host) {
        return Err(usage_error(&super::unknown_host()));
    }
    Ok(o)
}

/// A refusal: the verdict, its repair, and the exit status 1.
fn ok(line: &str) {
    println!("ok {line}");
}

fn warn(line: &str) {
    println!("warn {line}");
}

fn first_line(path: &Path) -> String {
    path.is_file()
        .then(|| records::first_line(path))
        .flatten()
        .unwrap_or_default()
}

fn write_line(path: &Path, value: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, format!("{value}\n"))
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

struct Run<'a> {
    o: &'a Opts,
    site: Site,
    name: String,
    key: String,
    plan_file: PathBuf,
    staged: bool,
    snapshot: String,
    unstaged: bool,
    /// The run works an older revision of the plan than the one in staging, which therefore stays.
    behind: bool,
}

impl Run<'_> {
    fn ns(&self) -> &Path {
        self.site.state().root()
    }

    /// One Start preflight phase for this run, its verdicts relayed. `None` on a refusal.
    fn phase(&self, name: &str) -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        let mut cmd = Command::new(exe);
        cmd.arg("start-preflight")
            .arg("--project")
            .arg(self.site.workspace());
        if name == "preflight" {
            cmd.args(["--host", &self.o.host]);
        } else {
            cmd.args(["--phase", name]);
        }
        let out = cmd
            .env("NIGHTSHIFT_RUN", &self.name)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for line in text.lines() {
            let relayed = ["warn ", "refuse ", "explain ", "repair "]
                .iter()
                .any(|p| line.starts_with(p))
                || (name == "worktree" && line.starts_with("ok worktree "));
            if relayed {
                println!("{line}");
            }
        }
        out.status.success().then_some(text)
    }

    /// The plan leaves staging once the run holds everything it needs. A plan the team shares
    /// stays where teammates read and edit it.
    fn unstage(&mut self) -> Result<(), u8> {
        if !self.staged {
            return Ok(());
        }
        if archive::site_shares(&self.site, "plans") {
            ok(&format!(
                "plan {} stays in {} as the team's record; the run works from its own copy",
                self.o.plan,
                self.site.name("plans")
            ));
            return Ok(());
        }
        if self.behind {
            return Ok(());
        }
        if fs::read_to_string(&self.plan_file).ok().as_deref() != Some(self.snapshot.as_str()) {
            warn(&format!(
                "plan {} changed while Start ran: the run works from the revision it read, and the newer one stays in {}",
                self.o.plan,
                self.site.name("plans")
            ));
            return Ok(());
        }
        if fs::remove_file(&self.plan_file).is_err() {
            return Err(super::refuse(
                &format!(
                    "plan could not take {} out of staging",
                    self.plan_file.display()
                ),
                Some("remove it by hand; the run already holds it"),
            ));
        }
        self.unstaged = true;
        ok(&format!("plan {} left staging", self.o.plan));
        if let Err(why) = trail::refresh(&self.site, &[]) {
            warn(&format!(
                "links the records that name this plan still point at its old place until ns pages runs: {why}"
            ));
        }
        Ok(())
    }

    /// The plan's record names who started this run, and from which revision.
    fn record_start(&self) {
        let Some(mut record) = plan_record::file(&self.site, &self.key) else {
            return;
        };
        if !self.staged {
            return;
        }
        let target = work_target::work_target(&self.site)
            .unwrap_or_else(|_| self.site.workspace().to_path_buf());
        let who = Command::new("git")
            .arg("-C")
            .arg(&target)
            .args(["config", "user.name"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).replace(['\r', '\n'], ""))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        if self.unstaged {
            match plan_record::take(&self.site, &self.key) {
                Ok(moved) => record = moved,
                Err(_) => warn(&format!(
                    "record the plan's record could not move from {}/{}.md to {}",
                    self.site.name("plan-records"),
                    self.key,
                    self.site.name("run-plan-record")
                )),
            }
        }
        let extras = [format!("run {}", self.name)];
        if plan_record::append(&record, &self.snapshot, "started", &who, &extras).is_ok() {
            ok(&format!("record started by {who}"));
        } else {
            let shown = record.strip_prefix(self.ns()).map_or_else(
                |_| record.display().to_string(),
                |r| r.display().to_string(),
            );
            warn(&format!(
                "record the start could not be written to .nightshift/{shown}"
            ));
        }
    }
}

/// The run a plan already went into in this clone, else a folder claimed for it now.
fn find_run(
    site: &Site,
    o: &Opts,
    key: &str,
    plan_file: &Path,
    staged: bool,
) -> Result<String, u8> {
    let shared = archive::site_shares(site, "receipts");
    let ns = site.state().root();
    for r in nightshift_domain::layout::runs(site.state()) {
        let Some(rel) = nightshift_domain::layout::run_dir(site.state(), &r) else {
            continue;
        };
        let f = ns.join(&rel).join("punch-list.md");
        if !is_plain_file(&f) {
            continue;
        }
        let local = site
            .table()
            .path_at(3, "shift-log")
            .and_then(|p| p.strip_prefix("runs/*/"))
            .and_then(|p| Path::new(p).parent())
            .is_some_and(|d| ns.join(&rel).join(d).is_dir());
        if shared && !local {
            continue;
        }
        if slug(&shift_name(&fs::read_to_string(&f).unwrap_or_default())) == key {
            return Ok(r);
        }
    }
    if !staged {
        return Err(super::refuse(
            &format!("plan no plan named {} in {}", o.plan, site.name("plans")),
            Some("list the waiting plans with ns plan-enter, or open the plan room to write one"),
        ));
    }
    let name = shift_name(&fs::read_to_string(plan_file).unwrap_or_default());
    let dir = runs::claim(site, &clock::today(), "unknown", &name).map_err(|_| {
        super::refuse(
            &format!(
                "run could not claim a run folder under {}/runs",
                ns.display()
            ),
            Some("check that .nightshift/ is writable, then run this again"),
        )
    })?;
    if !nightshift_infra::state_dir::is_plain_folder(&dir) {
        return Err(super::refuse(
            &format!("run {} is not a plain folder", dir.display()),
            Some("move it aside, then run this again"),
        ));
    }
    Ok(dir
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned()))
}

/// The process the run's lease names, when it is alive.
fn live_worker(site: &Site) -> Option<String> {
    lease::load(site)
        .filter(|l| !l.pid.is_empty() && recorded(&l.pid, &l.start) == Alive::Yes)
        .map(|l| l.pid)
}

fn opening(o: &Opts) -> Result<Site, u8> {
    if !o.model.is_empty() || !o.effort.is_empty() {
        if let Err(e) = launch_choice(
            &nightshift_infra::hosts::spelling(&o.host),
            &o.model,
            &o.effort,
            &o.extra,
        ) {
            return Err(super::refuse(
                &format!("worker {e}"),
                Some("change the model or the effort, then run this again"),
            ));
        }
    }
    let Ok(ws) = workspace::workspace_root(&o.project) else {
        return Err(super::refuse(
            &format!("workspace no workspace at {}", o.project.display()),
            Some("run Setup in the project first"),
        ));
    };
    let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
    let link = fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink());
    let site = (!link && ns.is_dir())
        .then(|| Site::open(&ws, None).ok())
        .flatten();
    let Some(site) = site else {
        return Err(super::refuse(
            &format!("workspace no .nightshift/ at {}", ws.display()),
            Some("run Setup in the project first"),
        ));
    };
    if !site.keeps_runs() {
        return Err(super::refuse(
            "layout this workspace keeps one shift at a time",
            Some("preview the move to run folders with ns migrate-state, make it with --apply, then run this again"),
        ));
    }
    if !o.settings.is_empty() {
        let problems = rules_check::member_problems(&site, &o.settings);
        if !problems.is_empty() {
            println!(
                "refuse settings {} cannot be selected for this run",
                o.settings
            );
            for p in problems {
                println!("explain {p}");
            }
            println!("repair fix the file, then run this again");
            return Err(1);
        }
    }
    if !o.branch.is_empty() {
        let ok_name = Command::new("git")
            .args(["check-ref-format", "--branch", &o.branch])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !ok_name {
            return Err(super::refuse(
                &format!("branch {} is not a branch name", o.branch),
                Some("pass a branch name Git accepts"),
            ));
        }
    }
    Ok(site)
}

/// The branch and the member settings the run works with, kept with its runtime files.
fn choices(r: &Run, live: Option<&str>) -> Result<(), u8> {
    let o = r.o;
    let branch_file = r.site.path("run-branch").unwrap_or_default();
    if let (Some(pid), false) = (live, o.branch.is_empty()) {
        same_branch(r, &branch_file, pid)?;
    }
    if let Some(pid) = live.filter(|_| o.background) {
        ok(&format!(
            "worker already running for {} (pid {pid})",
            r.name
        ));
        return Err(0);
    }
    if !o.branch.is_empty() {
        if write_line(&branch_file, &o.branch).is_err() {
            return Err(super::refuse(
                &format!("branch could not write {}", branch_file.display()),
                Some("check that .nightshift/ is writable, then run this again"),
            ));
        }
        ok(&format!("branch {}", o.branch));
    }
    let selected = member_settings(r)?;
    if !selected.is_empty() {
        ok(&format!(
            "settings settings/{selected}.json over the team's rules.json, for this run"
        ));
    }
    Ok(())
}

/// Checks that the branch asked for is the one the run's live worker (`pid`) already works on,
/// as `branch_file` records it.
fn same_branch(r: &Run, branch_file: &Path, pid: &str) -> Result<(), u8> {
    let recorded = first_line(branch_file);
    if recorded == r.o.branch {
        return Ok(());
    }
    let shown = if recorded.is_empty() {
        "the current checkout branch".to_owned()
    } else {
        recorded
    };
    Err(super::refuse(
        &format!(
            "branch run {} already works on {shown} (worker pid {pid})",
            r.name
        ),
        Some("start it again without --branch, or stop that worker first"),
    ))
}

/// The member settings the run uses: the ones it recorded, or the ones asked for, recorded now.
/// Asking for others than the run already uses is refused.
fn member_settings(r: &Run) -> Result<String, u8> {
    let o = r.o;
    let selection = r.site.path("member-settings").unwrap_or_default();
    let selected = first_line(&selection);
    if o.settings.is_empty() {
        return Ok(selected);
    }
    if !selected.is_empty() && selected != o.settings {
        return Err(super::refuse(
            &format!(
                "settings run {} already uses settings/{selected}.json",
                r.name
            ),
            Some("start it again without --settings, or file that run with Archive first"),
        ));
    }
    if selected.is_empty() && write_line(&selection, &o.settings).is_err() {
        return Err(super::refuse(
            &format!("settings could not write {}", selection.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    Ok(o.settings.clone())
}

/// The plan's punch list in the run, the scaffold, and the run's own worktree rule.
fn place(r: &mut Run) -> Result<(), u8> {
    place_punch_list(r)?;
    if let Err((_, message)) = scaffold::scaffold(&r.site, &[]) {
        let last = message.lines().last().unwrap_or("").to_owned();
        return Err(super::refuse(
            &format!("scaffold {last}"),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    let text = r
        .site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    own_rules(r, &text)
}

/// The run's folder inside the records, as the layout names it.
fn run_rel(r: &Run) -> String {
    nightshift_domain::layout::run_dir(r.site.state(), &r.name)
        .unwrap_or_else(|| format!("runs/{}", r.name))
}

/// A punch list without what a run adds to it: its items' ids and their ticks.
fn as_planned(text: &str) -> String {
    let line_of = |line: &str| match punch::box_state(line) {
        Some(_) => format!("- [ ]{}", &punch::without_id(line)[5..]),
        None => line.to_owned(),
    };
    text.trim_end()
        .lines()
        .map(line_of)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether the run has any work on record: an item closed, or a receipt.
fn is_worked(r: &Run, punch_text: &str) -> bool {
    punch::items(punch_text)
        .iter()
        .any(|item| item.state != ItemState::Open)
        || r.site
            .path("receipts")
            .and_then(|dir| fs::read_dir(dir).ok())
            .is_some_and(|mut entries| entries.next().is_some())
}

/// The plan as the run's own punch list reads it, with the run's own paths.
fn rendered(r: &Run) -> String {
    let ws = if archive::site_shares(&r.site, "receipts") {
        ".".to_owned()
    } else {
        r.site.workspace().display().to_string()
    };
    let rel = run_rel(r);
    let text = owner_template(&r.snapshot, &ws, Some(&format!("{ws}/.nightshift/{rel}")));
    match r.plan_file.parent() {
        Some(from) => trail::moved(&r.site, &text, from, &r.ns().join(&rel)),
        None => text,
    }
}

fn write_punch_list(punch: &Path, name: &str, text: &str) -> Result<(), u8> {
    nightshift_infra::write::replace(punch, text).map_err(|e| {
        super::refuse(
            &format!("punch-list could not write {name}: {e}"),
            Some("check that .nightshift/ is writable, then run this again"),
        )
    })
}

/// Writes the plan's punch list into the run. A run that already holds an older revision of the
/// plan takes the newer one while nothing is worked yet; once work is on record it keeps its own
/// list, and the newer plan stays in staging. Another plan's punch list is refused.
fn place_punch_list(r: &mut Run) -> Result<(), u8> {
    let punch = r.site.path("punch-list").unwrap_or_default();
    let name = r.site.name("punch-list");
    if fs::symlink_metadata(&punch).is_err() {
        write_punch_list(&punch, &name, &rendered(r))?;
        ok(&format!("punch-list the plan is written to {name}"));
        return Ok(());
    }
    let held = fs::read_to_string(&punch).unwrap_or_default();
    if !is_plain_file(&punch) || slug(&shift_name(&held)) != r.key {
        return Err(super::refuse(
            &format!("run {} already holds another punch list", r.name),
            Some("pick another plan name, or file that run with Archive first"),
        ));
    }
    let planned = rendered(r);
    if !r.staged || as_planned(&held) == as_planned(&planned) {
        ok(&format!("punch-list {name} holds the plan"));
        return Ok(());
    }
    if is_worked(r, &held) {
        r.behind = true;
        warn(&format!(
            "plan {} changed after this run began work: the run keeps its own list, and the newer plan stays in {}",
            r.o.plan,
            r.site.name("plans")
        ));
        return Ok(());
    }
    write_punch_list(&punch, &name, &planned)?;
    policy_write::retake_list(&r.site).map_err(|(_, why)| {
        super::refuse(
            &format!("snapshot {why}"),
            Some("run ns doctor, then run this again"),
        )
    })?;
    ok(&format!(
        "punch-list {name} takes the plan's newer revision; nothing was worked yet"
    ));
    Ok(())
}

/// Gives the run its own rules file, unless it has one: what its plan says of how it works, and in
/// repository mode a worktree of its own. A length the plan names becomes the run's deadline.
fn own_rules(r: &Run, text: &str) -> Result<(), u8> {
    let choices = Choices::of(text);
    if let Some(hours) = choices.hours.filter(|h| *h > 0) {
        give_deadline(r, hours)?;
    }
    let mut rules = serde_json::Map::new();
    if work_target::work_mode(&r.site) != Some(WorkMode::Artifact) {
        rules.insert(
            "shift".to_owned(),
            serde_json::json!({ "isolation": "worktree" }),
        );
    }
    choices.into_rules(&mut rules);
    if rules.is_empty() {
        return Ok(());
    }
    let rules_rel = r
        .site
        .table()
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "rules")
        .map(str::to_owned);
    let Some(rules_rel) = rules_rel else {
        return Err(super::refuse(
            "rules this layout names no rules file",
            Some("run ns doctor, then run this again"),
        ));
    };
    let run_rules = r.ns().join(run_rel(r)).join(rules_rel);
    let said = nightshift_domain::json::pretty(&serde_json::Value::Object(rules)) + "\n";
    if fs::symlink_metadata(&run_rules).is_err() && fs::write(&run_rules, said).is_err() {
        return Err(super::refuse(
            &format!("rules could not write {}", run_rules.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    Ok(())
}

/// Sets the run's quitting time `hours` from now, unless it already has one.
fn give_deadline(r: &Run, hours: u64) -> Result<(), u8> {
    let Some(file) = r.site.path("deadline") else {
        return Ok(());
    };
    if fs::symlink_metadata(&file).is_ok() {
        return Ok(());
    }
    let until = nightshift_infra::clock::epoch_now()
        + i64::try_from(hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    let made = file.parent().map_or(Ok(()), fs::create_dir_all);
    made.and_then(|()| nightshift_infra::write::replace(&file, &format!("{until}\n")))
        .map_err(|e| {
            super::refuse(
                &format!("deadline could not write {}: {e}", file.display()),
                Some("check that .nightshift/ is writable, then run this again"),
            )
        })?;
    ok(&format!("length the plan ends this run after {hours}h"));
    Ok(())
}

fn phases(r: &Run) -> Result<(), u8> {
    let Some(preflight) = r.phase("preflight") else {
        return Err(super::refuse(
            "preflight the run was not started",
            Some("fix what the preflight named, then run this again"),
        ));
    };
    if r.o.background
        && preflight
            .lines()
            .any(|l| l.starts_with("warn permissions "))
    {
        warn("permissions in the background nobody can answer a prompt: the first one stops the worker at once");
    }
    if r.phase("snapshot").is_none() {
        return Err(super::refuse(
            "snapshot the run's shift policy could not be recorded",
            Some("run ns doctor, then run this again"),
        ));
    }
    if r.phase("worktree").is_none() {
        return Err(super::refuse(
            "worktree the run has no worktree",
            Some("fix what the worktree step named, then run this again"),
        ));
    }
    Ok(())
}

/// The command the coordinator runs again, with room after `--` for the option the CLI asked for.
fn retry_run(o: &Opts) -> String {
    let mut cmd = format!(
        "ns start-run --plan {} --host {}",
        quoted(&o.plan),
        quoted(&o.host)
    );
    if o.background {
        cmd.push_str(" --background");
    }
    for (flag, v) in [
        ("--settings", &o.settings),
        ("--branch", &o.branch),
        ("--model", &o.model),
        ("--effort", &o.effort),
    ] {
        if !v.is_empty() {
            cmd.push(' ');
            cmd.push_str(flag);
            cmd.push(' ');
            cmd.push_str(&quoted(v));
        }
    }
    cmd.push_str(" --");
    for arg in &o.extra {
        cmd.push(' ');
        cmd.push_str(&quoted(arg));
    }
    cmd
}

/// Arm the run and start its worker; a worker that exits at once is refused with its message.
fn launch(
    r: &Run,
    program: &str,
    project_env: &str,
    scope: &str,
    prompt: &str,
    work: &Path,
) -> Result<u32, u8> {
    let o = r.o;
    let site = &r.site;
    let armed = site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        ));
    }
    let disarm = || {
        if let Err(e) = fs::remove_file(&armed) {
            eprintln!("start-run: {} was not removed: {e}", armed.display());
        }
    };
    let out = site.path("worker-output").unwrap_or_default();
    let exe = std::env::current_exe().unwrap_or_default();
    let spec = worker::Spec {
        ns: &exe,
        host: &o.host,
        work,
        project_env,
        output: &out,
        scope,
        prompt,
        model: &o.model,
        effort: &o.effort,
        extra: &o.extra,
        env: &[],
    };
    let pid = match worker::start_background(site, &spec) {
        Ok(pid) => pid,
        Err(e) => {
            disarm();
            let (why, repair) = e.words(&o.host, program);
            return Err(super::refuse(
                &format!("worker {why}"),
                Some(&format!("{repair}, then run this again")),
            ));
        }
    };
    if !nightshift_infra::worker::stays_up(pid) {
        disarm();
        return Err(super::refuse(
            &format!(
                "worker the {} CLI exited at once: {}",
                o.host,
                worker::cli_text(&out)
            ),
            Some(&format!(
                "read the message and the CLI's --help, add the option after --, and retry: {}",
                retry_run(o)
            )),
        ));
    }
    Ok(pid)
}

/// Start the run's headless worker and its watchman.
fn background(r: &mut Run) -> Result<(), u8> {
    let o = r.o;
    let site = &r.site;
    let project_env = hosts::field(&o.host, "PROJECT_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned();
    let fresh = rules_check::rule(
        site,
        "freshRevivalPrompt",
        std::env::var("NIGHTSHIFT_FRESH_PROMPT").ok().as_deref(),
    );
    let prompt = nightshift_domain::layout::expand_injected(
        site.table(),
        &site.workspace().display().to_string(),
        nightshift_domain::layout::layout_version(site.state()),
        &r.name,
        &fresh,
    );
    if prompt.is_empty() {
        return Err(super::refuse(
            &format!(
                "rules freshRevivalPrompt is missing from {}",
                site.name("rules")
            ),
            Some("run Setup again, then run this again"),
        ));
    }
    let prompt = worker::coordinator_prompt(site, &prompt);
    let scope = recovery::effective_scope(site, &o.host);
    let program = match worker::program(site, &o.host, &scope) {
        Ok(p) => p,
        Err(e) => {
            let repair = recovery::repair(site, &scope);
            return Err(super::refuse(&format!("worker {e}"), Some(&repair)));
        }
    };
    if hosts::on_path(&program).is_none() {
        return Err(super::refuse(
            &format!("worker {program} is not installed or not on PATH"),
            Some(&format!(
                "install and sign in to the {} CLI, then run this again",
                o.host
            )),
        ));
    }
    let Ok(work) = work_target::work_target(site) else {
        return Err(super::refuse(
            "worktree the run's work target cannot be resolved",
            Some("run ns doctor, then run this again"),
        ));
    };
    let pid = launch(r, &program, &project_env, &scope, &prompt, &work)?;
    if let Err(e) = shift_log::append(
        site,
        &format!(
            "shift started in the background (run {}, pid {pid})",
            r.name
        ),
    ) {
        eprintln!("start-run: the shift log was not written: {e}");
    }
    ok(&format!("worker started for {} (pid {pid})", r.name));
    r.unstage()?;
    r.record_start();
    watchman(r);
    Ok(())
}

fn watchman(r: &Run) {
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .arg("start-watchman")
        .arg("--project")
        .arg(r.site.workspace())
        .args(["--host", &r.o.host])
        .env("NIGHTSHIFT_RUN", &r.name)
        .stdin(Stdio::null())
        .output();
    let (okay, text) = match out {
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
    let last = text.lines().last().unwrap_or("").to_owned();
    if okay {
        ok(&last);
    } else {
        warn(&format!(
            "watchman did not arm for {}, so nothing revives its worker if it dies: {last}",
            r.name
        ));
        println!(
            "repair run NIGHTSHIFT_RUN={} ns start-watchman --host {}",
            r.name, r.o.host
        );
    }
}

/// The start with the agent the plan's own `Main:` line names, when the command names none. What
/// the command does say wins.
fn with_main(mut o: Opts) -> Result<Opts, u8> {
    if !o.host.is_empty() {
        return Ok(o);
    }
    let site = opening(&o)?;
    let main = site
        .path("plans")
        .map(|dir| dir.join(format!("{}.md", slug(&o.plan))))
        .and_then(|file| fs::read_to_string(file).ok())
        .and_then(|text| Team::of(&text).main);
    let Some(Seat::Host {
        host,
        model,
        effort,
    }) = main
    else {
        return Err(usage_error(&format!(
            "--host is required: the plan has no Main line. {}",
            super::unknown_host()
        )));
    };
    if !hosts::known(&host) {
        return Err(usage_error(&format!(
            "the plan's Main line names {host}. {}",
            super::unknown_host()
        )));
    }
    ok(&format!(
        "main {}",
        render(&Seat::Host {
            host: host.clone(),
            model: model.clone(),
            effort: effort.clone(),
        })
    ));
    o.host = host;
    if o.model.is_empty() {
        o.model = model;
    }
    if o.effort.is_empty() {
        o.effort = effort;
    }
    Ok(o)
}

fn start(o: &Opts) -> Result<(), u8> {
    let site = opening(o)?;
    let key = slug(&o.plan);
    if key.is_empty() {
        return Err(super::refuse(
            &format!("plan {} has no letters or digits to name it by", o.plan),
            None,
        ));
    }
    let plan_file = site
        .path("plans")
        .unwrap_or_default()
        .join(format!("{key}.md"));
    let staged = is_plain_file(&plan_file);
    let run = find_run(&site, o, &key, &plan_file, staged)?;
    let site = site.for_run(&run);
    ok(&format!("run {run}"));
    let live = live_worker(&site);
    let mut r = Run {
        o,
        site,
        name: run,
        key,
        plan_file,
        staged,
        snapshot: String::new(),
        unstaged: false,
        behind: false,
    };
    match choices(&r, live.as_deref()) {
        Err(0) => return Ok(()),
        Err(code) => return Err(code),
        Ok(()) => {}
    }
    if staged {
        match fs::read_to_string(&r.plan_file) {
            Ok(t) => r.snapshot = t,
            Err(_) => {
                return Err(super::refuse(
                    &format!("plan could not read {}", r.plan_file.display()),
                    Some("check that the plan is readable, then run this again"),
                ))
            }
        }
    }
    place(&mut r)?;
    phases(&r)?;
    if !o.background {
        r.unstage()?;
        r.record_start();
        ok(&format!(
            "next run Start in this conversation with NIGHTSHIFT_RUN={}",
            r.name
        ));
        return Ok(());
    }
    background(&mut r)
}

/// `ns start-run --project DIR --plan NAME [--host HOST] [--background] [--settings NAME]
/// [--branch NAME] [--model NAME] [--effort LEVEL] [-- CLI-arg...]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args).and_then(with_main) {
        Ok(o) => o,
        Err(code) => return code,
    };
    match start(&o) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
