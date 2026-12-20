//! `ns schedule add|list|show|change|pause|resume|remove`: the Markdown records of schedules and
//! of each of their starts. They start nothing and register nothing.
//!
//! A project schedule lives in the project's schedules folder, a person-wide one in the per-user
//! Nightshift folder; each start is its own file under `schedules/starts/<schedule-id>/`, naming the
//! shift a plan's start began or the conversation a prompt's did. Every write
//! holds the schedules folder's lock, which the other runtime takes too.

mod sched;
mod start;

use sched::Sched;
use start::{start_lines, Start};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::record;
use nightshift_domain::schedule::{
    self as rules, date_ok, id_ok, opt_line, plain, print_line, utc_ok, whole,
};
use nightshift_domain::scheduled;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::lock::PidLock;
use nightshift_infra::schedule_starts;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;

const COMMANDS: [&str; 7] = ["add", "list", "show", "change", "pause", "resume", "remove"];
const VALUED: [&str; 37] = [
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
    "--access",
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
const START_FIELDS: [&str; 8] = [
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

    fn start_fields(&self) -> bool {
        START_FIELDS.iter().any(|k| self.seen(k))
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
            "--start" => {
                f.seen.insert("start".into());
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
    schedule_starts::person_schedules()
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

/// The folder the schedules in `dir` record their starts in.
fn starts_in(dir: &Path) -> Out<PathBuf> {
    schedule_starts::folder(dir)
        .map_err(|e| format!("cannot open the starts kept in {}: {e}", dir.display()))
}

fn start_taken(starts: &Path, id: &str) -> bool {
    plain_dir(starts)
        && entries(starts).iter().filter(|d| plain_dir(d)).any(|d| {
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

/// Where a schedule or a start was found.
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
        let host = nightshift_infra::paths::resolved(&given)
            .map_err(|_| format!("cannot cd to {}", given.display()))?;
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
                Site::open(&ws, super::named_shift())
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
        let start = f.seen("start");
        match f.cmd.as_str() {
            "add" if f.seen("schedule") || f.start_fields() => self.add_start(),
            "add" => self.add_schedule(),
            "list" => self.list(),
            "show" if start => self.show_start(),
            "show" => self.show_schedule(),
            "change" if start => self.change_start(),
            "change" if f.start_fields() => {
                Err("pass --start to change the record of a start".into())
            }
            "change" => self.change_schedule(),
            "pause" | "resume" if start => Err(format!("{} does not take --start", f.cmd)),
            "pause" => self.set_status(true),
            "resume" => self.set_status(false),
            "remove" if start => self.remove_start(),
            _ => self.remove_schedule(),
        }
    }

    fn add_schedule(&mut self) -> Out<String> {
        if !self.flags.pos.is_empty() {
            return Err("add takes no positional id; pass --id".into());
        }
        if self.flags.seen("start") {
            return Err("add of a schedule does not take --start".into());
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
            Sched::load(&file)?.print(&file)?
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
            Sched::load(&file)?.print(&file)?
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
            Sched::load(&file)?.print(&file)?
        ))
    }

    fn remove_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("remove")?;
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        if hit.file.is_symlink() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        let starts = starts_in(hit.file.parent().unwrap_or(Path::new(".")))?.join(&id);
        if starts.is_symlink() {
            return Err(format!("the starts of {id} are a link; not removing"));
        }
        if starts.is_dir() {
            fs::remove_dir_all(&starts)
                .map_err(|e| format!("cannot remove the starts of {id}: {e}"))?;
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove schedule {id}"))?;
        Ok(format!("removed schedule {id}\n"))
    }

    fn list(&mut self) -> Out<String> {
        if self.flags.seen("start") {
            return Err("list does not take --start; pass --schedule to list its starts".into());
        }
        if !self.flags.pos.is_empty() {
            return Err("list takes no positional id; pass --schedule to list its starts".into());
        }
        let scope = if self.flags.seen("scope") {
            self.flags.trimmed("scope")
        } else {
            "all".to_owned()
        };
        if self.flags.seen("schedule") {
            return self.list_starts(&scope);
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
        Sched::load(&hit.file)?.print(&hit.file)
    }

    fn scan_starts(
        scope: &'static str,
        base: &Path,
        id: &str,
        of: &str,
        hit: &mut Option<(Hit, PathBuf)>,
    ) -> Out<()> {
        let starts = starts_in(base)?;
        if !plain_dir(&starts) {
            return Ok(());
        }
        for d in entries(&starts).into_iter().filter(|d| plain_dir(d)) {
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
                    "start {id} matches more than one schedule; pass --schedule"
                ));
            }
            *hit = Some((Hit { scope, file: f }, base.to_path_buf()));
        }
        Ok(())
    }

    /// The one start `id` (of schedule `of`, when given): where it was found and its schedules folder.
    fn locate_start(&mut self, id: &str, scope: &str, of: &str) -> Out<(Hit, PathBuf)> {
        let mut hit = None;
        if id_ok(id) {
            if matches!(scope, "" | "project") {
                if let Some(dir) = self.project_dir()? {
                    Self::scan_starts("project", &dir, id, of, &mut hit)?;
                }
            }
            if matches!(scope, "" | "person") {
                Self::scan_starts("person", &person_dir()?, id, of, &mut hit)?;
            }
        }
        hit.ok_or_else(|| format!("no start {id}"))
    }

    fn locked_start(&mut self, cmd: &str) -> Out<(String, Hit, PathBuf)> {
        let id = self.flags.id(cmd)?;
        let scope = self.flags.scope();
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, dir) = self.locate_start(&id, &scope, &of)?;
        self.lock(&dir)?;
        let (hit, dir) = self.locate_start(&id, hit.scope, &of)?;
        Ok((id, hit, dir))
    }

    fn parent_schedule(&mut self, of: &str, scope: &str) -> Out<Hit> {
        if !id_ok(of) {
            return Err(format!("no schedule {of}"));
        }
        self.locate_schedule(of, scope)
    }

    fn add_start(&mut self) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("add of a start needs --schedule".into());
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
        let mut r = Start::default();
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
            if start_taken(&starts_in(&dir)?, &id) {
                return Err(format!("start {id} already exists"));
            }
            id
        } else {
            Self::new_id(&starts_in(&dir)?, start_taken).ok_or("could not give the start an id")?
        };
        r.set("id", id.clone());
        let file = r.save(&dir)?;
        Ok(format!(
            "added start {id}\n{}",
            Start::load(&file).print(&file)
        ))
    }

    fn change_start(&mut self) -> Out<String> {
        let (_, hit, dir) = self.locked_start("change")?;
        let mut r = Start::load(&hit.file);
        let old = r.get("schedule").to_owned();
        r.apply(&self.flags)?;
        if r.get("schedule") != old {
            return Err(format!("a start stays on schedule {old}"));
        }
        r.validate()?;
        let file = r.save(&dir)?;
        Ok(format!(
            "updated start {}\n{}",
            r.get("id"),
            Start::load(&file).print(&file)
        ))
    }

    fn list_starts(&mut self, scope: &str) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("list of starts needs --schedule".into());
        }
        let scope = match scope {
            "all" | "" => "",
            "project" | "person" => scope,
            _ => return Err("--scope must be project, person or all".into()),
        };
        let hit = self.parent_schedule(&of, scope)?;
        let lines = start_lines(
            hit.file.parent().unwrap_or(Path::new(".")),
            &header(&hit.file, "id"),
        )?;
        Ok(if lines.is_empty() {
            "none\n".into()
        } else {
            format!("{lines}\n")
        })
    }

    fn show_start(&mut self) -> Out<String> {
        let id = self.flags.id("show")?;
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, _) = self.locate_start(&id, &self.flags.scope(), &of)?;
        Ok(Start::load(&hit.file).print(&hit.file))
    }

    fn remove_start(&mut self) -> Out<String> {
        let (id, hit, _) = self.locked_start("remove")?;
        if hit.file.is_symlink() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove start {id}"))?;
        Ok(format!("removed start {id}\n"))
    }
}

/// The schedules in `dir`: scope, id, name, status, when, and what each starts, a plan's shift, a
/// prompt's conversation or a cleanup, tab-separated, by id.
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
            let kind = header(&f, "kind");
            let work = match kind.as_str() {
                scheduled::KIND_PLAN => format!("{kind} {}", header(&f, "plan")),
                scheduled::KIND_CLEAN => format!("{kind} {}", header(&f, "clean")),
                _ => kind,
            };
            Some((
                id.clone(),
                format!("{scope}\t{id}\t{name}\t{status}\t{when}\t{work}"),
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, line)| line).collect()
}
