//! The person's projects: the folders on their project list, each with its state.

use std::path::Path;

use nightshift_infra::projects::{self, Change};

/// Whether a listed folder can be worked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The folder holds Nightshift's records.
    Ready,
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
    pub state: State,
}

fn summary(path: &str) -> Summary {
    let folder = Path::new(path);
    let state = if !folder.is_dir() {
        State::Missing
    } else if folder
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        State::Ready
    } else {
        State::NotSetUp
    };
    Summary {
        id: nightshift_domain::project::id(path),
        name: nightshift_domain::project::name(path),
        path: path.to_owned(),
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
