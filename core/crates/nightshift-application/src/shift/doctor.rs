//! Doctor: a read-only diagnosis of one site. It reports what Nightshift sees as facts, warnings
//! and the actions an owner could take, and never repairs anything.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nightshift_domain::inbox;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::{offer, InPlace, Offer, Record};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::{count_boxes, open_boxes_anywhere};
use nightshift_domain::state_kind::StateKind;
use nightshift_domain::template_copy::{self, Line};

use crate::checkout::provision;
use crate::checkout::repositories;
use crate::checkout::work_target;
use crate::host::accounts;
use crate::host::hosts;
use crate::installed::installs;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder, kind, version_text};
use crate::project::work_mode::WorkMode;
use crate::project::workspace::{
    explained, in_use, records_name, Choice, ChosenBy, Explained, WorkspaceError,
};
use crate::receipt::receipts;
use crate::record::migrate;
use crate::record::said::said;
pub use crate::record::said::{Listed, Said, Value, Words};
use crate::rules::policy_view;
use crate::shift::shift_page::REVIEW_DISPOSITIONS;
use crate::shift::shift_records;
use crate::shift::status;

mod older;
mod records;
mod registered;
mod rules;
mod session;
mod shift;
mod target;
mod templates;
mod versions;

use records::{inbox_lines, moved, policy, provisioning, punch};
use shift::{deadline, markers, shift_state, state};
use target::{damaged, tracked, work};

/// How sure an action is.
#[derive(Clone, Copy)]
enum Act {
    Safe,
    Confirm,
    Blocked,
}

/// Where the report was asked from: the folder named, and the workspace it belongs to.
pub struct Origin {
    pub host: PathBuf,
    pub workspace: PathBuf,
    /// Whether the folder named has a link.
    pub linked: bool,
    /// The records folder of the workspace, or why it cannot be told.
    pub kept: Result<Choice, WorkspaceError>,
    /// The core that answers: its version, and the app contract it speaks.
    pub core: &'static str,
    pub contract: String,
    /// What a migration of the project would do, worked out once for the reports of all its shifts.
    pub migration: OnceLock<Vec<Record>>,
}

impl Origin {
    /// What `ns migrate-state` would do in the project of `site`; nothing where it refuses.
    fn migration(&self, site: &Site) -> &[Record] {
        self.migration.get_or_init(|| {
            Site::open(site.workspace(), None)
                .ok()
                .and_then(|project| migrate::plan(&project).ok())
                .map_or_default(|plan| plan.records)
        })
    }

    /// The folder named, as a command takes it.
    fn as_argument(&self) -> String {
        crate::project::paths::as_argument(&self.host)
    }

    /// How the link of the folder named stands.
    fn link(&self) -> &'static str {
        match &self.kept {
            _ if !self.linked => "absent",
            Err(
                WorkspaceError::Link(_)
                | WorkspaceError::Unaccepted { .. }
                | WorkspaceError::Gone {
                    by: ChosenBy::Link, ..
                },
            ) => "invalid",
            _ => "valid",
        }
    }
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
    /// What a page words `text` from.
    pub words: Words,
    pub action: Option<String>,
    /// What a page words `action` from.
    pub advice: Option<Words>,
    /// The arguments of the `ns` command that makes the fix, without the project.
    pub fix: Option<Vec<String>>,
    /// What the owner can choose between, when only they can say: the shift each choice is about,
    /// and the arguments of the command that makes it.
    pub choices: Vec<(String, Vec<String>)>,
    /// What two files the finding is about say differently, for a page to show beside it.
    pub difference: Vec<Line>,
}

#[derive(Default)]
struct Report {
    facts: Vec<String>,
    warns: Vec<String>,
    actions: Vec<String>,
    /// The part of the project the lines being added are about.
    area: &'static str,
    findings: Vec<Finding>,
    /// The shift the report is about, by the name a command takes.
    shift: Option<String>,
}

impl Report {
    fn found(&mut self, level: Level, said: Said) {
        self.findings.push(Finding {
            level,
            area: self.area,
            text: said.text,
            words: said.words,
            action: None,
            advice: None,
            fix: None,
            choices: Vec::new(),
            difference: Vec::new(),
        });
    }
    fn fact(&mut self, said: Said) {
        self.facts.push(said.text.clone());
        self.found(Level::Works, said);
    }
    /// Something that works and only the page lists, such as a version: the text report names it
    /// when it is wrong.
    fn fine(&mut self, said: Said) {
        self.found(Level::Works, said);
    }
    fn warn(&mut self, said: Said) {
        self.warns.push(said.text.clone());
        self.found(Level::Attention, said);
    }
    /// A warning about something Nightshift cannot work without.
    fn broken(&mut self, said: Said) {
        self.warns.push(said.text.clone());
        self.found(Level::Broken, said);
    }
    fn act(&mut self, how: Act, said: Said) {
        let tag = match how {
            Act::Safe => "safe",
            Act::Confirm => "confirm",
            Act::Blocked => "blocked",
        };
        self.actions.push(format!("[{tag}] {}", said.text));
        // What to do belongs to the warning it follows.
        if let Some(last) = self
            .findings
            .last_mut()
            .filter(|f| f.level != Level::Works && f.action.is_none())
        {
            let said = said.map_text(&in_short);
            last.action = Some(said.text);
            last.advice = Some(said.words);
        }
    }
    /// A change the records can have, and the `ns` command that makes it once the owner agrees. It is a
    /// finding of its own, whatever was warned about before it.
    fn offer(&mut self, said: Said, command: &[&str]) {
        self.actions.push(format!("[confirm] {}", said.text));
        self.found(Level::Attention, said.map_text(&in_short));
        self.fix(command);
    }
    /// How a page words the last warning and what to do about it; the text report keeps its own.
    fn say(&mut self, said: Said, action: Option<Said>) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            last.text = said.text;
            last.words = said.words;
            let action = action.map(|a| a.map_text(&in_short));
            last.action = action.as_ref().map(|a| a.text.clone());
            last.advice = action.map(|a| a.words);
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
    /// What the two files the last warning is about say differently; the text report lists the lines
    /// only one of them has.
    fn differs(&mut self, lines: &[Line]) {
        let differing = template_copy::differing(lines);
        self.warns
            .extend(differing.iter().map(|l| format!("  {l}")));
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            last.difference = lines.to_vec();
        }
    }
    /// Reset, for a warning about runtime state nothing else can set right.
    fn reset(&mut self) {
        if let Some(shift) = self.shift.clone() {
            self.fix(&["reset-shift", "--shift", &shift]);
        }
    }
    /// The choice about `shift` that `command` makes, for what the last warning leaves to the owner.
    fn choice(&mut self, shift: &str, command: &[&str]) {
        if let Some(last) = self.findings.last_mut().filter(|f| f.level != Level::Works) {
            let command = command.iter().map(|w| (*w).to_owned()).collect();
            last.choices.push((shift.to_owned(), command));
        }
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

/// The command that stops the shift of `site` at once, before its project is named. It names the
/// shift where the project has several, since it stops none without a name there.
fn stop_command(site: &Site) -> String {
    format!("{}{}", command("stop-shift"), site.shift_option())
}

/// The report of a host folder whose workspace has no records folder.
#[must_use]
pub fn missing(origin: &Origin) -> String {
    examine_missing(origin).0
}

/// The report of a host folder whose workspace has no records folder, or one that cannot be told,
/// with its findings.
#[must_use]
pub fn examine_missing(origin: &Origin) -> (String, Vec<Finding>) {
    let mut r = opening(origin);
    if origin.kept.is_ok() {
        r.broken(said!(
            "notSetUp",
            "no {records}/ at {workspace}",
            records = records_name(&origin.workspace),
            workspace = origin.workspace.display()
        ));
        r.act(
            Act::Confirm,
            said!(
                "notSetUp",
                "run Nightshift setup from the project you want to change (not a ChatGPT scratch workspace)"
            ),
        );
    }
    r.area = "versions";
    versions::versions(&mut r, origin);
    let mut out = format!(
        "Nightshift Doctor\nHost:        {}\nWorkspace:   {}\nLink:        {}\nNightshift:  missing\n",
        origin.host.display(),
        origin.workspace.display(),
        origin.link()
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

/// What every report says first: the workspace and the records folder in use, or why that folder
/// cannot be told and what puts it right.
fn opening(origin: &Origin) -> Report {
    let mut r = Report {
        area: "project",
        ..Report::default()
    };
    let kept = match &origin.kept {
        Ok(kept) => kept,
        Err(e) => {
            let Explained { wrong, fix, .. } = explained(e);
            r.broken(wrong);
            r.act(Act::Confirm, fix);
            return r;
        }
    };
    if origin.host == origin.workspace {
        r.fact(said!(
            "unlinked",
            "task root is the workspace: {host}",
            host = origin.host.display()
        ));
    } else {
        r.fact(said!(
            "linked",
            "task root {host} links to workspace {workspace}",
            host = origin.host.display(),
            workspace = origin.workspace.display()
        ));
    }
    if let Some(said) = in_use(kept) {
        r.fact(said);
    }
    r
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
        origin.link(),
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
    let mut r = opening(origin);
    r.shift = site.selected_shift();
    r.area = "records";
    moved(&mut r, site);
    tracked(&mut r, site);
    let state_kind = kind(site.workspace());
    let mut seen = Seen {
        armed: site.path("armed").is_some_and(|p| p.holds_file()),
        open: 0,
        ticked: 0,
        stop: site.path("stop").is_some_and(|p| p.holds_file()),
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
    let staged = punch(&mut r, site, &mut seen, unusable_receipts);
    r.area = "records";
    inbox_lines(&mut r, site);
    older::older_records(&mut r, site);
    damaged(&mut r, site, origin);
    r.area = "shifts";
    let marks = markers(&mut r, site, &mut seen);
    state(&mut r, site, origin, &seen, &marks);
    r.area = "deadline";
    deadline(&mut r, site);
    r.area = "shifts";
    shift_state(&mut r, site, origin, &seen, staged);
    r.area = "rules";
    rules::rules(&mut r, site, origin);
    r.area = "templates";
    if let Some(plugin) = plugin::root() {
        templates::templates(&mut r, site, &plugin);
    }
    r.area = "hosts";
    session::session(&mut r, site, &mut seen);
    session::lease_lines(&mut r, site, origin, &mut seen);
    r.area = "watchman";
    session::watchman(&mut r, site, &seen);
    session::liveness(&mut r, site);
    if !seen.transcript.is_empty()
        && !crate::system::agent_records::kept(Path::new(&seen.transcript)).holds_file()
    {
        r.warn(said!(
            "transcriptUnreadable",
            "recorded transcript/rollout path is not a readable file"
        ));
    }
    r.area = "versions";
    versions::versions(&mut r, origin);
    r.area = "project";
    let support = site.path("support").unwrap_or_default();
    r.act(
        Act::Confirm,
        said!(
            "supportBundle",
            "export a local support bundle with {command} — written under {path}/, never uploaded",
            command = command("export-support"),
            path = support.display()
        ),
    );
    r.act(
        Act::Blocked,
        said!(
            "doctorRepairsNothing",
            "Doctor never repairs, arms, stops, revives, or deletes"
        ),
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

/// How Nightshift stands in each host whose CLI is on this computer, and in each account of it: whether a copy with a
/// runtime is installed and its hooks are loaded. A host without them runs a shift that nothing
/// guards or records.
#[must_use]
pub fn host_hooks() -> Vec<Finding> {
    hosts::names()
        .into_iter()
        .filter(|host| crate::host::cli::found(host).path.is_some())
        .flat_map(|host| {
            let accounts = accounts::added(host);
            std::iter::once(hooks_finding(host, None))
                .chain(
                    accounts
                        .into_iter()
                        .map(|(id, folder)| hooks_finding(host, Some((&id, &folder)))),
                )
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A sentence written elsewhere under a key of its own, with no values: a host's own settings
/// file, or a table of codes. A page that has no wording for the key shows the sentence.
fn keyed(key: String, text: String) -> Said {
    Said {
        text,
        words: Words {
            key,
            values: Vec::new(),
        },
    }
}

/// A sentence a host's own settings file writes, under `key` and the host.
fn host_said(key: &str, host: &str, text: String) -> Said {
    keyed(format!("{key}.{host}"), text)
}

/// How a host's copy of Nightshift stands: the level, what is found, what to do about it, and
/// whether installing the plugin is the fix.
type Standing = (Level, Said, Option<Said>, bool);

/// `account` is the id and the settings folder of the account it is about; left out, the host itself.
fn hooks_finding(host: &str, account: Option<(&str, &Path)>) -> Finding {
    let title = accounts::title(host, account.map(|(id, _)| id));
    let (level, said, action, installs) = standing(host, &title, account.map(|(_, folder)| folder));
    let installable = hosts::field(host, "PLUGIN_INSTALL").is_some_and(|c| !c.is_empty());
    let (action, fix) = match (installs, installable) {
        (true, true) if account.is_some() => (
            Some(said!(
                "installPluginInAccount",
                "open {agent} on the app's Agents page and press Install Nightshift",
                agent = title
            )),
            None,
        ),
        (true, true) => (
            Some(said!(
                "installPlugin",
                "install the Nightshift plugin into {agent}, or update the copy it has, with ns repair hooks --host {host}",
                agent = title,
                host = host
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
                    .map_or_else(
                        || {
                            said!(
                                "installPluginByHand",
                                "install the Nightshift plugin into {agent} from its own guide; Doctor does not install it",
                                agent = title
                            )
                        },
                        |steps| host_said("installSteps", host, steps),
                    ),
            ),
            None,
        ),
        (false, _) => (action, None),
    };
    Finding {
        level,
        area: "hooks",
        text: said.text,
        words: said.words,
        action: action.as_ref().map(|a| a.text.clone()),
        advice: action.map(|a| a.words),
        fix,
        choices: Vec::new(),
        difference: Vec::new(),
    }
}

/// How `host`, which a person knows as `title`, stands with Nightshift.
fn standing(host: &str, title: &str, account: Option<&Path>) -> Standing {
    use crate::host::host_adapter::HooksState;
    use crate::installed::installs::Integration;
    let works = |said: Said| (Level::Works, said, None, false);
    let install = |said: Said| (Level::Broken, said, None, true);
    match installs::integration_in(host, account) {
        Integration::Installed { root } => {
            match crate::host::host_adapter::hooks_state_in(host, account, &root) {
                HooksState::On => works(said!(
                    "hooksOn",
                    "{agent}'s Nightshift hooks are loaded",
                    agent = title
                )),
                HooksState::Off => (
                    Level::Broken,
                    said!(
                        "hooksOff",
                        "{agent}'s Nightshift plugin is turned off in its own settings, so its hooks do not run",
                        agent = title
                    ),
                    Some(said!(
                        "hooksOff",
                        "turn the Nightshift plugin on in {agent}'s plugin settings; Doctor changes no host's settings",
                        agent = title
                    )),
                    false,
                ),
                HooksState::Held => (
                    Level::Attention,
                    said!(
                        "hooksHeld",
                        "{agent} holds Nightshift's hooks until you allow them again, because the plugin changed since you last did, so nothing guards or records a shift there",
                        agent = title
                    ),
                    hosts::field(host, "HOOKS_TRUST")
                        .filter(|h| !h.is_empty())
                        .map(|h| host_said("hooksTrust", host, h)),
                    false,
                ),
                HooksState::Unknown => (
                    Level::Attention,
                    said!(
                        "hooksUnseen",
                        "{agent} has not worked with this version of Nightshift yet, so nothing shows whether its hooks run",
                        agent = title
                    ),
                    hosts::field(host, "HOOKS_TRUST")
                        .filter(|h| !h.is_empty())
                        .map(|h| host_said("hooksTrust", host, h)),
                    false,
                ),
            }
        }
        Integration::SkillsOnly { .. } => install(said!(
            "skillsOnly",
            "{agent} has Nightshift's skills and no runtime, so its hooks cannot run and nothing supervises a shift there",
            agent = title
        )),
        Integration::Unusable { why, .. } => install(said!(
            "runtimeUnusable",
            "{agent} has a Nightshift copy whose runtime cannot run ({why}), so its hooks cannot run",
            agent = title,
            why = why
        )),
        Integration::Absent => install(said!(
            "pluginAbsent",
            "{agent} has no Nightshift plugin installed, so nothing guards or records a shift it runs",
            agent = title
        )),
        Integration::Unknown { verify } => (
            Level::Attention,
            said!(
                "pluginsUnreadable",
                "{agent}'s record of its plugins cannot be read, so nothing is known about its Nightshift hooks",
                agent = title
            ),
            Some(verify)
                .filter(|v| !v.is_empty())
                .map(|v| host_said("pluginsVerify", host, v)),
            false,
        ),
    }
}

/// A project hooks file that runs Nightshift's own hook scripts on top of a host's installed copy.
fn project_hooks(r: &mut Report, origin: &Origin, site: &Site, target: &str) {
    let roots = [origin.host.as_path(), site.workspace(), Path::new(target)];
    for host in crate::host::hosts::names() {
        host_project_hooks(r, host, &roots);
    }
}

/// The project hooks files of one installed host, under each of `roots`, that run Nightshift's
/// hook scripts.
fn host_project_hooks(r: &mut Report, host: &str, roots: &[&Path]) {
    let Some((rel, scripts)) = crate::host::hosts::adapter(host)
        .and_then(crate::host::host_adapter::HostAdapter::project_hooks)
    else {
        return;
    };
    if installs::current(host).is_none() {
        return;
    }
    let title = crate::host::hosts::field(host, "TITLE")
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
            r.warn(said!(
                "projectHooks",
                "project hooks file {path} points at Nightshift's hook scripts while the {agent} plugin is installed; remove {path}",
                path = key,
                agent = title
            ));
            r.act(
                Act::Confirm,
                said!(
                    "projectHooks",
                    "remove {path}; the installed {agent} plugin already runs these hooks, and Doctor does not delete the file",
                    path = key,
                    agent = title
                ),
            );
        }
    }
}

/// The hooks file at `rel` under `root`, when it is a file, with the resolved path it is told by.
fn hooks_file(root: &Path, rel: &str) -> Option<(PathBuf, String)> {
    if root.as_os_str().is_empty() {
        return None;
    }
    let file = root.join(rel);
    if !file.holds_file() {
        return None;
    }
    let folder = Path::new(rel).parent().unwrap_or(Path::new(""));
    let name = Path::new(rel).file_name().unwrap_or_default();
    let key = crate::system::fs::resolved(root.join(folder)).map_or_else(
        |_| file.display().to_string(),
        |d| d.join(name).display().to_string(),
    );
    Some((file, key))
}
