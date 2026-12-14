//! Doctor: a read-only diagnosis of one site. It reports what Nightshift sees as facts, warnings
//! and the actions an owner could take, and never repairs anything.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::inbox;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::{offer, Record};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{count_boxes, open_boxes_anywhere, open_drafts};
use nightshift_domain::state_kind::{layout_note, StateKind};

use crate::records::first_line;
use crate::run_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder, kind, version_text};
use crate::work_mode::WorkMode;
use crate::{
    hosts, installs, migrate, plugin, policy_view, provision, receipts, shift_records, status,
    work_target,
};

mod rules;
mod session;

/// How sure an action is.
#[derive(Clone, Copy)]
enum Act {
    Safe,
    Confirm,
    Blocked,
}

/// Where the report was asked from: the folder named, the workspace it resolves to, and whether
/// its link resolved.
pub struct Origin {
    pub host: PathBuf,
    pub workspace: PathBuf,
    pub link: &'static str,
}

/// How one thing Doctor looked at stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Works,
    /// It works, and something about it wants a look.
    Attention,
    /// Nightshift cannot do its work until it is fixed.
    Broken,
}

impl Level {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Attention => "attention",
            Self::Broken => "broken",
        }
    }
}

/// One thing Doctor found, for a page that lists them: how it stands, which part of the project
/// it is about, what to do about it in words, and the `ns` command that does it where one does.
/// Doctor runs none of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub area: &'static str,
    pub text: String,
    pub action: Option<String>,
    /// The arguments of the `ns` command that makes the fix, without the project.
    pub fix: Option<Vec<String>>,
}

#[derive(Default)]
struct Report {
    facts: Vec<String>,
    warns: Vec<String>,
    actions: Vec<String>,
    /// The part of the project the lines being added are about.
    area: &'static str,
    findings: Vec<Finding>,
}

impl Report {
    fn found(&mut self, level: Level, text: &str) {
        self.findings.push(Finding {
            level,
            area: self.area,
            text: text.to_owned(),
            action: None,
            fix: None,
        });
    }
    fn fact(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.found(Level::Works, &text);
        self.facts.push(text);
    }
    fn warn(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.found(Level::Attention, &text);
        self.warns.push(text);
    }
    /// A warning about something Nightshift cannot work without.
    fn broken(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.found(Level::Broken, &text);
        self.warns.push(text);
    }
    fn act(&mut self, how: Act, text: impl Into<String>) {
        let text = text.into();
        let tag = match how {
            Act::Safe => "safe",
            Act::Confirm => "confirm",
            Act::Blocked => "blocked",
        };
        // What to do belongs to the warning it follows.
        if let Some(last) = self
            .findings
            .last_mut()
            .filter(|f| f.level != Level::Works && f.action.is_none())
        {
            last.action = Some(text.clone());
        }
        self.actions.push(format!("[{tag}] {text}"));
    }
    /// The `ns` command that makes the fix the last warning asks for.
    fn fix(&mut self, command: &[&str]) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            last.fix = Some(command.iter().map(|w| (*w).to_owned()).collect());
        }
    }
    /// The lines the link check gave, as findings.
    fn from_link(facts: Vec<String>, warns: Vec<String>, actions: Vec<String>) -> Self {
        let mut r = Self {
            area: "project",
            ..Self::default()
        };
        for fact in &facts {
            r.found(Level::Works, fact);
        }
        for warn in &warns {
            r.found(Level::Broken, warn);
        }
        if let (Some(last), Some(action)) = (r.findings.last_mut(), actions.first()) {
            if last.level != Level::Works {
                // The tag in front is the text report's own.
                last.action = Some(
                    action
                        .split_once("] ")
                        .map_or(action.as_str(), |(_, a)| a)
                        .to_owned(),
                );
            }
        }
        r.facts = facts;
        r.warns = warns;
        r.actions = actions;
        r
    }
}

fn block(out: &mut String, title: &str, lines: &[String]) {
    put!(out, "\n{title}\n");
    if lines.is_empty() {
        out.push_str("none\n");
    }
    for l in lines {
        put!(out, "{l}\n");
    }
}

/// The command a message names for `verb`.
fn command(verb: &str) -> String {
    format!("{} {verb}", plugin::ns_command(plugin::root().as_deref()))
}

/// The report of a host folder whose workspace has no `.nightshift/`.
#[must_use]
pub fn missing(origin: &Origin) -> String {
    examine_missing(origin).0
}

/// The report of a host folder whose workspace has no `.nightshift/`, with its findings.
#[must_use]
pub fn examine_missing(origin: &Origin) -> (String, Vec<Finding>) {
    let (facts, warns, actions) = link_lines(origin);
    let mut r = Report::from_link(facts, warns, actions);
    r.broken(format!("no .nightshift/ at {}", origin.workspace.display()));
    r.act(
        Act::Confirm,
        "run Nightshift setup from the project you want to change (not a ChatGPT scratch workspace)",
    );
    let mut out = format!(
        "Nightshift Doctor\nHost:        {}\nWorkspace:   {}\nLink:        {}\nNightshift:  missing\n",
        origin.host.display(),
        origin.workspace.display(),
        origin.link
    );
    block(&mut out, "Facts", &r.facts);
    out.push_str("\nresolved policy\nnone\n");
    block(&mut out, "Warnings", &r.warns);
    block(
        &mut out,
        "Actions (Doctor does not perform these)",
        &r.actions,
    );
    (out, r.findings)
}

/// What the link check says before any report: its fact, or its warning and action.
#[must_use]
pub fn link_lines(origin: &Origin) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut r = Report::default();
    match origin.link {
        "valid" => r.fact(format!(
            "task root {} links to workspace {}",
            origin.host.display(),
            origin.workspace.display()
        )),
        "invalid" => {
            r.broken("invalid .nightshift-link — Nightshift will not guess a workspace");
            r.act(
                Act::Confirm,
                format!("replace .nightshift-link with an absolute path to a directory that already contains .nightshift/, using {}", command("link-workspace")),
            );
        }
        _ => r.fact(format!(
            "task root is the workspace: {}",
            origin.host.display()
        )),
    }
    (r.facts, r.warns, r.actions)
}

/// Everything Doctor reads once and then reports on.
struct Seen {
    armed: bool,
    open: usize,
    ticked: usize,
    stop: bool,
    ended: bool,
    host_rec: String,
    sid: String,
    transcript: String,
    lease_state: &'static str,
    generation: String,
    kind: StateKind,
    version: String,
    target: String,
}

/// The lines a report opens with: where it was asked from and how the shift stands.
fn header(origin: &Origin, seen: &Seen) -> String {
    let mut out = String::new();
    put!(
        out,
        "Nightshift Doctor\nHost:        {}\nWorkspace:   {}\nLink:        {}\nWork target: {}\nRecorded:    {}\n",
        origin.host.display(),
        origin.workspace.display(),
        origin.link,
        seen.target,
        seen.host_rec
    );
    let generation = if seen.generation.is_empty() {
        String::new()
    } else {
        format!(" (generation {})", seen.generation)
    };
    put!(out, "Lease:       {}{generation}\n", seen.lease_state);
    let ver = if seen.version.is_empty() {
        "-"
    } else {
        &seen.version
    };
    put!(out, "State:       {ver} ({})\n", seen.kind.key());
    put!(
        out,
        "Armed:       {}  Open: {}  Ticked: {}  STOP: {}  Ended: {}\n",
        u8::from(seen.armed),
        seen.open,
        seen.ticked,
        u8::from(seen.stop),
        u8::from(seen.ended)
    );
    out
}

/// The full report of `site`.
#[must_use]
pub fn report(site: &Site, origin: &Origin) -> String {
    examine(site, origin).0
}

/// The full report of `site` with each thing it found, for a page that lists them. The findings
/// also say how each installed host's hooks stand, which the text leaves to `ns hosts`.
#[must_use]
pub fn examine(site: &Site, origin: &Origin) -> (String, Vec<Finding>) {
    let (facts, warns, actions) = link_lines(origin);
    let mut r = Report::from_link(facts, warns, actions);
    let ns = site.state().root().to_path_buf();
    r.area = "records";
    tracked(&mut r, &ns);
    let state_kind = kind(site.workspace());
    let mut seen = Seen {
        armed: site.path("armed").is_some_and(|p| p.is_file()),
        open: 0,
        ticked: 0,
        stop: site.path("stop").is_some_and(|p| p.is_file()),
        ended: false,
        host_rec: "none".to_owned(),
        sid: String::new(),
        transcript: String::new(),
        lease_state: "absent",
        generation: String::new(),
        kind: state_kind,
        version: version_text(site).unwrap_or_default(),
        target: String::new(),
    };
    r.area = "project";
    let unusable_receipts = work(&mut r, site, origin, &mut seen);
    r.area = "rules";
    let policy_lines = policy(&mut r, site);
    r.area = "project";
    provisioning(&mut r, site);
    r.area = "runs";
    let staged = punch(&mut r, site, origin.link, &mut seen, unusable_receipts);
    r.area = "records";
    inbox_lines(&mut r, site);
    damaged(&mut r, site, origin);
    r.area = "runs";
    let marks = markers(&mut r, site, &mut seen);
    state(&mut r, site, &seen, &marks);
    r.area = "deadline";
    deadline(&mut r, site);
    r.area = "runs";
    shift_state(&mut r, site, origin, &seen, staged);
    r.area = "rules";
    rules::rules(&mut r, site, origin);
    r.area = "hosts";
    session::session(&mut r, site, &mut seen);
    session::lease_lines(&mut r, site, origin, &mut seen);
    r.area = "watchman";
    session::watchman(&mut r, site, &seen);
    session::liveness(&mut r, site);
    if !seen.transcript.is_empty() && !Path::new(&seen.transcript).is_file() {
        r.warn("recorded transcript/rollout path is not a readable file");
    }
    r.area = "project";
    let support = site.path("support").unwrap_or_default();
    r.act(
        Act::Confirm,
        format!(
            "export a local support bundle with {} — written under {}/, never uploaded",
            command("export-support"),
            support.display()
        ),
    );
    r.act(
        Act::Blocked,
        "Doctor never repairs, arms, stops, revives, or deletes",
    );
    let mut out = header(origin, &seen);
    block(&mut out, "Facts", &r.facts);
    block(&mut out, "resolved policy", &policy_lines);
    block(&mut out, "Warnings", &r.warns);
    block(
        &mut out,
        "Actions (Doctor does not perform these)",
        &r.actions,
    );
    let mut findings = r.findings;
    findings.extend(host_hooks());
    (out, findings)
}

/// How Nightshift stands in each host whose CLI is on this computer: whether a copy with a
/// runtime is installed and its hooks are loaded. A host without them runs a shift that nothing
/// guards or records.
#[must_use]
pub fn host_hooks() -> Vec<Finding> {
    let on_path = |bin: &str| {
        !bin.is_empty()
            && std::env::var_os("PATH")
                .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(bin).is_file()))
    };
    hosts::names()
        .into_iter()
        .filter(|host| on_path(&hosts::field(host, "BIN").unwrap_or_default()))
        .map(hooks_finding)
        .collect()
}

fn hooks_finding(host: &str) -> Finding {
    use crate::host_adapter::HooksState;
    use crate::installs::Integration;
    let title = hosts::field(host, "TITLE")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| host.to_owned());
    let works = |text: String| (Level::Works, text, None, false);
    let install = |text: String| (Level::Broken, text, None, true);
    let (level, text, action, installs) = match installs::integration(host) {
        Integration::Installed { root } => {
            let state = match (hosts::adapter(host), crate::paths::home()) {
                (Some(adapter), Some(home)) => adapter.hooks(&home, &root),
                _ => HooksState::Unknown,
            };
            match state {
                HooksState::On => works(format!("{title}'s Nightshift hooks are loaded")),
                HooksState::Off => (
                    Level::Broken,
                    format!("{title}'s Nightshift plugin is turned off in its own settings, so its hooks do not run"),
                    Some(format!("turn the Nightshift plugin on in {title}'s plugin settings; Doctor changes no host's settings")),
                    false,
                ),
                HooksState::Unknown => (
                    Level::Attention,
                    format!("{title} keeps no record this can read of whether its Nightshift hooks are loaded"),
                    hosts::field(host, "HOOKS_TRUST").filter(|h| !h.is_empty()),
                    false,
                ),
            }
        }
        Integration::SkillsOnly { .. } => install(format!(
            "{title} has Nightshift's skills and no runtime, so its hooks cannot run and nothing supervises a shift there"
        )),
        Integration::Unusable { why, .. } => install(format!(
            "{title} has a Nightshift copy whose runtime cannot run ({why}), so its hooks cannot run"
        )),
        Integration::Absent => install(format!(
            "{title} has no Nightshift plugin installed, so nothing guards or records a shift it runs"
        )),
        Integration::Unknown { verify } => (
            Level::Attention,
            format!("{title}'s record of its plugins cannot be read, so nothing is known about its Nightshift hooks"),
            Some(verify).filter(|v| !v.is_empty()),
            false,
        ),
    };
    let installable = hosts::field(host, "PLUGIN_INSTALL").is_some_and(|c| !c.is_empty());
    let (action, fix) = match (installs, installable) {
        (true, true) => (
            Some(format!(
                "install the Nightshift plugin into {title}, or update the copy it has, with {} --host {host}",
                command("repair hooks")
            )),
            Some(vec![
                "repair".to_owned(),
                "hooks".to_owned(),
                "--host".to_owned(),
                host.to_owned(),
            ]),
        ),
        (true, false) => (
            Some(format!(
                "install the Nightshift plugin into {title} from its own guide; Doctor does not install it"
            )),
            None,
        ),
        (false, _) => (action, None),
    };
    Finding {
        level,
        area: "hooks",
        text,
        action,
        fix,
    }
}

/// The archives that were cut short and the primary records of the run that cannot be read as
/// text. Each line appears only when there is one to report.
fn damaged(r: &mut Report, site: &Site, origin: &Origin) {
    for j in crate::archive_journal::all(site) {
        let named = if j.run.is_empty() {
            "the shift".to_owned()
        } else {
            j.run.clone()
        };
        r.warn(format!(
            "an archive of {named} to {} was started and did not finish",
            j.dest
        ));
        let run_flag = if j.run.is_empty() {
            String::new()
        } else {
            format!(" --run {}", j.run)
        };
        r.act(
            Act::Confirm,
            format!(
                "finish it as the same archive with {}{run_flag}; it compares both sides first, and deletes nothing an archive would not",
                command("repair archive")
            ),
        );
        let mut fix = vec!["repair", "archive"];
        if !j.run.is_empty() {
            fix.extend(["--run", j.run.as_str()]);
        }
        r.fix(&fix);
    }
    let unreadable = |file: &Path| {
        is_plain_file(file)
            && fs::read(file).is_ok_and(|bytes| std::str::from_utf8(&bytes).is_err())
    };
    let mut records: Vec<PathBuf> = ["punch-list", "parking-lot", "snag-log", "drafting-table"]
        .iter()
        .filter_map(|key| site.path(key))
        .collect();
    if let Ok(entries) = fs::read_dir(receipts::dir(site)) {
        let mut pages: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        pages.sort();
        records.extend(pages);
    }
    for file in records.iter().filter(|f| unreadable(f)) {
        let shown = file
            .strip_prefix(&origin.workspace)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        r.broken(format!("{shown} cannot be read as text"));
        r.act(
            Act::Confirm,
            format!(
                "keep its bytes and put it back from a surviving copy with {} --file {shown}; nothing is put back when the copies disagree",
                command("repair record")
            ),
        );
        r.fix(&["repair", "record", "--file", &shown]);
    }
}

/// Files Git tracks under `.nightshift/` that its ignore rules keep private.
fn tracked(r: &mut Report, ns: &Path) {
    if fs::symlink_metadata(ns.join(".git")).is_ok() {
        return;
    }
    let inside = std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["rev-parse", "--is-inside-work-tree"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !inside {
        return;
    }
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["ls-files", "-ci", "--exclude-standard", "--", "."])
        .stderr(std::process::Stdio::null())
        .output()
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    for file in out.lines().filter(|l| !l.is_empty()) {
        r.warn(format!("Git tracks .nightshift/{file}, which .nightshift/.gitignore keeps private; untrack it with git rm --cached"));
    }
}

/// The work mode, artifact receipts, plugin copies and work target. Returns whether the artifact
/// receipts path is unusable.
fn work(r: &mut Report, site: &Site, origin: &Origin, seen: &mut Seen) -> bool {
    let unusable = if let Some(mode) = work_target::work_mode(site) {
        work_mode_lines(r, site, mode)
    } else {
        r.broken("work mode is malformed; treating the site as unusable until Setup rewrites it");
        false
    };
    duplicate_copies(r, site);
    target_lines(r, site, seen);
    project_hooks(r, origin, site, &seen.target);
    unusable
}

/// The work mode, whether Setup would propose another, and an artifact run's receipts. Returns
/// whether the artifact receipts path is unusable.
fn work_mode_lines(r: &mut Report, site: &Site, mode: WorkMode) -> bool {
    r.fact(format!("work mode {}", mode.as_str()));
    let unset = site
        .path("work-mode")
        .and_then(|p| fs::metadata(p).ok())
        .is_none_or(|m| m.len() == 0);
    if unset && crate::work_mode::propose(site.workspace()).ok() == Some(WorkMode::Artifact) {
        r.warn("work mode is unset; Setup would propose artifact");
        r.act(
            Act::Confirm,
            "persist the proposed artifact mode with Setup; Doctor does not write work-mode",
        );
    }
    mode == WorkMode::Artifact && artifact_receipts(r, site)
}

/// An artifact run's receipt count and latest receipt. Returns whether the receipts path is
/// unusable.
fn artifact_receipts(r: &mut Report, site: &Site) -> bool {
    let dir = receipts::dir(site);
    let usable = is_plain_folder(&dir);
    r.fact(format!("artifact receipts {}", status::receipt_count(site)));
    if let Some(latest) = usable.then(|| status::latest_receipt_path(&dir)).flatten() {
        let name = latest.rsplit('/').next().unwrap_or_default().to_owned();
        r.fact(format!("latest artifact receipt {name}"));
    }
    if fs::symlink_metadata(&dir).is_err() || usable {
        return false;
    }
    r.broken("artifact receipts path is not a usable directory");
    r.act(Act::Confirm, "replace the unusable receipts path with a real directory so receipts can land; Doctor does not rewrite it");
    true
}

/// A warning for each host where more than one Nightshift copy answered one session.
fn duplicate_copies(r: &mut Report, site: &Site) {
    for host in crate::hosts::names() {
        let copies = shift_records::hook_copies(site, host, 86400);
        if copies.len() > 1 {
            let named: Vec<String> = copies
                .iter()
                .map(|(root, v)| format!("{root} ({v})"))
                .collect();
            r.warn(format!(
                "{} Nightshift copies answered one {host} session: {} - disable the extra copy in this host's plugin settings and leave copies installed by another host enabled",
                copies.len(),
                named.join(" and ")
            ));
        }
    }
}

/// The work target, the workspace standing in when it cannot be resolved.
fn target_lines(r: &mut Report, site: &Site, seen: &mut Seen) {
    match work_target::work_target(site) {
        Ok(t) => {
            seen.target = t.display().to_string();
            r.fact(format!("work target {}", seen.target));
        }
        Err(e) => {
            seen.target = site.workspace().display().to_string();
            if matches!(e, work_target::TargetError::Scratch) {
                r.warn("work target is a disposable scratch workspace");
            } else {
                r.warn("work target could not be resolved; treating workspace as the code root");
            }
        }
    }
}

/// A project hooks file that runs Nightshift's own hook scripts on top of a host's installed copy.
fn project_hooks(r: &mut Report, origin: &Origin, site: &Site, target: &str) {
    let roots = [origin.host.as_path(), site.workspace(), Path::new(target)];
    for host in crate::hosts::names() {
        host_project_hooks(r, host, &roots);
    }
}

/// The project hooks files of one installed host, under each of `roots`, that run Nightshift's
/// hook scripts.
fn host_project_hooks(r: &mut Report, host: &str, roots: &[&Path]) {
    let Some((rel, scripts)) =
        crate::hosts::adapter(host).and_then(crate::host_adapter::HostAdapter::project_hooks)
    else {
        return;
    };
    if installs::current(host).is_none() {
        return;
    }
    let title = crate::hosts::field(host, "TITLE")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| host.to_owned());
    let pattern = regex::Regex::new(scripts).expect("a host's hooks pattern compiles");
    let mut seen: Vec<String> = Vec::new();
    for root in roots {
        let Some((file, key)) = hooks_file(root, rel) else {
            continue;
        };
        if seen.contains(&key) {
            continue;
        }
        seen.push(key.clone());
        if fs::read_to_string(&file).is_ok_and(|t| pattern.is_match(&t)) {
            r.warn(format!("project hooks file {key} points at Nightshift's hook scripts while the {title} plugin is installed; remove {key}"));
            r.act(Act::Confirm, format!("remove {key}; the installed {title} plugin already runs these hooks, and Doctor does not delete the file"));
        }
    }
}

/// The hooks file at `rel` under `root`, when it is a file, with the resolved path it is told by.
fn hooks_file(root: &Path, rel: &str) -> Option<(PathBuf, String)> {
    if root.as_os_str().is_empty() {
        return None;
    }
    let file = root.join(rel);
    if !file.is_file() {
        return None;
    }
    let folder = Path::new(rel).parent().unwrap_or(Path::new(""));
    let name = Path::new(rel).file_name().unwrap_or_default();
    let key = fs::canonicalize(root.join(folder)).map_or_else(
        |_| file.display().to_string(),
        |d| d.join(name).display().to_string(),
    );
    Some((file, key))
}

/// The resolved policy lines, after the snapshot's own check.
fn policy(r: &mut Report, site: &Site) -> Vec<String> {
    if let ShiftPolicy::Malformed(why) = policy_view::shift_policy(site) {
        r.warn(format!("shift-policy.json is malformed ({why}); the shift resolves to built-in defaults and rules only"));
        r.act(Act::Confirm, "repair the named field in shift-policy.json, or delete the file so the next Start writes safe defaults");
    }
    policy_view::settings(site)
        .0
        .iter()
        .map(policy_view::table_line)
        .collect()
}

/// An install that stopped mid-flight, as the recovery helper diagnoses it.
fn provisioning(r: &mut Report, site: &Site) {
    let Some(tx) = site.path("provision-transaction") else {
        return;
    };
    if fs::symlink_metadata(&tx).is_err() {
        return;
    }
    let inspect = format!(
        "inspect {} and {}/, restore by hand or run ns provision rollback after fixing the target, then Start again",
        site.name("provision-transaction"),
        site.name("provision-baseline")
    );
    match provision::diagnose(site).and_then(|l| {
        l.split_once('\t')
            .map(|(k, t)| (k.to_owned(), t.to_owned()))
    }) {
        Some((kind, text)) if kind == "provable" => r.fact(text),
        Some((_, text)) => {
            r.warn(format!("{text}; Start will refuse to arm"));
            r.act(Act::Confirm, inspect);
        }
        None => {
            r.broken("provision-transaction.json cannot be read; Start will refuse to arm");
            r.act(Act::Confirm, inspect);
        }
    }
}

fn plain(path: Option<PathBuf>) -> String {
    path.and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// The punch list, the plan room, the preflight gaps, receipts and staged work.
fn punch(
    r: &mut Report,
    site: &Site,
    link: &str,
    seen: &mut Seen,
    unusable: bool,
) -> (usize, usize, usize) {
    punch_counts(r, site, seen);
    if let Some(room) = site.path("plan-room").filter(|p| is_plain_file(p)) {
        let bound = first_line(&room).unwrap_or_default().replace('\r', "");
        if bound.is_empty() {
            r.fact("plan room open, waiting for its conversation");
        } else {
            r.fact(format!("plan room open, bound to conversation {bound}"));
        }
    }
    if link != "invalid" {
        let needs = crate::preflight_needs::read(site, false);
        let lines: Vec<&str> = needs.lines().collect();
        if let (Some(first), Some(last)) = (lines.first(), lines.last()) {
            r.fact(*first);
            r.fact(*last);
        }
    }
    receipt_lines(r, site, unusable);
    staged_counts(r, site)
}

/// The punch list's open, ticked and stopped boxes, or that it is missing.
fn punch_counts(r: &mut Report, site: &Site, seen: &mut Seen) {
    let path = site.path("punch-list");
    if !path.as_ref().is_some_and(|p| p.is_file()) {
        r.broken("punch-list.md is missing");
        return;
    }
    let text = plain(path);
    seen.open = count_boxes(&text, ' ');
    seen.ticked = count_boxes(&text, 'x');
    let stopped = count_boxes(&text, '-');
    if stopped > 0 {
        r.fact(format!(
            "punch list open={} ticked={} stopped={stopped}",
            seen.open, seen.ticked
        ));
    } else {
        r.fact(format!(
            "punch list open={} ticked={}",
            seen.open, seen.ticked
        ));
    }
}

/// The completion record, and the ticked items whose receipt has no text.
fn receipt_lines(r: &mut Report, site: &Site, unusable: bool) {
    if !shift_records::receipts_enabled(site) {
        r.fact("completion record none; the owner disabled receipts");
        return;
    }
    r.fact("completion record per-item receipt");
    if unusable {
        return;
    }
    let missing = status::missing_model_text(site);
    if missing > 0 {
        r.fact(format!("receipts missing model text {missing}"));
        r.warn(format!("{missing} ticked items have no receipt text; each item completes through its receipt file"));
        r.act(
            Act::Confirm,
            format!(
                "write the missing receipts under {}/; Doctor does not rewrite the punch list",
                site.name("receipts")
            ),
        );
    }
}

/// The staged Hunt orders, drafting-table items and waiting plans, each told when there are any.
fn staged_counts(r: &mut Report, site: &Site) -> (usize, usize, usize) {
    let orders = open_boxes_anywhere(&plain(site.path("work-orders")));
    if orders > 0 {
        r.fact(format!("pending Hunt work orders={orders}"));
    }
    let drafts = open_drafts(&plain(site.path("drafting-table")));
    if drafts > 0 {
        r.fact(format!("staged drafting-table items={drafts}"));
    }
    let plans = status::plan_count(site);
    if plans > 0 {
        r.fact(format!("plans waiting={plans}"));
    }
    (orders, drafts, plans)
}

/// Inbox entries Archive would never file, and snags still live.
fn inbox_lines(r: &mut Report, site: &Site) {
    let mut strays = 0;
    for key in ["parking-lot", "snag-log"] {
        let text = site
            .path(key)
            .filter(|p| is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok());
        let Some(text) = text else { continue };
        for (line, stray) in inbox::read(&text).strays() {
            r.warn(format!(
                "{} line {line} is not a `- ` bullet, so Archive never files it: {stray}",
                site.name(key)
            ));
            strays += 1;
        }
    }
    if strays > 0 {
        r.act(Act::Confirm, "rewrite each inbox entry Doctor names as one `- ` bullet, keeping its text; Doctor does not edit the inbox");
    }
    if let Some(text) = site
        .path("snag-log")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
    {
        for (line, first) in inbox::read(&text).open(REVIEW_DISPOSITIONS) {
            r.fact(format!(
                "{} line {line} has no disposition, so Archive keeps it live: {}",
                site.name("snag-log"),
                first.replace('\r', "")
            ));
        }
    }
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The runtime markers as read, reported after the state version.
struct Markers {
    session_end: bool,
    pulse: bool,
    stall: String,
}

/// The runtime markers, each as a fact or a warning about an unusable path.
fn markers(r: &mut Report, site: &Site, seen: &mut Seen) -> Markers {
    let marker = |key: &str| -> (bool, bool) {
        let p = site.path(key).unwrap_or_default();
        (p.is_file() && !is_link(&p), is_link(&p))
    };
    let (ended, ended_link) = marker("ended");
    seen.ended = ended;
    if ended_link {
        r.warn("ended path is not a usable file");
    }
    let (session_end, se_link) = marker("session-end");
    if se_link {
        r.warn("session-end path is not a usable file");
    }
    let (pulse, pulse_link) = marker("pulse");
    if pulse_link {
        r.warn("shift-pulse path is not a usable file");
    }
    let stall_path = site.path("stall").unwrap_or_default();
    let mut stall = String::new();
    if is_link(&stall_path) {
        r.warn("stall path is not a usable file");
    } else if stall_path.is_file() {
        stall = fs::read_to_string(&stall_path)
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
    }
    r.fact(if seen.armed {
        "shift is armed"
    } else {
        "shift is not armed"
    });
    Markers {
        session_end,
        pulse,
        stall,
    }
}

/// The state version, the move into the current layout, then the markers.
fn state(r: &mut Report, site: &Site, seen: &Seen, m: &Markers) {
    match seen.kind {
        StateKind::Current | StateKind::Legacy => {
            version_fact(r, seen);
            if let Ok(plan) = migrate::plan(site) {
                migrate_offer(r, &plan);
            }
        }
        StateKind::Future => {
            let ver = if seen.version.is_empty() {
                "unknown"
            } else {
                &seen.version
            };
            r.warn(format!(
                "state version {ver} is newer than this plugin supports ({LAYOUT_VERSION})"
            ));
            r.act(
                Act::Blocked,
                "upgrade Nightshift; never rewrite or downgrade a newer state-version",
            );
        }
        StateKind::Malformed => {
            r.broken("state-version is malformed");
            r.act(
                Act::Confirm,
                format!(
                    "inspect {} and replace it with a single integer while unarmed — never guess",
                    site.path("state-version").unwrap_or_default().display()
                ),
            );
        }
        StateKind::Absent => {}
    }
    marker_facts(r, seen, m);
}

/// The state version of a current or legacy workspace.
fn version_fact(r: &mut Report, seen: &Seen) {
    if seen.kind == StateKind::Current {
        r.fact(format!("state version {} (current)", seen.version));
    } else if seen.version.is_empty() || seen.version == "0" {
        r.fact("state version 0 (legacy — no state-version marker; every state file sits at the top of .nightshift/)");
    } else {
        r.fact(format!(
            "state version {} ({})",
            seen.version,
            layout_note(&seen.version)
        ));
    }
}

/// The markers that are present.
fn marker_facts(r: &mut Report, seen: &Seen, m: &Markers) {
    if seen.ended {
        r.fact("gate has clocked the shift out (.ended)");
    }
    if seen.stop {
        r.fact("STOP is present");
    }
    if m.session_end {
        r.fact("clean session-end marker is present");
    }
    if m.pulse {
        r.fact("shift-pulse marker is present");
    }
    if !m.stall.is_empty() {
        r.fact(format!("stall count {}", m.stall));
    }
}

/// The move a plan would make, as one offer, or why it waits.
fn migrate_offer(r: &mut Report, plan: &[Record]) {
    let Some(text) = offer(plan, &command("migrate-state"), LAYOUT_VERSION) else {
        return;
    };
    if let Some(Record::Refuse(why)) = plan.iter().find(|p| matches!(p, Record::Refuse(_))) {
        r.warn(format!(
            "the move into layout {LAYOUT_VERSION} waits: {why}"
        ));
        r.act(Act::Blocked, text);
        return;
    }
    let conflicts: Vec<String> = plan
        .iter()
        .filter_map(|p| match p {
            Record::Conflict(a, _, why) if !why.is_empty() => Some(format!("{a} {why}")),
            Record::Conflict(a, b, _) => Some(format!("{a} and {b} differ")),
            _ => None,
        })
        .collect();
    if conflicts.is_empty() {
        r.act(Act::Confirm, text);
    } else {
        r.warn(format!(
            "the move into layout {LAYOUT_VERSION} is blocked: {}",
            conflicts.join("; ")
        ));
        r.act(
            Act::Confirm,
            format!(
                "keep one copy of each conflicting file by hand, then preview the move with {}",
                command("migrate-state")
            ),
        );
    }
}

/// The deadline file against the policy's deadline.
fn deadline(r: &mut Report, site: &Site) {
    let path = site.path("deadline").unwrap_or_default();
    let mut raw = String::new();
    if is_link(&path) {
        r.warn("deadline path is not a usable file");
    } else if !path.is_file() {
        r.fact("deadline=none");
    } else {
        raw = fs::read_to_string(&path)
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
            let at: i64 = raw.parse().unwrap_or(i64::MAX);
            let now = crate::clock::epoch_now();
            if now >= at {
                r.fact(format!("deadline={raw} remaining=0s (elapsed)"));
            } else {
                r.fact(format!("deadline={raw} remaining={}s", at - now));
            }
        } else {
            r.warn("deadline is not a UNIX epoch — watchmen compare integer seconds");
            raw.clear();
        }
    }
    let policy = match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(s) => s
            .document
            .get("deadlineEpoch")
            .and_then(serde_json::Value::as_u64)
            .map(|v| v.to_string()),
        _ => None,
    };
    if let Some(p) = policy.filter(|p| !raw.is_empty() && *p != raw) {
        r.warn(format!("deadline file {raw} does not match shift-policy deadlineEpoch {p}; the gate honours the earlier value"));
        r.act(Act::Confirm, "synchronize the deadline projection with the policy before the next arm; Doctor rewrites neither");
    }
}

/// What the armed, stopped, ended and staged state means for the next step.
fn shift_state(
    r: &mut Report,
    site: &Site,
    origin: &Origin,
    seen: &Seen,
    staged: (usize, usize, usize),
) {
    if seen.armed && seen.open == 0 && !seen.ended {
        r.warn("armed with no open boxes and no .ended — clock-out may still be due");
        r.act(
            Act::Confirm,
            "ask Nightshift for status, or start so the watchman can spawn the clock-out",
        );
    }
    stop_lines(r, origin, seen);
    if site.path("punch-list").is_some_and(|p| p.is_file()) && seen.open == 0 {
        r.fact("punch list has no open items — leftover Shift contract and Gates still bind the next Hunt or Start cut");
        if !seen.armed {
            r.warn("empty punch list will inherit the current contract");
            r.act(Act::Confirm, "review punch-list.md contract and Gates before composing a new campaign; Archive files ticked items but never resets them");
        }
    }
    staged_lines(r, seen, staged);
}

/// What a STOP file means while a shift is armed, or left over while none is.
fn stop_lines(r: &mut Report, origin: &Origin, seen: &Seen) {
    if !seen.stop {
        return;
    }
    if seen.armed {
        r.warn("stop-work order is pending until the next stop attempt");
        r.act(Act::Confirm, format!("run {} --project {} to disarm immediately; a bare STOP file waits for the next Stop event; do not delete STOP by hand", command("stop-shift"), origin.host.display()));
    } else {
        r.warn("STOP leftover while no shift is armed — start will clear it");
        r.act(
            Act::Confirm,
            "run start when you want a new shift, which clears stale STOP",
        );
    }
}

/// The next step for staged Hunt orders, drafts and plans.
fn staged_lines(r: &mut Report, seen: &Seen, (orders, drafts, plans): (usize, usize, usize)) {
    let idle = !seen.armed && seen.open == 0;
    if orders > 0 && idle {
        r.act(
            Act::Confirm,
            "start to promote a parked Hunt order, or hunt to compose a new one",
        );
    }
    if drafts > 0 && idle {
        r.act(
            Act::Confirm,
            "promote agreed drafting-table items into punch-list.md, or start to be offered them",
        );
    }
    if plans > 0 && idle {
        r.act(Act::Confirm, "start to choose one of the waiting plans");
    }
    if seen.open > 0 && (orders > 0 || drafts > 0) {
        r.fact(format!("staged work is informational while {} punch-list items are open — start works the current list, and drafts and Hunt orders stay staged for a later shift", seen.open));
    }
}
