//! The person's projects: the folders on their project list, each with its state.

use std::path::Path;

use nightshift_domain::state_kind::StateKind;
use nightshift_infra::projects::{self, Change};
use nightshift_infra::workspace::records_name;
use serde_json::Value;

use super::verbs;

/// Whether a listed folder can be worked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The folder holds Nightshift's records.
    Ready,
    /// It holds the records of an earlier version, which have to be migrated first.
    Older,
    /// The folder is gone.
    Missing,
    /// The folder exists but has no records yet.
    NotSetUp,
}

impl State {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Older => "older",
            Self::Missing => "missing",
            Self::NotSetUp => "not-set-up",
        }
    }
}

/// One project as the screens list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub path: String,
    /// Its records folder as a message names it.
    pub records: String,
    pub state: State,
}

fn summary(path: &str) -> Summary {
    let folder = Path::new(path);
    let state = if folder.is_dir() {
        match nightshift_infra::state_dir::kind(folder) {
            StateKind::Absent => State::NotSetUp,
            StateKind::Legacy => State::Older,
            _ => State::Ready,
        }
    } else {
        State::Missing
    };
    Summary {
        id: nightshift_domain::project::id(path),
        name: nightshift_domain::project::name(path),
        path: path.to_owned(),
        records: records_name(folder),
        state,
    }
}

/// The list file's path and every project on it, in its order.
///
/// # Errors
/// The list cannot be read.
pub fn list() -> Result<(String, Vec<Summary>), String> {
    let file = projects::list_file().map_or_default(|f| f.display().to_string());
    let paths = projects::paths()?;
    Ok((file, paths.iter().map(|p| summary(p)).collect()))
}

/// The project whose id is `id`.
///
/// # Errors
/// The list cannot be read.
pub fn by_id(id: &str) -> Result<Option<Summary>, String> {
    Ok(list()?.1.into_iter().find(|p| p.id == id))
}

/// Add the folder at `path` to the list and answer it as a project.
///
/// # Errors
/// The folder cannot be added, in words a person reads.
pub fn add(path: &str) -> Result<Summary, String> {
    let added = projects::change(Change::Add, path)?;
    let stored = added
        .split_once('\t')
        .map_or(path, |(_, p)| p.trim_end())
        .to_owned();
    Ok(summary(&stored))
}

/// Take the project `id` off the list.
///
/// # Errors
/// No project has that id, or the list cannot be written.
pub fn remove(id: &str) -> Result<(), String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    projects::change(Change::Remove, &project.path).map(|_| ())
}

/// The folders the person's agents worked in that hold Nightshift's records and are not listed.
///
/// # Errors
/// The agents' records cannot be read.
pub fn found() -> Result<Vec<(String, String)>, String> {
    Ok(projects::found()?
        .into_iter()
        .map(|p| (nightshift_domain::project::name(&p), p))
        .collect())
}

/// The choices of the setup screen and the option of `ns setup-project` each one is.
const SETUP_WORDS: [(&str, &str); 4] = [
    ("mode", "--mode"),
    ("verificationProfile", "--verificationProfile"),
    ("execution", "--execution"),
    ("toolingPolicy", "--toolingPolicy"),
];

fn setup_args(path: &str, body: &Value) -> Result<Vec<String>, String> {
    let mut args = vec![
        "setup-project".to_owned(),
        "--project".to_owned(),
        path.to_owned(),
    ];
    for (field, option) in SETUP_WORDS {
        match body.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::String(word))
                if word.starts_with(|c: char| c.is_ascii_lowercase())
                    && word.chars().all(|c| c.is_ascii_lowercase() || c == '-') =>
            {
                args.extend([option.to_owned(), word.clone()]);
            }
            Some(other) => return Err(format!("{field} is not a choice: {other}")),
        }
    }
    match body.get("hours") {
        None => {}
        Some(Value::Null) => args.extend(["--hours".to_owned(), "null".to_owned()]),
        Some(Value::Number(n)) if n.as_u64().is_some_and(|h| h > 0) => {
            args.extend(["--hours".to_owned(), n.to_string()]);
        }
        Some(other) => return Err(format!("hours is a whole number above zero, not {other}")),
    }
    for field in ["worktree", "autoRemoveMergedWorktrees"] {
        match body.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(on)) => args.extend([
                format!("--{field}"),
                if *on { "yes" } else { "no" }.to_owned(),
            ]),
            Some(other) => return Err(format!("{field} is true or false, not {other}")),
        }
    }
    Ok(args)
}

/// What migrating a project's records came to, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    /// The project's records are at their current places.
    pub done: bool,
    /// Nothing stands in the way of migrating.
    pub able: bool,
    /// The shifts at work, by name; one an early version kept has none.
    pub at_work: Vec<String>,
    /// How many records move, settings change, links are written again and decisions of filed
    /// shifts get files of their own.
    pub moves: usize,
    pub settings: usize,
    pub links: usize,
    pub decisions: usize,
    /// The command's own lines.
    pub said: String,
    pub project: Summary,
}

/// Preview the migration of the records of the listed project `id`, or with `apply` do it, by
/// `ns migrate-state`. A project at the current layout has some left while a filed shift's list
/// still holds decisions.
///
/// # Errors
/// No project has that id, it holds no records, they cannot be read, or no plugin.
pub fn migrate(id: &str, apply: bool) -> Result<Migrated, String> {
    use nightshift_domain::migrate::Record;
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    if !matches!(project.state, State::Older | State::Ready) {
        return Err(format!(
            "{} is {}, so there is nothing to migrate",
            project.name,
            project.state.word()
        ));
    }
    let root = Path::new(&project.path);
    let site = nightshift_infra::site::Site::open(root, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.name))?;
    let at_work = nightshift_infra::migrate::at_work(&site);
    let records = nightshift_infra::migrate::plan(&site)?.records;
    let count = |of: fn(&Record) -> bool| records.iter().filter(|r| of(r)).count();
    let mut args = vec![
        "migrate-state".to_owned(),
        "--project".to_owned(),
        project.path.clone(),
    ];
    if apply {
        args.push("--apply".to_owned());
    }
    let ran = verbs::run(root, &args, &[]).map_err(|e| match e {
        verbs::VerbError::PluginMissing => {
            "no Nightshift runtime is installed for the app".to_owned()
        }
        verbs::VerbError::Refused { stderr, .. } => stderr,
    })?;
    let able = ran.code == Some(0);
    let said = format!("{}{}", ran.stdout, ran.stderr).trim().to_owned();
    if apply && !able {
        eprintln!("ns ui: migrating {} was not done: {said}", project.path);
    }
    Ok(Migrated {
        done: apply && able,
        able,
        at_work,
        moves: count(|r| matches!(r, Record::Move(..) | Record::Sort(..))),
        settings: count(|r| {
            matches!(
                r,
                Record::Rename(..) | Record::Drop(..) | Record::Retire(..)
            )
        }),
        links: count(|r| matches!(r, Record::Link(..) | Record::Point(..) | Record::Path(..))),
        decisions: count(|r| matches!(r, Record::Decision(..))),
        said,
        project: summary(&project.path),
    })
}

/// Set the listed project `id` up with the choices `body` names, by `ns setup-project`, and
/// answer whether it finished, the command's own lines, and the project as it stands after.
///
/// # Errors
/// No project has that id, it is already set up or its folder is gone, or a choice is not one.
pub fn setup(id: &str, body: &Value) -> Result<(bool, String, Summary), String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    if project.state != State::NotSetUp {
        return Err(format!(
            "{} is {}, so there is nothing to set up",
            project.name,
            project.state.word()
        ));
    }
    let args = setup_args(&project.path, body)?;
    let (done, said) = match verbs::run(Path::new(&project.path), &args, &[]) {
        Ok(ran) => (
            ran.code == Some(0),
            format!("{}{}", ran.stdout, ran.stderr).trim().to_owned(),
        ),
        Err(verbs::VerbError::PluginMissing) => (
            false,
            "no Nightshift runtime is installed for the app".to_owned(),
        ),
        Err(verbs::VerbError::Refused { stderr, .. }) => (false, stderr),
    };
    Ok((done, said, summary(&project.path)))
}
