//! Which program is a host's CLI. Another tool can take the name a host's CLI goes by, so every caller
//! asks here for the program to run, and none runs a name of its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use super::hosts::{answer, field};
use crate::project::paths;
use crate::system::process;

/// What looking up a host's CLI found: the program to run, and what was passed over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The program to run; `None` when this host's CLI is not on the computer.
    pub path: Option<PathBuf>,
    /// A program of the expected name that is not this host's CLI.
    pub instead: Option<PathBuf>,
    /// Why the program used is not the expected one, or why none is this host's.
    pub warning: Option<String>,
}

fn title(host: &str) -> String {
    field(host, "TITLE")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| host.to_owned())
}

/// The names `host`'s CLI is installed under: the descriptor's, then each alias.
fn names(host: &str) -> Vec<String> {
    let bin = field(host, "BIN").unwrap_or_default();
    let aliases = field(host, "BIN_ALIASES").unwrap_or_default();
    std::iter::once(bin.as_str())
        .chain(aliases.split_whitespace())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What each program said of itself, by where it really is. A program is asked once: some start
/// slowly, and one page asks for its host's CLI several times.
static SAID: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Mutex::default);

/// What `path` prints for `--help`; empty when it did not answer, which is asked again.
fn help_of(path: &Path) -> String {
    let real = crate::system::fs::resolved_or_same(path);
    let known = SAID
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&real)
        .cloned();
    if let Some(said) = known {
        return said;
    }
    let (said, code) = answer(&path.display().to_string(), &["--help"]);
    if code.is_some() {
        SAID.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(real, said.clone());
    }
    said
}

/// Whether `path` is `host`'s own CLI. A host that names no words in `BIN_HELP` takes any program of
/// the expected name. Another is known by an alias in its own path, which no other tool uses, or by
/// those words in its `--help`.
fn is_its(host: &str, path: &Path) -> bool {
    let words = field(host, "BIN_HELP").unwrap_or_default();
    if words.is_empty() {
        return true;
    }
    let real = crate::system::fs::resolved_or_same(path);
    let aliases = field(host, "BIN_ALIASES").unwrap_or_default();
    let is_named = |name: &std::ffi::OsStr| {
        let name = Path::new(name);
        aliases.split_whitespace().any(|alias| {
            name.as_os_str().eq_ignore_ascii_case(alias)
                || name
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case(alias))
        })
    };
    path.file_name().is_some_and(is_named)
        || real.components().any(|part| is_named(part.as_os_str()))
        || help_of(path).contains(&words)
}

/// What to do when no program found is `host`'s CLI, for a person who reads why.
#[must_use]
pub fn what_to_do(host: &str) -> String {
    format!(
        "Install it and put it on PATH, or say where it is: on the app's Agents page, or with `ns hosts {host} --program <full path>`."
    )
}

/// Why the program the person named for `host` cannot be used; `None` when it can.
#[must_use]
pub fn refused(host: &str, path: &Path) -> Option<String> {
    let shown = path.display();
    if !path.is_absolute() {
        return Some(format!("{shown} is not a full path"));
    }
    if process::on_path(&shown.to_string()).is_none() {
        return Some(format!("{shown} is not a program that can be run"));
    }
    (!is_its(host, path)).then(|| format!("{shown} is not {}'s CLI", title(host)))
}

/// Where `host`'s CLI is: the program the person named when they named one, else the first program
/// on `PATH` of the expected name or an alias that is this host's CLI.
#[must_use]
pub fn found(host: &str) -> Found {
    let names = names(host);
    if names.is_empty() {
        return Found::default();
    }
    let config = crate::crew::agents_config::read_or_empty();
    if let Some(named) = config.host(host).and_then(|note| note.program.as_deref()) {
        let path = PathBuf::from(named);
        return match refused(host, &path) {
            None => Found {
                path: Some(path),
                ..Found::default()
            },
            Some(why) => Found {
                warning: Some(why),
                ..Found::default()
            },
        };
    }
    let mut instead = None;
    for path in names.iter().flat_map(|name| process::all_on_path(name)) {
        if is_its(host, &path) {
            let warning = instead.as_ref().map(|other: &PathBuf| {
                format!(
                    "{} is not {}'s CLI, so {} is used",
                    other.display(),
                    title(host),
                    path.display()
                )
            });
            return Found {
                path: Some(path),
                instead,
                warning,
            };
        }
        instead.get_or_insert(path);
    }
    let why = match &instead {
        Some(other) => format!("{} is not {}'s CLI", other.display(), title(host)),
        None => format!("{} is not installed or not on PATH", names.join(" or ")),
    };
    Found {
        path: None,
        warning: Some(why),
        instead,
    }
}

/// The program to start for `host`: its full path when it was found, else empty.
#[must_use]
pub fn of(host: &str) -> String {
    found(host)
        .path
        .map_or_default(|path| path.display().to_string())
}

/// The program of `host` as a person types it in a terminal: its usual name where a terminal starts
/// the right one by it, else its full path.
#[must_use]
pub fn typed(host: &str) -> String {
    let usual = field(host, "BIN").unwrap_or_default();
    match found(host).path {
        Some(path) if process::on_path(&usual).as_ref() != Some(&path) => {
            if cfg!(windows) {
                format!("& {}", process::powershell_literal(&path.to_string_lossy()))
            } else {
                paths::as_argument(&path)
            }
        }
        _ => usual,
    }
}

/// Why `host`'s CLI cannot be run; `None` when it can.
#[must_use]
pub fn missing(host: &str) -> Option<String> {
    let found = found(host);
    found.path.is_none().then_some(found.warning).flatten()
}
