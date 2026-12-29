//! The files a host gives its agents, worked out from what its descriptor says it reads: the
//! instruction files of a folder, the skills, and the memories its agents saved.

use std::path::{Path, PathBuf};

use nightshift_domain::skill::{header_field, Package, SKILL_FILE};
use nightshift_domain::told::{imports, Lock, Owner};

use crate::host::accounts::Settings;
use crate::host::hosts;
use crate::rules::skills::{self, Found};
use crate::system::fs::{self, OnDisk as _};

/// Files one after another in a descriptor's value.
const EACH: char = '|';
/// Files of which the host reads the first that is there.
const ELSE: &str = " > ";
/// How far a file taken in by another may take in more.
const IMPORT_DEPTH: usize = 4;
/// The header keys that keep a rule for the files it names.
const FOR_FILES: [&str; 2] = ["paths", "globs"];
/// What a rules folder holds.
const RULE_ENDINGS: [&str; 2] = ["md", "mdc"];

/// An instruction file of a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instructions {
    pub path: PathBuf,
    pub owner: Owner,
    pub text: String,
    /// Whether it is given only once the agent works on the files it is for.
    pub is_for_files: bool,
}

/// A folder of memories of a host's agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memories {
    pub folder: PathBuf,
    /// The name the host gives the project they were saved in; `None` when they are for every one.
    pub project: Option<String>,
}

fn says(host: &str, name: &str) -> String {
    hosts::field(host, name).unwrap_or_default()
}

/// Whether it is known which files `host` reads.
#[must_use]
pub fn is_known(host: &str) -> bool {
    !says(host, "TOLD_FOLDER").is_empty()
}

/// About how many tokens `characters` of text take `host`; at least one for any text.
#[must_use]
pub fn tokens(host: &str, characters: usize) -> usize {
    /// What stands for a host whose descriptor gives no figure.
    const CHARACTERS: usize = 4;
    let each = says(host, "TOKEN_CHARACTERS")
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .unwrap_or(CHARACTERS);
    characters.div_ceil(each)
}

/// Why a memory of `host` is not changed by hand; `None` when it may be.
#[must_use]
pub fn memory_lock(host: &str) -> Option<Lock> {
    says(host, "MEMORIES_BY_HAND")
        .is_empty()
        .then_some(Lock::Agent)
}

/// The full path a descriptor's `word` stands for.
fn placed(host: &str, at: &Settings, word: &str) -> PathBuf {
    [
        ("@SETTINGS@/", at.folder(host)),
        ("@HOME@/", at.home.clone()),
    ]
    .into_iter()
    .find_map(|(mark, folder)| Some(folder.join(word.strip_prefix(mark)?)))
    .unwrap_or_else(|| PathBuf::from(word))
}

/// The files being gathered, in the order the host reads them, each once.
struct Gathered {
    files: Vec<Instructions>,
    home: PathBuf,
    takes_imports: bool,
}

impl Gathered {
    /// Adds the rules of the folder at `path` and of the folders in it.
    fn add_folder(&mut self, path: &Path, owner: Owner, depth: usize) {
        let mut below = fs::paths_in(path).unwrap_or_default();
        below.sort();
        for one in below {
            let is_rule = one
                .extension()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|e| RULE_ENDINGS.contains(&e));
            // A linked folder could lead back into this one.
            if is_rule || (one.holds_folder() && !one.is_link()) {
                self.add(&one, owner, depth);
            }
        }
    }

    /// Adds what is at `path`: a file, or the rules of a folder and the folders in it.
    fn add(&mut self, path: &Path, owner: Owner, depth: usize) -> bool {
        if path.holds_folder() {
            self.add_folder(path, owner, depth);
            return true;
        }
        if !path.holds_file() || self.files.iter().any(|f| f.path == path) {
            return path.holds_file();
        }
        let text = match fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => {
                eprintln!("ns: reading {} failed: {e}", path.display());
                return false;
            }
        };
        let is_for_files = FOR_FILES
            .iter()
            .any(|key| header_field(&text, key).is_some_and(|v| !v.is_empty()));
        let taken_in = if self.takes_imports && depth < IMPORT_DEPTH {
            imports(&text)
        } else {
            Vec::new()
        };
        self.files.push(Instructions {
            path: path.to_path_buf(),
            owner,
            text,
            is_for_files,
        });
        let beside = path.parent().unwrap_or(path).to_path_buf();
        for import in taken_in {
            let target = import
                .strip_prefix("~/")
                .map_or_else(|| beside.join(&import), |below| self.home.join(below));
            if target.holds_file() {
                self.add(&target, owner, depth + 1);
            }
        }
        true
    }

    /// Adds each file `named` in a descriptor's value, as `place` finds it.
    fn add_all(&mut self, named: &str, owner: Owner, place: impl Fn(&str) -> PathBuf) -> bool {
        let mut any = false;
        for choice in named.split(EACH).filter(|c| !c.is_empty()) {
            any |= choice
                .split(ELSE)
                .any(|word| self.add(&place(word), owner, 0));
        }
        any
    }
}

/// The folders whose instruction files `host` reads for a conversation in `folder`, the topmost
/// first.
fn folders_read(host: &str, folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = if says(host, "TOLD_ABOVE") == "all" {
        // The root of the disk is passed over.
        folder
            .ancestors()
            .filter(|above| above.parent().is_some())
            .map(Path::to_path_buf)
            .collect()
    } else {
        let top = folder
            .ancestors()
            .find(|above| crate::checkout::git::holds_repository(above))
            .unwrap_or(folder);
        folder
            .ancestors()
            .take_while(|above| above.starts_with(top))
            .map(Path::to_path_buf)
            .collect()
    };
    all.reverse();
    all
}

/// The instruction files `host`, with the settings `at`, reads for a conversation in `folder`, in
/// the order it reads them.
#[must_use]
pub fn instructions(host: &str, at: &Settings, folder: &Path) -> Vec<Instructions> {
    let mut found = Gathered {
        files: Vec::new(),
        home: at.home.clone(),
        takes_imports: !says(host, "TOLD_IMPORTS").is_empty(),
    };
    for (field, owner) in [
        ("TOLD_COMPANY", Owner::Company),
        ("TOLD_PERSON", Owner::Person),
    ] {
        found.add_all(&says(host, field), owner, |word| placed(host, at, word));
    }
    let folders = folders_read(host, folder);
    let mut in_folders = |field: &str| {
        let named = says(host, field);
        let mut any = false;
        for one in &folders {
            any |= found.add_all(&named, Owner::Project, |word| one.join(word));
        }
        any
    };
    if !in_folders("TOLD_FOLDER") {
        in_folders("TOLD_INSTEAD");
    }
    found.files
}

/// The folders under the person's `home` where `host` finds their skills and its plugins'.
#[must_use]
pub fn skill_folders(host: &str, home: &Path) -> Vec<PathBuf> {
    says(host, "SKILL_DIRS")
        .split_whitespace()
        .map(|dir| home.join(dir))
        .collect()
}

/// Whether `path` is in a folder a host keeps its plugins in.
#[must_use]
pub fn is_in_plugins(path: &Path) -> bool {
    path.iter().any(|part| part == "plugins")
}

/// The skill packages `host` can offer in a conversation in `folder`: the project's, then the
/// person's own and those of its plugins, each in its newest version.
#[must_use]
pub fn skill_packages(host: &str, at: &Settings, folder: &Path) -> Vec<(Owner, Found)> {
    let of_person = skill_folders(host, &at.home);
    let mut places: Vec<(Owner, PathBuf)> = Vec::new();
    let of_project = says(host, "TOLD_SKILLS");
    for one in folders_read(host, folder) {
        places.extend(
            of_project
                .split(EACH)
                .filter(|w| !w.is_empty())
                .map(|w| one.join(w))
                // The home folder is above most projects, and its skills are the person's.
                .filter(|dir| !of_person.contains(dir))
                .map(|dir| (Owner::Project, dir)),
        );
    }
    places.extend(of_person.into_iter().map(|dir| {
        let owner = if is_in_plugins(&dir) {
            Owner::Plugin
        } else {
            Owner::Person
        };
        (owner, dir)
    }));
    let synced: Vec<PathBuf> = says(host, "SKILLS_SYNCED")
        .split_whitespace()
        .map(|dir| at.home.join(dir))
        .collect();
    let mut out: Vec<(Owner, Found)> = Vec::new();
    for (owner, place) in places {
        // A folder that is not there holds none.
        for found in skills::newest(skills::scan_deep(&place).unwrap_or_default()) {
            if !out.iter().any(|(_, had)| had.folder == found.folder) {
                let is_synced = synced.iter().any(|dir| found.folder.starts_with(dir));
                out.push((if is_synced { Owner::Synced } else { owner }, found));
            }
        }
    }
    out
}

/// The plugin a host's name for a skill gives, and the skill's own name: `plugin:skill`, or `skill`.
/// `folder/below:skill` names a folder of the project, not a plugin.
#[must_use]
pub fn plugin_and_skill(name: &str) -> (Option<&str>, &str) {
    name.split_once(':').map_or((None, name), |(from, skill)| {
        (Some(from).filter(|from| !from.contains('/')), skill)
    })
}

/// The package among `all` that a host calls `name` and says is for `description`. A host may keep a
/// plugin's skills beside the person's own: such a one is known by its name and description together.
#[must_use]
pub fn package<'f>(
    all: &'f [(Owner, Found)],
    name: &str,
    description: &str,
) -> Option<&'f (Owner, Found)> {
    let (plugin, skill) = plugin_and_skill(name);
    let said = description.trim();
    let by_name = all.iter().find(|(owner, found)| {
        let is_called = found.package.as_ref().is_ok_and(|p| p.key == skill)
            || found.folder.file_name().is_some_and(|n| n == skill);
        let is_from = plugin.map_or(!matches!(owner, Owner::Plugin | Owner::Synced), |plugin| {
            *owner == Owner::Plugin && found.folder.iter().any(|part| part == plugin)
        });
        is_called && is_from
    });
    by_name.or_else(|| {
        all.iter().find(|(_, found)| {
            let same = |p: &Package| p.key == skill && p.description.trim() == said;
            !said.is_empty() && found.package.as_ref().is_ok_and(same)
        })
    })
}

/// The file that holds a package's instructions.
#[must_use]
pub fn skill_file(found: &Found) -> PathBuf {
    found.folder.join(SKILL_FILE)
}

/// The folders under the settings `at` where the agents of `host` keep memories.
#[must_use]
pub fn memories(host: &str, at: &Settings) -> Vec<Memories> {
    let mut out = Vec::new();
    for word in says(host, "MEMORIES").split(EACH).filter(|w| !w.is_empty()) {
        let Some((before, after)) = word.split_once("/*/") else {
            out.push(Memories {
                folder: placed(host, at, word),
                project: None,
            });
            continue;
        };
        let mut projects = fs::paths_in(placed(host, at, before)).unwrap_or_default();
        projects.sort();
        out.extend(projects.into_iter().map(|p| Memories {
            folder: p.join(after),
            project: p.file_name().map(|n| n.to_string_lossy().into_owned()),
        }));
    }
    out.retain(|m| m.folder.holds_folder());
    out
}

/// The memory index of `host` in `folder`; `None` for a host that has none.
#[must_use]
pub fn memory_index(host: &str, folder: &Path) -> Option<PathBuf> {
    Some(says(host, "MEMORY_INDEX"))
        .filter(|name| !name.is_empty())
        .map(|name| folder.join(name))
}
