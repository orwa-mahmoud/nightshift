//! Doctor: a read-only diagnosis of one site. It reports what Nightshift sees as facts, warnings
//! and the actions an owner could take, and never repairs anything.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::inbox;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::{offer, Record};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{count_boxes, open_boxes_anywhere};
use nightshift_domain::state_kind::{layout_note, StateKind};

use crate::records::first_line;
use crate::shift_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder, kind, version_text};
use crate::work_mode::WorkMode;
use crate::{
    hosts, installs, migrate, plugin, policy_view, provision, receipts, repositories,
    shift_records, status, work_target,
};

mod older;
mod records;
mod registered;
mod rules;
mod session;
mod shift;
mod target;
mod versions;

use records::{inbox_lines, policy, provisioning, punch};
use shift::{deadline, markers, shift_state, state};
use target::{damaged, tracked, work};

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
    /// The core that answers: its version, and the app contract it speaks.
    pub core: &'static str,
    pub contract: String,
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
    /// What the owner can choose between, when only they can say: the shift each choice is about,
    /// and the arguments of the command that makes it.
    pub choices: Vec<(String, Vec<String>)>,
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
            choices: Vec::new(),
        });
    }
    fn fact(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.found(Level::Works, &text);
        self.facts.push(text);
    }
    /// Something that works and only the page lists, such as a version: the text report names it
    /// when it is wrong.
    fn fine(&mut self, text: impl Into<String>) {
        self.found(Level::Works, &text.into());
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
            last.action = Some(in_short(&text));
        }
        self.actions.push(format!("[{tag}] {text}"));
    }
    /// How a page words the last warning and what to do about it; the text report keeps its own.
    fn say(&mut self, text: impl Into<String>, action: &str) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            last.text = text.into();
            last.action = Some(action).filter(|a| !a.is_empty()).map(str::to_owned);
        }
    }
    /// Leaves the last warning to the text report: nothing about it wants a person's look.
    fn unlisted(&mut self) {
        self.findings.pop();
    }
    /// The `ns` command that makes the fix the last warning asks for.
    fn fix(&mut self, command: &[&str]) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            last.fix = Some(command.iter().map(|w| (*w).to_owned()).collect());
        }
    }
    /// The choice about `shift` that `command` makes, for what the last warning leaves to the owner.
    fn choice(&mut self, shift: &str, command: &[&str]) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            let command = command.iter().map(|w| (*w).to_owned()).collect();
            last.choices.push((shift.to_owned(), command));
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

/// `text` with the commands it names as a person types them, without the program's own folder.
fn in_short(text: &str) -> String {
    text.replace(&plugin::ns_command(plugin::root().as_deref()), "ns")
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
    r.area = "versions";
    versions::versions(&mut r, origin);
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
    registered::registered(&mut r, site, origin);
    r.area = "shifts";
    let staged = punch(&mut r, site, origin.link, &mut seen, unusable_receipts);
    r.area = "records";
    inbox_lines(&mut r, site);
    older::older_records(&mut r, site);
    damaged(&mut r, site, origin);
    r.area = "shifts";
    let marks = markers(&mut r, site, &mut seen);
    state(&mut r, site, &seen, &marks);
    r.area = "deadline";
    deadline(&mut r, site);
    r.area = "shifts";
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
    r.area = "versions";
    versions::versions(&mut r, origin);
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
                (Some(adapter), Some(home)) => crate::host_adapter::hooks_state(adapter, host, &home, &root),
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
                    format!("Nothing shows yet that {title} runs this copy's Nightshift hooks"),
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
                "install the Nightshift plugin into {title}, or update the copy it has, with ns repair hooks --host {host}"
            )),
            Some(vec![
                "repair".to_owned(),
                "hooks".to_owned(),
                "--host".to_owned(),
                host.to_owned(),
            ]),
        ),
        (true, false) => (
            Some(
                hosts::field(host, "PLUGIN_INSTALL_STEPS")
                    .filter(|steps| !steps.is_empty())
                    .unwrap_or_else(|| {
                        format!(
                            "install the Nightshift plugin into {title} from its own guide; Doctor does not install it"
                        )
                    }),
            ),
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
        choices: Vec::new(),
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
    let key = crate::paths::resolved(root.join(folder)).map_or_else(
        |_| file.display().to_string(),
        |d| d.join(name).display().to_string(),
    );
    Some((file, key))
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
