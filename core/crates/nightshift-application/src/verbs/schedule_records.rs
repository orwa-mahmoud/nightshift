//! `ns schedule add|list|show|change|pause|resume|remove`: the Markdown records of schedules and
//! of each of their starts. They start nothing and register nothing.
//!
//! A project schedule lives in the project's schedules folder, a person-wide one in the per-user
//! Nightshift folder; each start is its own file under `schedules/starts/<schedule-id>/`, naming the
//! shift a plan's start began or the conversation a prompt's did. Every write
//! holds the schedules folder's lock, which the other runtime takes too.

mod sched;
mod schedule_commands;
mod start;
mod start_commands;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::{titled, SCHEDULE};
use nightshift_domain::schedule::{
    self as rules, date_ok, id_ok, opt_line, plain, print_line, utc_ok, whole,
};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_domain::{record, scheduled};
use nightshift_infra::lock::PidLock;
use nightshift_infra::schedule_starts;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::{records_folder, records_name, workspace_root};
use start_commands::START_FIELDS;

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
const LOCK_TRIES: u32 = 20;
/// Refuses a scope that is not one of the two a schedule can have.
const ONE_SCOPE: &str = "--scope must be project or person";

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

/// The records in `dir`, in name order; none when the folder is absent or a link.
fn records(dir: &Path) -> Vec<PathBuf> {
    if !plain_dir(dir) {
        return Vec::new();
    }
    let mut all = entries(dir);
    all.retain(|f| f.extension().is_some_and(|x| x == "md") && is_plain_file(f));
    all
}

/// The records in `dir` as a list names them: each id, with what its header says under `title`.
fn listed(dir: &Path, title: &str) -> Vec<(String, String)> {
    records(dir)
        .iter()
        .map(|f| (header(f, "id"), header(f, title)))
        .filter(|(id, _)| !id.is_empty())
        .collect()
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
        let ws = workspace_root(&host).map_err(|e| e.to_string())?;
        self.ws = Some(ws.clone());
        Ok(ws)
    }

    /// The project's schedules folder; `None` when the workspace has no site.
    fn project_dir(&mut self) -> Out<Option<PathBuf>> {
        if let Some(d) = &self.project_dir {
            return Ok(d.0.clone());
        }
        let ws = self.workspace()?;
        let ns = records_folder(&ws);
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
                    format!("no {} at {} — run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)", records_name(&ws), ws.display())
                })
            }
            "person" => person_dir(),
            _ => Err(ONE_SCOPE.into()),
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

    /// The schedules folders of `scope`, each with the scope it holds; the project's and the
    /// person's when none is named.
    fn folders(&mut self, scope: &str) -> Out<Vec<(&'static str, PathBuf)>> {
        if !matches!(scope, "" | "project" | "person") {
            return Err(ONE_SCOPE.into());
        }
        let mut out = Vec::new();
        if scope != "person" {
            out.extend(self.project_dir()?.map(|dir| ("project", dir)));
        }
        if scope != "project" {
            out.push(("person", person_dir()?));
        }
        Ok(out)
    }

    fn find_schedule(&mut self, id: &str, scope: &str) -> Out<Option<Hit>> {
        let mut hit = None;
        for (scope, dir) in self.folders(scope)? {
            let Some(file) = find_in(&dir, id) else {
                continue;
            };
            if hit.is_some() {
                return Err(format!(
                    "{id} is both a project schedule and a person schedule; pass --scope"
                ));
            }
            hit = Some(Hit { scope, file });
        }
        Ok(hit)
    }

    fn locate_schedule(&mut self, id: &str, scope: &str) -> Out<Hit> {
        let found = if id_ok(id) {
            self.find_schedule(id, scope)?
        } else {
            None
        };
        match found {
            Some(hit) => Ok(hit),
            None => Err(self.no_schedule(id, scope)?),
        }
    }

    /// Why `id` names no schedule of `scope`, and the ones there are.
    fn no_schedule(&mut self, id: &str, scope: &str) -> Out<String> {
        let there = self
            .folders(scope)?
            .iter()
            .flat_map(|(_, dir)| listed(dir, "name"))
            .map(|(id, name)| titled(&id, &name))
            .collect::<Vec<_>>();
        Ok(SCHEDULE.refusal(id, there))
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
                Err("pass --start to change the record of a run".into())
            }
            "change" => self.change_schedule(),
            "pause" | "resume" if start => Err(format!("{} does not take --start", f.cmd)),
            "pause" => self.set_status(true),
            "resume" => self.set_status(false),
            "remove" if start => self.remove_start(),
            _ => self.remove_schedule(),
        }
    }
}

/// The schedules in `dir`: scope, id, name, status, when, and what each starts, a plan's shift, a
/// prompt's conversation or a cleanup, tab-separated, by id.
fn list_dir(scope: &str, dir: &Path) -> Vec<String> {
    let mut rows: Vec<(String, String)> = records(dir)
        .into_iter()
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
