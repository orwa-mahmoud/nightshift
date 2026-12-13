//! `ns schedule add|list|show|change|pause|resume|remove`: the Markdown records of schedules and
//! of each of their runs. They start nothing and register nothing.
//!
//! A project schedule lives in the project's schedules folder, a person-wide one in the per-user
//! Nightshift folder; each run is its own file under `schedules/runs/<schedule-id>/`. Every write
//! holds the schedules folder's lock, which the other runtime takes too.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::record;
use nightshift_domain::schedule::{
    self as rules, date_ok, id_ok, opt_line, plain, print_line, utc_ok, whole,
};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;

const COMMANDS: [&str; 7] = ["add", "list", "show", "change", "pause", "resume", "remove"];
const VALUED: [&str; 36] = [
    "--project",
    "--at",
    "--agent",
    "--target",
    "--scope",
    "--name",
    "--cadence",
    "--every",
    "--time",
    "--weekdays",
    "--monthday",
    "--date",
    "--timezone",
    "--prompt",
    "--skill",
    "--plan",
    "--clean",
    "--context",
    "--host",
    "--model",
    "--effort",
    "--overlap",
    "--missed",
    "--limit",
    "--until",
    "--projects",
    "--schedule",
    "--id",
    "--outcome",
    "--started",
    "--ended",
    "--minutes",
    "--tokens",
    "--session",
    "--shift",
    "--note",
];
const RUN_FIELDS: [&str; 8] = [
    "outcome", "started", "ended", "minutes", "tokens", "session", "shift", "note",
];
const LOCK_TRIES: u32 = 20;

type Out<T> = Result<T, String>;

/// Whether the command line names a record command, skipping the values of flags that take one.
pub fn is_record(args: &[String]) -> bool {
    let mut take = false;
    for arg in args {
        if take {
            take = false;
            continue;
        }
        if VALUED.contains(&arg.as_str()) {
            take = true;
        } else if COMMANDS.contains(&arg.as_str()) {
            return true;
        }
    }
    false
}

/// The command line: the command, its positional id, and each flag given.
#[derive(Default)]
struct Flags {
    project: Option<PathBuf>,
    cmd: String,
    pos: String,
    seen: BTreeSet<String>,
    values: BTreeMap<String, String>,
}

/// What `f` sets `key` to: nothing when it is not given, an empty value to clear it, or the
/// value `read` takes; `refused` when `read` refuses it.
fn given(
    f: &Flags,
    key: &str,
    read: impl Fn(&str) -> Option<String>,
    refused: &str,
) -> Out<Option<String>> {
    if !f.seen(key) {
        return Ok(None);
    }
    let raw = f.trimmed(key);
    if raw.is_empty() {
        return Ok(Some(raw));
    }
    read(&raw).map(Some).ok_or_else(|| refused.to_owned())
}

impl Flags {
    /// Keeps the value of a valued flag: the project, or the record field the flag names.
    fn take_value(&mut self, arg: &str, value: String) {
        if arg == "--project" {
            self.project = Some(PathBuf::from(value));
            return;
        }
        let key = match arg {
            "--timezone" => "timezone",
            "--schedule" => "schedule",
            other => &other[2..],
        };
        self.seen.insert(key.into());
        self.values.insert(key.into(), value);
    }

    /// Keeps a bare word: the record command, one at a time, then the one id it acts on.
    fn take_word(&mut self, arg: &str) -> Out<()> {
        if COMMANDS.contains(&arg) {
            if !self.cmd.is_empty() {
                return Err("one record command at a time".into());
            }
            arg.clone_into(&mut self.cmd);
            return Ok(());
        }
        if self.cmd.is_empty() || !self.pos.is_empty() {
            return Err(format!("unknown argument: {arg}"));
        }
        arg.clone_into(&mut self.pos);
        Ok(())
    }

    fn seen(&self, key: &str) -> bool {
        self.seen.contains(key)
    }

    fn raw(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_default()
    }

    fn trimmed(&self, key: &str) -> String {
        self.raw(key).trim().to_owned()
    }

    /// The id a command acts on: the positional one, else `--id`.
    fn id(&self, cmd: &str) -> Out<String> {
        let id = if self.pos.is_empty() {
            self.trimmed("id")
        } else {
            self.pos.clone()
        };
        if id.is_empty() {
            return Err(format!("{cmd} needs an id"));
        }
        Ok(id)
    }

    fn scope(&self) -> String {
        if self.seen("scope") {
            self.trimmed("scope")
        } else {
            String::new()
        }
    }

    fn run_fields(&self) -> bool {
        RUN_FIELDS.iter().any(|k| self.seen(k))
    }
}

fn parse(args: &[String]) -> Out<Flags> {
    let mut f = Flags::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--at" | "--agent" | "--target" | "--list" | "--remove" | "--preflight" => {
                return Err(format!("a record command cannot be combined with {arg}"));
            }
            "--run" => {
                f.seen.insert("run".into());
            }
            _ if VALUED.contains(&arg) => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| format!("{arg} needs a value"))?;
                f.take_value(arg, value);
                i += 1;
            }
            _ if arg.starts_with("--") => return Err(format!("unknown argument: {arg}")),
            _ => f.take_word(arg)?,
        }
        i += 1;
    }
    if f.cmd.is_empty() {
        return Err("missing a record command".into());
    }
    if f.seen("id") && !f.pos.is_empty() && f.pos != f.raw("id") {
        return Err("pass the id once".into());
    }
    Ok(f)
}

/// `ns schedule <record command> ...`.
pub fn run(args: &[String]) -> u8 {
    let result = parse(args).and_then(|f| {
        let mut ctx = Ctx {
            flags: f,
            ws: None,
            project_dir: None,
            lock: None,
        };
        ctx.dispatch()
    });
    match result {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(message) => {
            eprintln!("schedule: {message}");
            1
        }
    }
}

/// The project's schedules folder, once looked up: `None` when the workspace has no site.
#[derive(Clone)]
struct ProjectDir(Option<PathBuf>);

/// A record verb's state: the flags, the workspace once resolved, and the lock it holds.
struct Ctx {
    flags: Flags,
    ws: Option<PathBuf>,
    project_dir: Option<ProjectDir>,
    lock: Option<PidLock>,
}

fn header(file: &Path, key: &str) -> String {
    if !is_plain_file(file) {
        return String::new();
    }
    let text = fs::read_to_string(file).unwrap_or_default();
    record::get(&text, key).trim_end_matches('\n').to_owned()
}

fn body(file: &Path) -> String {
    if !is_plain_file(file) {
        return String::new();
    }
    let text = fs::read_to_string(file).unwrap_or_default();
    record::body(&text).trim_end_matches('\n').to_owned()
}

fn plain_dir(dir: &Path) -> bool {
    dir.is_dir() && !dir.is_symlink()
}

/// The entries of `dir` a glob would list, sorted by name.
fn entries(dir: &Path) -> Vec<PathBuf> {
    // A glob leaves dot-files out; so do these.
    let mut all: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|it| {
        it.filter_map(Result::ok)
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path())
            .collect()
    });
    all.sort();
    all
}

fn person_dir() -> Result<PathBuf, String> {
    nightshift_infra::paths::user_folder()
        .map(|f| f.join("schedules"))
        .ok_or_else(|| "no per-user folder for person schedules: set HOME".to_owned())
}

/// The schedule file in `dir` that carries `id`.
fn find_in(dir: &Path, id: &str) -> Option<PathBuf> {
    if !plain_dir(dir) {
        return None;
    }
    let suffix = format!("-{id}.md");
    entries(dir).into_iter().find(|f| {
        f.file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with(&suffix))
            && is_plain_file(f)
            && header(f, "id") == id
    })
}

fn run_taken(dir: &Path, id: &str) -> bool {
    let runs = dir.join("runs");
    plain_dir(&runs)
        && entries(&runs).iter().filter(|d| plain_dir(d)).any(|d| {
            let f = d.join(format!("{id}.md"));
            is_plain_file(&f) && header(&f, "id") == id
        })
}

/// Write `text` over `dest` through a file beside it; a link is not replaced.
fn write_atomic(dest: &Path, text: &str) -> Out<()> {
    let dir = dest.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        std::process::id(),
        nightshift_infra::ids::random_hex(8)
    ));
    if fs::write(&tmp, text).is_err() {
        drop(fs::remove_file(&tmp));
        return Err(format!("cannot write {}", dest.display()));
    }
    if dest.is_symlink() {
        drop(fs::remove_file(&tmp));
        return Err(format!("refusing to replace a link: {}", dest.display()));
    }
    fs::rename(&tmp, dest).map_err(|_| {
        drop(fs::remove_file(&tmp));
        format!("cannot write {}", dest.display())
    })
}

fn utc_now() -> String {
    nightshift_infra::clock::utc_moment()
}

/// A field, the test its value passes when it has one, and what to say when it fails.
type Check = (&'static str, fn(&str) -> bool, &'static str);

/// One schedule record's fields, as its header and body hold them.
#[derive(Clone, Default)]
struct Sched {
    f: BTreeMap<&'static str, String>,
    prompt: String,
    context: String,
}

const SCHED_KEYS: [&str; 24] = [
    "id", "scope", "name", "status", "cadence", "every", "time", "weekdays", "monthday", "date",
    "timezone", "kind", "skill", "plan", "host", "model", "effort", "overlap", "missed", "limit",
    "until", "projects", "created", "clean",
];

impl Sched {
    fn get(&self, k: &str) -> &str {
        self.f.get(k).map_or("", String::as_str)
    }

    fn set(&mut self, k: &'static str, v: impl Into<String>) {
        self.f.insert(k, v.into());
    }

    fn blank() -> Self {
        let mut s = Self::default();
        s.set("scope", "project");
        s.set("status", "active");
        s.set("overlap", "skip");
        s.set("missed", "run");
        s
    }

    fn load(file: &Path) -> Out<Self> {
        let mut s = Self::default();
        for k in SCHED_KEYS {
            s.set(k, header(file, k));
        }
        for (k, default) in [("status", "active"), ("overlap", "skip"), ("missed", "run")] {
            if s.get(k).is_empty() {
                s.set(k, default);
            }
        }
        if s.get("kind") == "prompt" {
            let (p, c) = rules::prompt_parts(&body(file))
                .ok_or_else(|| format!("schedule record has no prompt: {}", file.display()))?;
            s.prompt = p;
            s.context = c;
        }
        Ok(s)
    }

    fn when(&self) -> String {
        rules::when(
            self.get("cadence"),
            self.get("every"),
            self.get("time"),
            self.get("weekdays"),
            self.get("monthday"),
            self.get("date"),
        )
        .unwrap_or_else(|| self.get("cadence").to_owned())
    }

    fn render(&self) -> String {
        let mut out = String::from("---\n");
        for k in SCHED_KEYS {
            let v = self.get(k);
            let always = matches!(
                k,
                "id" | "scope"
                    | "name"
                    | "status"
                    | "cadence"
                    | "kind"
                    | "overlap"
                    | "missed"
                    | "created"
            );
            if always {
                writeln!(out, "{k}: {v}").expect("a String takes any text");
            } else {
                out.push_str(&opt_line(k, v));
            }
        }
        writeln!(out, "---\n# {}", self.get("name")).expect("a String takes any text");
        if self.get("kind") == "prompt" {
            write!(out, "\n## Prompt\n\n{}", self.prompt).expect("a String takes any text");
            if !self.context.is_empty() {
                write!(out, "\n## Context\n\n{}", self.context).expect("a String takes any text");
            }
        }
        out.push('\n');
        out
    }

    fn print(&self, file: &Path) -> String {
        let mut out = format!("schedule {}\nfile: {}\n", self.get("id"), file.display());
        for k in SCHED_KEYS.iter().filter(|k| **k != "id") {
            let v = self.get(k);
            if matches!(
                *k,
                "scope" | "name" | "status" | "cadence" | "kind" | "overlap" | "missed" | "created"
            ) {
                writeln!(out, "{k}: {v}").expect("a String takes any text");
            } else {
                out.push_str(&print_line(k, v));
            }
        }
        writeln!(out, "when: {}", self.when()).expect("a String takes any text");
        out.push_str(&print_line("prompt", &self.prompt));
        out.push_str(&print_line("context", &self.context));
        let runs = run_lines(file.parent().unwrap_or(Path::new(".")), self.get("id"));
        if runs.is_empty() {
            out.push_str("runs: none\n");
        } else {
            write!(out, "runs:\n{runs}\n").expect("a String takes any text");
        }
        out
    }

    fn validate(&self) -> Out<()> {
        let die = |m: &str| Err(m.to_owned());
        if !plain(self.get("name"), 200) {
            return die("--name needs one line, at most 200 characters");
        }
        if !matches!(self.get("scope"), "project" | "person") {
            return die("--scope must be project or person");
        }
        if !matches!(self.get("status"), "active" | "paused") {
            return die("status must be active or paused");
        }
        self.validate_cadence()?;
        self.validate_kind()?;
        if !matches!(self.get("overlap"), "skip" | "queue") {
            return die("--overlap must be skip or queue");
        }
        if !matches!(self.get("missed"), "run" | "skip") {
            return die("--missed must be run or skip");
        }
        if self.get("scope") != "person" && !self.get("projects").is_empty() {
            return die("--projects is only for a person-wide schedule");
        }
        let checks: [Check; 5] = [
            ("skill", rules::skill_ok, "--skill needs a skill name"),
            (
                "timezone",
                rules::zone_ok,
                "--timezone needs a name such as America/New_York",
            ),
            ("until", date_ok, "--until needs a real YYYY-MM-DD"),
            ("time", rules::time_ok, "--time needs a 24-hour HH:MM"),
            ("date", date_ok, "--date needs a real YYYY-MM-DD"),
        ];
        for (k, ok, message) in checks {
            if !self.get(k).is_empty() && !ok(self.get(k)) {
                return die(message);
            }
        }
        Ok(())
    }

    fn validate_cadence(&self) -> Out<()> {
        let cadence = self.get("cadence");
        let set = |keys: &[&str]| keys.iter().any(|k| !self.get(k).is_empty());
        let (needs, needed, others, only): (&[&str], String, &[&str], String) = match cadence {
            "minutes" | "hours" => (
                &["every"],
                format!("--cadence {cadence} needs --every"),
                &["time", "weekdays", "monthday", "date"],
                format!("--cadence {cadence} only takes --every"),
            ),
            "daily" => (
                &["time"],
                "--cadence daily needs --time".into(),
                &["every", "weekdays", "monthday", "date"],
                "--cadence daily only takes --time".into(),
            ),
            "weekly" => (
                &["time", "weekdays"],
                "--cadence weekly needs --time and --weekdays".into(),
                &["every", "monthday", "date"],
                "--cadence weekly only takes --time and --weekdays".into(),
            ),
            "monthly" => (
                &["time", "monthday"],
                "--cadence monthly needs --time and --monthday".into(),
                &["every", "weekdays", "date"],
                "--cadence monthly only takes --time and --monthday".into(),
            ),
            "once" => (
                &["date"],
                "--cadence once needs --date".into(),
                &["every", "weekdays", "monthday"],
                "--cadence once only takes --date and --time".into(),
            ),
            _ => {
                return Err(
                    "--cadence must be minutes, hours, daily, weekly, monthly or once".into(),
                )
            }
        };
        if needs.iter().any(|k| self.get(k).is_empty()) {
            return Err(needed);
        }
        if set(others) {
            return Err(only);
        }
        Ok(())
    }

    fn validate_kind(&self) -> Out<()> {
        match self.get("kind") {
            "prompt" => self.validate_prompt(),
            "plan" => self.validate_plan(),
            "clean" => self.validate_clean(),
            _ => Err("a schedule needs --prompt, --plan or --clean".to_owned()),
        }
    }

    /// A prompt schedule: a prompt and no plan, neither it nor its context with a record heading.
    fn validate_prompt(&self) -> Out<()> {
        if self.prompt.is_empty() {
            return Err("a prompt schedule needs --prompt".to_owned());
        }
        if !self.get("plan").is_empty() {
            return Err("pass --prompt or --plan, not both".to_owned());
        }
        if !rules::no_marker(&self.prompt) {
            return Err("prompt cannot contain a record heading".to_owned());
        }
        if !rules::no_marker(&self.context) {
            return Err("context cannot contain a record heading".to_owned());
        }
        Ok(())
    }

    /// A plan schedule: a plan, and none of what only a prompt takes.
    fn validate_plan(&self) -> Out<()> {
        if self.get("plan").is_empty() {
            return Err("a plan schedule needs --plan".to_owned());
        }
        if !self.prompt.is_empty() {
            return Err("pass --prompt or --plan, not both".to_owned());
        }
        if !self.get("skill").is_empty() {
            return Err("--skill is only for a prompt".to_owned());
        }
        if !self.context.is_empty() {
            return Err("--context is only for a prompt".to_owned());
        }
        Ok(())
    }

    /// A cleanup schedule: a project's, previewing or applying, and starting no agent.
    fn validate_clean(&self) -> Out<()> {
        if !matches!(self.get("clean"), "preview" | "apply") {
            return Err("--clean is preview or apply".to_owned());
        }
        if self.get("scope") != "project" {
            return Err("a cleanup schedule belongs to a project".to_owned());
        }
        if !self.prompt.is_empty() || !self.get("plan").is_empty() || !self.get("skill").is_empty()
        {
            return Err("a cleanup schedule starts no agent: pass --clean alone".to_owned());
        }
        Ok(())
    }

    /// The flags given, over the record's fields.
    fn apply(&mut self, f: &Flags) -> Out<()> {
        if f.seen("prompt") && f.seen("plan") {
            return Err("pass --prompt or --plan, not both".into());
        }
        for k in ["scope", "name"] {
            if f.seen(k) {
                self.set(k, f.trimmed(k));
            }
        }
        if f.seen("cadence") {
            let cadence = f.trimmed("cadence");
            let clears: &[&'static str] = match cadence.as_str() {
                "minutes" | "hours" => &["every", "time", "weekdays", "monthday", "date"],
                "daily" => &["every", "weekdays", "monthday", "date"],
                "weekly" => &["every", "monthday", "date"],
                "monthly" => &["every", "weekdays", "date"],
                "once" => &["every", "weekdays", "monthday"],
                _ => &[],
            };
            for k in clears {
                if !f.seen(k) {
                    self.set(k, "");
                }
            }
            self.set("cadence", cadence);
        }
        self.apply_when(f)?;
        self.apply_work(f)?;
        self.apply_limits(f)
    }

    fn apply_when(&mut self, f: &Flags) -> Out<()> {
        if f.seen("every") {
            let n = whole(&f.trimmed("every"), 1, 1_000_000)
                .ok_or("--every needs a whole number, at least 1")?;
            self.set("every", n);
        }
        if f.seen("time") {
            self.set("time", f.trimmed("time"));
        }
        if f.seen("weekdays") {
            let days = rules::weekdays(&f.trimmed("weekdays"))
                .ok_or("--weekdays needs days such as mon,wed,fri")?;
            self.set("weekdays", days);
        }
        if f.seen("monthday") {
            let d = whole(&f.trimmed("monthday"), 1, 31)
                .ok_or("--monthday needs a day from 1 to 31")?;
            self.set("monthday", d);
        }
        for k in ["date", "timezone"] {
            if f.seen(k) {
                self.set(k, f.trimmed(k));
            }
        }
        Ok(())
    }

    fn apply_work(&mut self, f: &Flags) -> Out<()> {
        if f.seen("prompt") {
            self.set("kind", "prompt");
            self.prompt = f.raw("prompt");
            self.set("plan", "");
        }
        if f.seen("plan") {
            self.set("kind", "plan");
            self.set("plan", f.trimmed("plan"));
            self.prompt.clear();
            self.context.clear();
            self.set("skill", "");
        }
        if f.seen("clean") && (f.seen("prompt") || f.seen("plan") || f.seen("skill")) {
            return Err("a cleanup schedule starts no agent: pass --clean alone".to_owned());
        }
        if f.seen("clean") {
            self.set("kind", "clean");
            self.set("clean", f.trimmed("clean"));
            self.prompt.clear();
            self.context.clear();
            self.set("plan", "");
            self.set("skill", "");
        }
        if f.seen("skill") {
            self.set("skill", f.trimmed("skill"));
        }
        if f.seen("context") {
            self.context = f.raw("context");
        }
        for k in ["host", "model", "effort"] {
            if f.seen(k) {
                let v = f.trimmed(k);
                if !v.is_empty() && !plain(&v, 200) {
                    return Err(format!("--{k} needs one line, at most 200 characters"));
                }
                self.set(k, v);
            }
        }
        Ok(())
    }

    fn apply_limits(&mut self, f: &Flags) -> Out<()> {
        for k in ["overlap", "missed"] {
            if f.seen(k) {
                self.set(k, f.trimmed(k));
            }
        }
        if let Some(v) = given(
            f,
            "limit",
            |raw| whole(raw, 1, 1_000_000),
            "--limit needs a whole number of minutes, at least 1",
        )? {
            self.set("limit", v);
        }
        if f.seen("until") {
            let v = f.trimmed("until");
            if !v.is_empty() {
                self.set("status", "paused");
            }
            self.set("until", v);
        }
        if let Some(v) = given(
            f,
            "projects",
            rules::projects,
            "--projects needs a comma-separated list",
        )? {
            self.set("projects", v);
        }
        if !self.get("plan").is_empty() && !plain(self.get("plan"), 200) {
            return Err("--plan needs one line, at most 200 characters".into());
        }
        if self.prompt.chars().count() > 16000 || self.context.chars().count() > 16000 {
            return Err("prompt and context stay within 16000 characters".into());
        }
        Ok(())
    }

    fn file_name(&self) -> String {
        let slug = nightshift_domain::naming::slug(self.get("name"));
        if slug.is_empty() {
            format!("schedule-{}.md", self.get("id"))
        } else {
            format!("{slug}-{}.md", self.get("id"))
        }
    }

    /// Write the record in `dir` under its name, and remove `old` when the name moved it.
    fn save(&self, dir: &Path, old: Option<&Path>) -> Out<PathBuf> {
        let file = dir.join(self.file_name());
        write_atomic(&file, &self.render())?;
        if let Some(old) = old.filter(|o| *o != file) {
            fs::remove_file(old).map_err(|e| format!("cannot remove {}: {e}", old.display()))?;
        }
        Ok(file)
    }
}

/// A schedule's runs, oldest first: `id`, outcome, started and ended, tab-separated.
fn run_lines(dir: &Path, sid: &str) -> String {
    let runs = dir.join("runs").join(sid);
    if !plain_dir(&runs) {
        return String::new();
    }
    let mut lines: Vec<(String, String, String, String)> = entries(&runs)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|x| x == "md") && is_plain_file(f))
        .filter_map(|f| {
            let id = header(&f, "id");
            (!id.is_empty()).then(|| {
                (
                    header(&f, "started"),
                    id,
                    header(&f, "outcome"),
                    header(&f, "ended"),
                )
            })
        })
        .collect();
    lines.sort_by(|a, b| {
        format!("{}\t{}\t{}\t{}", a.0, a.1, a.2, a.3)
            .cmp(&format!("{}\t{}\t{}\t{}", b.0, b.1, b.2, b.3))
    });
    lines
        .iter()
        .map(|(started, id, outcome, ended)| format!("{id}\t{outcome}\t{started}\t{ended}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One run record's fields.
#[derive(Default)]
struct Run {
    f: BTreeMap<&'static str, String>,
    note: String,
}

const RUN_KEYS: [&str; 9] = [
    "id", "schedule", "started", "ended", "outcome", "minutes", "tokens", "session", "shift",
];

impl Run {
    fn get(&self, k: &str) -> &str {
        self.f.get(k).map_or("", String::as_str)
    }

    fn set(&mut self, k: &'static str, v: impl Into<String>) {
        self.f.insert(k, v.into());
    }

    fn load(file: &Path) -> Self {
        let mut r = Self::default();
        for k in RUN_KEYS {
            r.set(k, header(file, k));
        }
        r.note = body(file);
        r
    }

    fn validate(&self) -> Out<()> {
        if !id_ok(self.get("schedule")) {
            return Err("a run needs the schedule it belongs to".into());
        }
        if !utc_ok(self.get("started")) {
            return Err("--started needs UTC, YYYY-MM-DDTHH:MM:SSZ".into());
        }
        if !self.get("ended").is_empty() && !utc_ok(self.get("ended")) {
            return Err("--ended needs UTC, YYYY-MM-DDTHH:MM:SSZ".into());
        }
        if !self.get("outcome").is_empty()
            && !matches!(
                self.get("outcome"),
                "done" | "stopped" | "skipped" | "missed" | "failed"
            )
        {
            return Err("--outcome must be done, stopped, skipped, missed or failed".into());
        }
        for k in ["session", "shift"] {
            if !self.get(k).is_empty() && !plain(self.get(k), 500) {
                return Err(format!("--{k} needs one line, at most 500 characters"));
            }
        }
        if self.note.chars().count() > 16000 {
            return Err("note stays within 16000 characters".into());
        }
        if self.note.ends_with("\n## Prompt") || self.note.ends_with("\n## Context") {
            return Err("note cannot contain a record heading".into());
        }
        Ok(())
    }

    fn render(&self) -> String {
        let mut out = format!(
            "---\nid: {}\nschedule: {}\nstarted: {}\n",
            self.get("id"),
            self.get("schedule"),
            self.get("started")
        );
        for k in &RUN_KEYS[3..] {
            out.push_str(&opt_line(k, self.get(k)));
        }
        out.push_str("---\n");
        if !self.note.is_empty() {
            writeln!(out, "{}", self.note).expect("a String takes any text");
        }
        out
    }

    fn print(&self, file: &Path) -> String {
        let mut out = format!(
            "run {}\nfile: {}\nschedule: {}\nstarted: {}\n",
            self.get("id"),
            file.display(),
            self.get("schedule"),
            self.get("started")
        );
        for k in &RUN_KEYS[3..] {
            out.push_str(&print_line(k, self.get(k)));
        }
        out.push_str(&print_line("note", &self.note));
        out
    }

    fn apply(&mut self, f: &Flags) -> Out<()> {
        for (k, flag) in [
            ("schedule", "schedule"),
            ("started", "started"),
            ("ended", "ended"),
            ("outcome", "outcome"),
            ("session", "session"),
            ("shift", "shift"),
        ] {
            if f.seen(flag) {
                self.set(k, f.trimmed(flag));
            }
        }
        for (k, max, message) in [
            (
                "minutes",
                10_000_000,
                "--minutes needs a whole number, zero or more",
            ),
            (
                "tokens",
                100_000_000,
                "--tokens needs a whole number, zero or more",
            ),
        ] {
            if f.seen(k) {
                let raw = f.trimmed(k);
                let v = if raw.is_empty() {
                    raw
                } else {
                    whole(&raw, 0, max).ok_or(message)?
                };
                self.set(k, v);
            }
        }
        if f.seen("note") {
            self.note = f.raw("note");
        }
        Ok(())
    }

    fn save(&self, dir: &Path) -> Out<PathBuf> {
        let folder = dir.join("runs").join(self.get("schedule"));
        fs::create_dir_all(&folder).map_err(|_| format!("cannot create {}", folder.display()))?;
        if folder.is_symlink() || dir.join("runs").is_symlink() {
            return Err("runs directory is a link".into());
        }
        let file = folder.join(format!("{}.md", self.get("id")));
        write_atomic(&file, &self.render())?;
        Ok(file)
    }
}

/// Where a schedule or run was found.
struct Hit {
    scope: &'static str,
    file: PathBuf,
}

impl Ctx {
    fn workspace(&mut self) -> Out<PathBuf> {
        if let Some(ws) = &self.ws {
            return Ok(ws.clone());
        }
        let given = self
            .flags
            .project
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let host =
            fs::canonicalize(&given).map_err(|_| format!("cannot cd to {}", given.display()))?;
        let link = host.join(nightshift_domain::layout::LINK_FILE);
        let ws = if link.exists() || link.is_symlink() {
            workspace_root(&host).map_err(|_| {
                format!(
                    "invalid .nightshift-link at {} — Nightshift will not guess a workspace",
                    host.display()
                )
            })?
        } else {
            host
        };
        self.ws = Some(ws.clone());
        Ok(ws)
    }

    /// The project's schedules folder; `None` when the workspace has no site.
    fn project_dir(&mut self) -> Out<Option<PathBuf>> {
        if let Some(d) = &self.project_dir {
            return Ok(d.0.clone());
        }
        let ws = self.workspace()?;
        let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
        let dir = if ns.is_dir() {
            let kind = nightshift_infra::state_dir::kind(&ws);
            if matches!(kind, StateKind::Malformed | StateKind::Future) {
                return Err(refuse_message(kind));
            }
            Some(
                Site::open(&ws, super::named_run())
                    .ok()
                    .and_then(|s| s.path("schedules"))
                    .unwrap_or_else(|| ns.join("schedules")),
            )
        } else {
            None
        };
        self.project_dir = Some(ProjectDir(dir.clone()));
        Ok(dir)
    }

    fn dir_for(&mut self, scope: &str) -> Out<PathBuf> {
        match scope {
            "project" => {
                let ws = self.workspace()?;
                self.project_dir()?.ok_or_else(|| {
                    format!("no .nightshift at {} — run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)", ws.display())
                })
            }
            "person" => person_dir(),
            _ => Err("--scope must be project or person".into()),
        }
    }

    fn lock(&mut self, dir: &Path) -> Out<()> {
        fs::create_dir_all(dir).map_err(|_| format!("cannot create {}", dir.display()))?;
        if dir.is_symlink() {
            return Err(format!("schedules directory is a link: {}", dir.display()));
        }
        self.lock = Some(
            PidLock::acquire(&dir.join(".lock.d"), LOCK_TRIES)
                .ok_or("the schedule lock is busy")?,
        );
        Ok(())
    }

    fn find_schedule(&mut self, id: &str, scope: &str) -> Out<Option<Hit>> {
        let mut hit = None;
        if matches!(scope, "" | "project") {
            if let Some(file) = self.project_dir()?.and_then(|d| find_in(&d, id)) {
                hit = Some(Hit {
                    scope: "project",
                    file,
                });
            }
        }
        if matches!(scope, "" | "person") {
            if let Some(file) = find_in(&person_dir()?, id) {
                if hit.is_some() {
                    return Err(format!(
                        "{id} is both a project schedule and a person schedule; pass --scope"
                    ));
                }
                hit = Some(Hit {
                    scope: "person",
                    file,
                });
            }
        }
        Ok(hit)
    }

    fn locate_schedule(&mut self, id: &str, scope: &str) -> Out<Hit> {
        if !id_ok(id) {
            return Err(format!("no schedule {id}"));
        }
        self.find_schedule(id, scope)?
            .ok_or_else(|| format!("no schedule {id}"))
    }

    /// Find the schedule, take its folder's lock, and find it again under the lock.
    fn locked_schedule(&mut self, id: &str, scope: &str) -> Out<Hit> {
        let hit = self.locate_schedule(id, scope)?;
        self.lock(hit.file.parent().unwrap_or(Path::new(".")))?;
        self.locate_schedule(id, hit.scope)
    }

    fn new_id(dir: &Path, taken: impl Fn(&Path, &str) -> bool) -> Option<String> {
        (0..64)
            .map(|_| nightshift_infra::ids::random_id())
            .find(|id| id_ok(id) && !taken(dir, id))
    }

    fn dispatch(&mut self) -> Out<String> {
        let f = &self.flags;
        let run = f.seen("run");
        match f.cmd.as_str() {
            "add" if f.seen("schedule") || f.run_fields() => self.add_run(),
            "add" => self.add_schedule(),
            "list" => self.list(),
            "show" if run => self.show_run(),
            "show" => self.show_schedule(),
            "change" if run => self.change_run(),
            "change" if f.run_fields() => Err("pass --run to change a run record".into()),
            "change" => self.change_schedule(),
            "pause" | "resume" if run => Err(format!("{} does not take --run", f.cmd)),
            "pause" => self.set_status(true),
            "resume" => self.set_status(false),
            "remove" if run => self.remove_run(),
            _ => self.remove_schedule(),
        }
    }

    fn add_schedule(&mut self) -> Out<String> {
        if !self.flags.pos.is_empty() {
            return Err("add takes no positional id; pass --id".into());
        }
        if self.flags.seen("run") {
            return Err("add of a schedule does not take --run".into());
        }
        let mut s = Sched::blank();
        s.apply(&self.flags)?;
        if s.get("cadence").is_empty() {
            return Err("add needs --cadence".into());
        }
        if s.get("name").is_empty() {
            return Err("add needs --name".into());
        }
        s.validate()?;
        let scope = s.get("scope").to_owned();
        let dir = self.dir_for(&scope)?;
        self.lock(&dir)?;
        let id = if self.flags.seen("id") {
            let id = self.flags.trimmed("id");
            if !id_ok(&id) {
                return Err("--id must be a letter and three letters or digits".into());
            }
            if find_in(&dir, &id).is_some() {
                return Err(format!("schedule {id} already exists"));
            }
            id
        } else {
            Self::new_id(&dir, |d, id| find_in(d, id).is_some())
                .ok_or("could not give the schedule an id")?
        };
        s.set("id", id.clone());
        s.set(
            "created",
            nightshift_infra::clock::local_now(nightshift_infra::clock::Precision::Minute),
        );
        let file = s.save(&dir, None)?;
        Ok(format!(
            "added schedule {id}\n{}",
            Sched::load(&file)?.print(&file)
        ))
    }

    fn change_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("change")?;
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        let mut s = Sched::load(&hit.file)?;
        let old_scope = s.get("scope").to_owned();
        s.apply(&self.flags)?;
        if s.get("scope") != old_scope {
            return Err(format!(
                "scope stays {old_scope}; remove the schedule and add it again to move it"
            ));
        }
        s.validate()?;
        let file = s.save(hit.file.parent().unwrap_or(Path::new(".")), Some(&hit.file))?;
        Ok(format!(
            "updated schedule {}\n{}",
            s.get("id"),
            Sched::load(&file)?.print(&file)
        ))
    }

    fn set_status(&mut self, pause: bool) -> Out<String> {
        let id = self.flags.id(if pause { "pause" } else { "resume" })?;
        let until = if pause && self.flags.seen("until") {
            self.flags.trimmed("until")
        } else {
            String::new()
        };
        if !until.is_empty() && !date_ok(&until) {
            return Err("--until needs a real YYYY-MM-DD".into());
        }
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        let mut s = Sched::load(&hit.file)?;
        s.set("status", if pause { "paused" } else { "active" });
        s.set("until", until);
        s.validate()?;
        let file = s.save(hit.file.parent().unwrap_or(Path::new(".")), Some(&hit.file))?;
        Ok(format!(
            "updated schedule {}\n{}",
            s.get("id"),
            Sched::load(&file)?.print(&file)
        ))
    }

    fn remove_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("remove")?;
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        if hit.file.is_symlink() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        let runs = hit
            .file
            .parent()
            .unwrap_or(Path::new("."))
            .join("runs")
            .join(&id);
        if runs.is_symlink() {
            return Err(format!("runs for {id} are a link; not removing"));
        }
        if runs.is_dir() {
            fs::remove_dir_all(&runs).map_err(|_| format!("cannot remove runs for {id}"))?;
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove schedule {id}"))?;
        Ok(format!("removed schedule {id}\n"))
    }

    fn list(&mut self) -> Out<String> {
        if self.flags.seen("run") {
            return Err("list does not take --run; pass --schedule to list runs".into());
        }
        if !self.flags.pos.is_empty() {
            return Err("list takes no positional id; pass --schedule to list runs".into());
        }
        let scope = if self.flags.seen("scope") {
            self.flags.trimmed("scope")
        } else {
            "all".to_owned()
        };
        if self.flags.seen("schedule") {
            return self.list_runs(&scope);
        }
        if !matches!(scope.as_str(), "all" | "project" | "person") {
            return Err("--scope must be project, person or all".into());
        }
        let mut lines: Vec<String> = Vec::new();
        if matches!(scope.as_str(), "all" | "project") {
            if let Some(dir) = self.project_dir()? {
                lines.extend(list_dir("project", &dir));
            }
        }
        if matches!(scope.as_str(), "all" | "person") {
            lines.extend(list_dir("person", &person_dir()?));
        }
        Ok(if lines.is_empty() {
            "none\n".into()
        } else {
            format!("{}\n", lines.join("\n"))
        })
    }

    fn show_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("show")?;
        let hit = self.locate_schedule(&id, &self.flags.scope())?;
        Ok(Sched::load(&hit.file)?.print(&hit.file))
    }

    fn scan_runs(
        scope: &'static str,
        base: &Path,
        id: &str,
        of: &str,
        hit: &mut Option<(Hit, PathBuf)>,
    ) -> Out<()> {
        let runs = base.join("runs");
        if !plain_dir(&runs) {
            return Ok(());
        }
        for d in entries(&runs).into_iter().filter(|d| plain_dir(d)) {
            let sid = d
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            if !id_ok(&sid) || (!of.is_empty() && sid != of) {
                continue;
            }
            let f = d.join(format!("{id}.md"));
            if !is_plain_file(&f) || header(&f, "id") != id {
                continue;
            }
            if hit.is_some() {
                return Err(format!(
                    "run {id} matches more than one schedule; pass --schedule"
                ));
            }
            *hit = Some((Hit { scope, file: f }, base.to_path_buf()));
        }
        Ok(())
    }

    /// The one run `id` (of schedule `of`, when given): where it was found and its schedules folder.
    fn locate_run(&mut self, id: &str, scope: &str, of: &str) -> Out<(Hit, PathBuf)> {
        let mut hit = None;
        if id_ok(id) {
            if matches!(scope, "" | "project") {
                if let Some(dir) = self.project_dir()? {
                    Self::scan_runs("project", &dir, id, of, &mut hit)?;
                }
            }
            if matches!(scope, "" | "person") {
                Self::scan_runs("person", &person_dir()?, id, of, &mut hit)?;
            }
        }
        hit.ok_or_else(|| format!("no run {id}"))
    }

    fn locked_run(&mut self, cmd: &str) -> Out<(String, Hit, PathBuf)> {
        let id = self.flags.id(cmd)?;
        let scope = self.flags.scope();
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, dir) = self.locate_run(&id, &scope, &of)?;
        self.lock(&dir)?;
        let (hit, dir) = self.locate_run(&id, hit.scope, &of)?;
        Ok((id, hit, dir))
    }

    fn parent_schedule(&mut self, of: &str, scope: &str) -> Out<Hit> {
        if !id_ok(of) {
            return Err(format!("no schedule {of}"));
        }
        self.locate_schedule(of, scope)
    }

    fn add_run(&mut self) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("add of a run needs --schedule".into());
        }
        if !self.flags.pos.is_empty() {
            return Err("add takes no positional id; pass --id".into());
        }
        let scope = self.flags.scope();
        if scope == "all" {
            return Err("--scope must be project or person".into());
        }
        let hit = self.parent_schedule(&of, &scope)?;
        self.lock(hit.file.parent().unwrap_or(Path::new(".")))?;
        let hit = self.parent_schedule(&of, hit.scope)?;
        let dir = hit.file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut r = Run::default();
        r.set("schedule", of.clone());
        r.set("started", utc_now());
        r.apply(&self.flags)?;
        r.set("schedule", of);
        if r.get("started").is_empty() {
            r.set("started", utc_now());
        }
        r.validate()?;
        let id = if self.flags.seen("id") {
            let id = self.flags.trimmed("id");
            if !id_ok(&id) {
                return Err("--id must be a letter and three letters or digits".into());
            }
            if run_taken(&dir, &id) {
                return Err(format!("run {id} already exists"));
            }
            id
        } else {
            Self::new_id(&dir, run_taken).ok_or("could not give the run an id")?
        };
        r.set("id", id.clone());
        let file = r.save(&dir)?;
        Ok(format!("added run {id}\n{}", Run::load(&file).print(&file)))
    }

    fn change_run(&mut self) -> Out<String> {
        let (_, hit, dir) = self.locked_run("change")?;
        let mut r = Run::load(&hit.file);
        let old = r.get("schedule").to_owned();
        r.apply(&self.flags)?;
        if r.get("schedule") != old {
            return Err(format!("a run stays on schedule {old}"));
        }
        r.validate()?;
        let file = r.save(&dir)?;
        Ok(format!(
            "updated run {}\n{}",
            r.get("id"),
            Run::load(&file).print(&file)
        ))
    }

    fn list_runs(&mut self, scope: &str) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("list of runs needs --schedule".into());
        }
        let scope = match scope {
            "all" | "" => "",
            "project" | "person" => scope,
            _ => return Err("--scope must be project, person or all".into()),
        };
        let hit = self.parent_schedule(&of, scope)?;
        let lines = run_lines(
            hit.file.parent().unwrap_or(Path::new(".")),
            &header(&hit.file, "id"),
        );
        Ok(if lines.is_empty() {
            "none\n".into()
        } else {
            format!("{lines}\n")
        })
    }

    fn show_run(&mut self) -> Out<String> {
        let id = self.flags.id("show")?;
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, _) = self.locate_run(&id, &self.flags.scope(), &of)?;
        Ok(Run::load(&hit.file).print(&hit.file))
    }

    fn remove_run(&mut self) -> Out<String> {
        let (id, hit, _) = self.locked_run("remove")?;
        if hit.file.is_symlink() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove run {id}"))?;
        Ok(format!("removed run {id}\n"))
    }
}

/// The schedules in `dir`: scope, id, name, status and when, tab-separated, by id.
fn list_dir(scope: &str, dir: &Path) -> Vec<String> {
    if !plain_dir(dir) {
        return Vec::new();
    }
    let mut rows: Vec<(String, String)> = entries(dir)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|x| x == "md") && is_plain_file(f))
        .filter_map(|f| {
            let (id, cadence) = (header(&f, "id"), header(&f, "cadence"));
            if id.is_empty() || cadence.is_empty() {
                return None;
            }
            let status = Some(header(&f, "status"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "active".into());
            let when = rules::when(
                &cadence,
                &header(&f, "every"),
                &header(&f, "time"),
                &header(&f, "weekdays"),
                &header(&f, "monthday"),
                &header(&f, "date"),
            )
            .unwrap_or_else(|| cadence.clone());
            let name = header(&f, "name");
            Some((
                format!("{id}\t{scope}\t{name}\t{status}\t{when}"),
                format!("{scope}\t{id}\t{name}\t{status}\t{when}"),
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, line)| line).collect()
}
