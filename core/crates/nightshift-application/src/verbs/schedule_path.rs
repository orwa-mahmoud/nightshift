//! The `PATH` a printed entry gives its agent. launchd, cron and systemd start with the system's
//! folders alone, where neither the agent's CLI nor what it calls is found.
//!
//! An entry runs for months, and cron keeps only so much of it, so it carries the folders the start
//! needs and no more: where the agent, what runs it, the other hosts a shift may start, Git and Node
//! are found. None belongs to one session. Beside a folder named for a version stands the link its
//! manager moves with the updates, where there is one, and any other folder that holds the same
//! program whatever its version. A shift's own commands run in the agent's shell, which reads the
//! person's profile.

use crate::system::fs::OnDisk as _;
use crate::system::fs::{self, File};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use crate::host::hosts;
use crate::system::fs::resolved;

/// The folders that are emptied while the computer runs or when it starts.
const EMPTIED: [&str; 4] = ["/tmp", "/private/tmp", "/run", "/var/run"];
/// The folder names under which programs make a folder for each session.
const SESSION_FOLDERS: [&str; 3] = ["tmp", ".tmp", "fnm_multishells"];
/// How long a folder name of hexadecimal digits alone is when a program made it up.
const MADE_UP: usize = 16;
/// How many folders above a version's own its manager may keep the link to the current one in.
const LINK_LEVELS: usize = 3;
/// The folder inside such a folder that some managers keep their links in.
const LINKS: &str = "aliases";
/// The system's folders, where the programs every script calls are.
const SYSTEM: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
/// What an agent's hooks and connectors call.
const CALLED: [&str; 2] = ["git", "node"];

/// The `PATH` of an entry.
pub struct EntryPath {
    /// The folders, in the order they are searched, joined as `PATH` joins them.
    pub text: String,
    /// What to say of a program the start needs that goes with the version it is installed for;
    /// empty for none.
    pub note: String,
}

/// The `PATH` for an entry that runs `agent`, from the `path` it is printed with.
#[must_use]
pub fn entry_path(path: &OsStr, agent: &str) -> EntryPath {
    let listed: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|f| f.is_absolute() && f.holds_folder() && f.to_str().is_some())
        .collect();
    let lasting: Vec<Option<PathBuf>> = listed.iter().map(|f| lasting(f)).collect();
    let others = hosts::names()
        .into_iter()
        .filter_map(|host| hosts::field(host, "BIN"))
        .chain(CALLED.map(str::to_owned));
    let needed = started_by(&listed, agent);
    let programs = needed.iter().cloned().chain(others);
    let (mut kept, mut note) = (BTreeMap::new(), Vec::new());
    for (n, program) in programs.enumerate() {
        let holding = |fits: &dyn Fn(&Path) -> bool| {
            lasting.iter().enumerate().find_map(|(at, folder)| {
                let folder = folder.as_deref()?;
                (folder.join(&program).holds_file() && fits(folder))
                    .then(|| (at, folder.to_owned()))
            })
        };
        let first = holding(&|_| true);
        let whatever_version = holding(&|f| version_at(f).is_none());
        let goes = if let Some((_, folder)) = &first {
            let stays = whatever_version.is_some() || current_link(folder).is_some();
            (!stays).then(|| (folder.clone(), "a folder of one version"))
        } else {
            listed
                .iter()
                .find(|f| f.join(&program).holds_file())
                .map(|f| (f.clone(), "a folder that does not last"))
        };
        if let Some((folder, what)) = goes.filter(|_| n < needed.len()) {
            note.push(format!(
                "{program} is only in {}, {what}: when it is gone, replace this entry.",
                folder.display()
            ));
            if first.is_none() {
                kept.extend(
                    listed
                        .iter()
                        .position(|f| *f == folder)
                        .map(|at| (at, folder)),
                );
            }
        }
        kept.extend(first.into_iter().chain(whatever_version));
    }
    let mut folders: Vec<PathBuf> = Vec::new();
    let found = kept
        .into_values()
        .flat_map(|f| current_link(&f).into_iter().chain([f]));
    for folder in found.chain(SYSTEM.map(PathBuf::from)) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let text = folders.iter().filter_map(|f| f.to_str());
    EntryPath {
        text: text.collect::<Vec<_>>().join(":"),
        note: note.join(" "),
    }
}

/// The program an agent's command starts, and whether a start would find it on `path`.
#[must_use]
pub fn agent_program(agent: &str, path: &OsStr) -> (String, bool) {
    let command = nightshift_domain::replaced::commands(agent)
        .into_iter()
        .next()
        .unwrap_or_default();
    let Some(program) =
        nightshift_domain::replaced::started(&command.words).map(|at| command.words[at].clone())
    else {
        return (agent.to_owned(), false);
    };
    let found = if program.contains('/') {
        crate::host::registrations::from_home(&program).holds_file()
    } else {
        std::env::split_paths(path).any(|f| f.join(&program).holds_file())
    };
    (program, found)
}

/// Each program on `PATH` the agent's command names, and what runs the scripts among them.
fn started_by(listed: &[PathBuf], agent: &str) -> Vec<String> {
    let mut programs = Vec::new();
    for word in nightshift_domain::replaced::commands(agent)
        .into_iter()
        .flat_map(|c| c.words)
        .filter(|w| !w.starts_with('-') && !w.contains('='))
    {
        let file = if word.contains('/') {
            Some(crate::host::registrations::from_home(&word)).filter(|f| f.holds_file())
        } else {
            let found = listed
                .iter()
                .map(|f| f.join(&word))
                .find(|f| f.holds_file());
            programs.extend(found.is_some().then_some(word));
            found
        };
        programs.extend(file.and_then(|f| interpreter(&f)));
    }
    programs
}

/// The folder an entry carries for one of `PATH`'s: none for a session's own, unless that is a link
/// to a folder that lasts.
fn lasting(folder: &Path) -> Option<PathBuf> {
    if of_a_session(folder) {
        resolved(folder).ok().filter(|real| !of_a_session(real))
    } else {
        Some(folder.to_owned())
    }
}

/// The program on `PATH` that a script's first line asks for: the one it names after `env`.
fn interpreter(file: &Path) -> Option<String> {
    let mut start = Vec::new();
    File::open(file)
        .ok()?
        .take(256)
        .read_to_end(&mut start)
        .ok()?;
    let start = String::from_utf8_lossy(&start);
    let mut words = start.strip_prefix("#!")?.lines().next()?.split_whitespace();
    (words.next()?.ends_with("/env"))
        .then(|| words.find(|w| !w.starts_with('-') && !w.contains('=')))
        .flatten()
        .map(str::to_owned)
}

/// Whether a folder goes when the session that made it ends.
fn of_a_session(folder: &Path) -> bool {
    let temporary = crate::system::env::temp_dir();
    EMPTIED
        .iter()
        .map(PathBuf::from)
        .chain(resolved(&temporary).ok())
        .chain([temporary])
        .any(|t| folder.starts_with(t))
        || names(folder).any(|name| {
            SESSION_FOLDERS.contains(&name)
                || (name.len() >= MADE_UP && name.bytes().all(|b| b.is_ascii_hexdigit()))
        })
}

fn names(folder: &Path) -> impl Iterator<Item = &str> {
    folder.components().filter_map(|c| match c {
        Component::Normal(name) => name.to_str(),
        _ => None,
    })
}

/// Whether a folder's name is a version's: `v22.23.2`, `3.12`.
fn is_version(name: &str) -> bool {
    let numbers = name.strip_prefix('v').unwrap_or(name);
    numbers.contains('.') && numbers.split('.').all(nightshift_domain::words::is_digits)
}

/// The folder on the way to `folder` that is named for a version.
fn version_at(folder: &Path) -> Option<&Path> {
    folder.ancestors().find(|f| {
        f.file_name()
            .and_then(OsStr::to_str)
            .is_some_and(is_version)
    })
}

/// The same folder as `folder` through the link its manager moves to the version in use; `None` for
/// a folder of no version, or with no such link.
fn current_link(folder: &Path) -> Option<PathBuf> {
    let version = version_at(folder)?;
    let real = resolved(folder).ok()?;
    let rest: Vec<&OsStr> = folder.strip_prefix(version).ok()?.iter().collect();
    version
        .ancestors()
        .skip(1)
        .take(LINK_LEVELS)
        .flat_map(|above| [above.to_owned(), above.join(LINKS)])
        .flat_map(|above| links(&above))
        // A link may stand for the version's folder or for one inside it.
        .flat_map(|link| (0..=rest.len()).map(move |skip| (link.clone(), skip)))
        .map(|(link, skip)| link.join(rest[skip..].iter().collect::<PathBuf>()))
        .find(|same| resolved(same).is_ok_and(|r| r == real))
        .map(|same| same.components().collect())
}

/// The links in `dir` that are not themselves named for a version, sorted.
fn links(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|all| {
        all.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_link() && version_at(p).is_none())
            .collect()
    });
    found.sort();
    found
}
