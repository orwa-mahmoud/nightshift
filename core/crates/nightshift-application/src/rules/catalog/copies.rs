//! What the listed projects keep of the catalogs for themselves that one set for every project makes
//! unneeded: copies of an entry every project reads, copies several projects share, and the folders
//! and templates their rules name. [`leftovers`] only reads; [`settle`] writes what is still missing
//! for every project first, and then takes the chosen ones out of their projects.

use std::path::{Path, PathBuf};

use nightshift_domain::catalog_copies::{of_entries, of_settings, Common, Fate, Held};
use nightshift_domain::migrate::Record;

use super::{for_all, names, resolve, row, scope_dir, setting, strings, survey, Scope};
use crate::checkout::git;
use crate::filing::archive;
use crate::project::projects::Listed;
use crate::project::site::Site;
use crate::rules::catalog_shape as shape;
use crate::rules::rule_change;
use crate::system::fs::{self, OnDisk as _};

/// What a project keeps for itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// An entry, with its title and the file that holds it.
    Entry {
        key: String,
        title: String,
        file: PathBuf,
        text: String,
    },
    /// More folders of entries, as every project would name them, and the rule that names them.
    Folders { rule: String, paths: Vec<String> },
    /// The template a new entry starts from, and the rule that names it.
    Template { rule: String, file: String },
}

/// One thing a project keeps for itself, and what becomes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// The project's folder.
    pub project: PathBuf,
    pub catalog: String,
    pub what: What,
    pub fate: Fate,
    /// Git brings it to the people who work on the project, so it goes only when somebody picks it.
    pub for_team: bool,
}

impl Leftover {
    /// Its name in the project: the catalog with the entry's key, or with the setting.
    #[must_use]
    pub fn id(&self) -> String {
        let at = match &self.what {
            What::Entry { key, .. } => key,
            What::Folders { .. } => "--folders",
            What::Template { .. } => "--template",
        };
        format!("{}/{at}", self.catalog)
    }

    /// Whether it goes without anybody picking it.
    #[must_use]
    pub fn goes(&self) -> bool {
        self.fate != Fate::Own && !self.for_team
    }

    /// What it is, as a line of a report says it.
    #[must_use]
    pub fn said(&self) -> String {
        let catalog = &self.catalog;
        match &self.what {
            What::Entry { key, .. } => format!("the {catalog} entry {key}"),
            What::Folders { paths, .. } => format!("the {catalog} folders {}", paths.join(", ")),
            What::Template { file, .. } => format!("the {catalog} template {file}"),
        }
    }
}

/// What the project of `site` keeps for itself, worked out beside every other listed project.
///
/// # Errors
/// As [`sites`] and [`leftovers`].
pub fn of_project(plugin: &Path, site: &Site) -> Result<Vec<Leftover>, String> {
    let own = fs::resolved_or_same(site.workspace());
    let mut held = leftovers(plugin, &sites(Some(site))?)?;
    held.retain(|l| fs::resolved_or_same(&l.project) == own);
    Ok(held)
}

/// `held` as a migration of its project lists it, with the ones that go; `picked` names, by
/// [`Leftover::id`], what goes although Git brings it to the project's team.
#[must_use]
pub fn listed(held: &[Leftover], picked: &[String]) -> (Vec<Record>, Vec<(PathBuf, String)>) {
    let (mut records, mut going) = (Vec::new(), Vec::new());
    for one in held {
        let why = match one.fate {
            Fate::Own => "it differs from what other projects read, so it stays this project's own"
                .to_owned(),
            _ if one.for_team && !picked.contains(&one.id()) => format!(
                "Git brings it to the project's team, so it stays; --team-copy {} takes it out too",
                one.id()
            ),
            fate => {
                going.push((one.project.clone(), one.id()));
                let why = if fate == Fate::Shared {
                    "every project reads the same already, so it goes from this one"
                } else {
                    "it is written once for every project, then it goes from this one"
                };
                records.push(Record::Copied(one.said(), why.to_owned()));
                continue;
            }
        };
        records.push(Record::Keeps(one.said(), why));
    }
    (records, going)
}

/// The listed projects that have records, and `with` when it is not among them.
///
/// # Errors
/// The person's project list cannot be read.
pub fn sites(with: Option<&Site>) -> Result<Vec<Site>, String> {
    let mut out: Vec<Site> = Listed::read()?
        .projects()
        .filter_map(|project| Site::open(Path::new(&project.path), None).ok())
        .filter(|site| site.state().root().holds_folder())
        .collect();
    if let Some(with) = with {
        let own = fs::resolved_or_same(with.workspace());
        if !out
            .iter()
            .any(|s| fs::resolved_or_same(s.workspace()) == own)
        {
            out.push(with.clone());
        }
    }
    Ok(out)
}

/// A catalog and an entry's key in it, or the name of a setting.
type At = (String, String);

/// Something a project holds, before it is known what becomes of it.
type Holding<'a> = (&'a Site, String, What, Held<At>);

fn says(text: &str) -> String {
    text.trim().to_owned()
}

/// What the projects of `sites` keep for themselves of the catalogs, read by the plugin copy at
/// `plugin`: what is no longer needed, and what stays because it says something else.
///
/// # Errors
/// An entry or the person's own settings of the catalogs cannot be read.
pub fn leftovers(plugin: &Path, sites: &[Site]) -> Result<Vec<Leftover>, String> {
    let mut out = Vec::new();
    for name in names() {
        let entries = entries_of(plugin, sites, &name)?;
        let common = common_entries(plugin, &name, &entries)?;
        let held: Vec<Held<At>> = entries.iter().map(|h| h.3.clone()).collect();
        let fates = of_entries(&held, |(_, key)| {
            common
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, c)| c.clone())
        });
        out.extend(
            entries
                .into_iter()
                .zip(fates)
                .filter_map(|(holding, fate)| Some(leftover(holding, fate?))),
        );
        let shared = for_all::read(&name)?;
        let settings = settings_of(sites, &name);
        let held: Vec<Held<At>> = settings.iter().map(|h| h.3.clone()).collect();
        let fates = of_settings(&held, |(_, field)| {
            let says = if field == for_all::PATHS {
                (!shared.paths.is_empty()).then(|| places(None, &shared.paths))
            } else {
                shared
                    .template
                    .as_ref()
                    .map(|file| places(None, std::slice::from_ref(file)))
            };
            says.map(|says| Common {
                says,
                persons: true,
            })
        });
        out.extend(
            settings
                .into_iter()
                .zip(fates)
                .map(|(holding, fate)| leftover(holding, fate)),
        );
    }
    Ok(out)
}

/// `holding` with what becomes of it.
fn leftover((site, catalog, what, _): Holding, fate: Fate) -> Leftover {
    let kept_in = match &what {
        What::Entry { file, .. } => Some(file.clone()),
        What::Folders { .. } | What::Template { .. } => site.path("rules"),
    };
    Leftover {
        project: site.workspace().to_path_buf(),
        catalog,
        what,
        fate,
        // Asked only of what could go: Git is started for each.
        for_team: fate != Fate::Own
            && kept_in.is_some_and(|file| git::tracks(&file) || archive::shares(site, &file)),
    }
}

/// The entries of the catalog `name` in the projects' own folders.
fn entries_of<'a>(
    plugin: &Path,
    sites: &'a [Site],
    name: &str,
) -> Result<Vec<Holding<'a>>, String> {
    let mut out = Vec::new();
    for site in sites {
        for entry in survey(plugin, Some(site), name).tree.entries {
            if entry.source != Scope::Team.label() {
                continue;
            }
            let text = read(&entry.file)?;
            let held = Held {
                place: (name.to_owned(), entry.key.clone()),
                says: says(&text),
                travels: true,
            };
            let what = What::Entry {
                key: entry.key,
                title: entry.title,
                file: entry.file,
                text,
            };
            out.push((site, name.to_owned(), what, held));
        }
    }
    Ok(out)
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|e| format!("{} cannot be read: {e}", file.display()))
}

/// What every project reads at the keys of `held`.
fn common_entries(
    plugin: &Path,
    name: &str,
    held: &[Holding],
) -> Result<Vec<(String, Common)>, String> {
    if held.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in survey(plugin, None, name).tree.entries {
        if held.iter().any(|(_, _, _, h)| h.place.1 == entry.key) {
            let common = Common {
                says: says(&read(&entry.file)?),
                persons: entry.source != "plugin",
            };
            out.push((entry.key, common));
        }
    }
    Ok(out)
}

/// Where `paths` lead, as two lists of them compare.
fn places(site: Option<&Site>, paths: &[String]) -> String {
    paths
        .iter()
        .map(|path| {
            fs::resolved_or_same(&resolve(site, path))
                .display()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The folders and the template the projects' rules name for the catalog `name`.
fn settings_of<'a>(sites: &'a [Site], name: &str) -> Vec<Holding<'a>> {
    let mut out = Vec::new();
    for site in sites {
        for field in [for_all::PATHS, for_all::TEMPLATE] {
            let Some((rule, raw)) = setting(Some(site), name, field) else {
                continue;
            };
            let paths = if field == for_all::PATHS {
                // A list that cannot be read is reported where the catalog is.
                strings(&raw).unwrap_or_default()
            } else {
                vec![raw]
            };
            if paths.is_empty() {
                continue;
            }
            let own = fs::resolved_or_same(site.workspace());
            let travels = paths.iter().all(|path| {
                let at = fs::resolved_or_same(&resolve(Some(site), path));
                at.is_there() && !at.starts_with(&own)
            });
            let held = Held {
                place: (name.to_owned(), field.to_owned()),
                says: places(Some(site), &paths),
                travels,
            };
            let named: Vec<String> = paths.iter().map(|path| for_any(site, path)).collect();
            let what = if field == for_all::PATHS {
                What::Folders { rule, paths: named }
            } else {
                What::Template {
                    rule,
                    file: named.join(""),
                }
            };
            out.push((site, name.to_owned(), what, held));
        }
    }
    out
}

/// `path` as every project can follow it: as it is written when it does not start from the project.
fn for_any(site: &Site, path: &str) -> String {
    if for_all::unusable(path).is_none() {
        path.to_owned()
    } else {
        fs::resolved_or_same(&resolve(Some(site), path))
            .display()
            .to_string()
    }
}

/// Takes each of `chosen` out of its project, after writing it for every project where that is still
/// to do. Each is a project's folder with the [`Leftover::id`] of something it keeps, looked up again
/// now, so one that says something else by now stays. `said` is how the person asked. Returns what
/// went.
///
/// # Errors
/// Something cannot be read, written or removed. What went before it stays gone, and is there for
/// every project.
pub fn settle(
    plugin: &Path,
    sites: &[Site],
    chosen: &[(PathBuf, String)],
    said: &str,
) -> Result<Vec<Leftover>, String> {
    let going: Vec<Leftover> = leftovers(plugin, sites)?
        .into_iter()
        .filter(|l| l.fate != Fate::Own)
        .filter(|l| {
            chosen
                .iter()
                .any(|(p, id)| *p == l.project && *id == l.id())
        })
        .collect();
    for one in going.iter().filter(|l| l.fate == Fate::Gathered) {
        write_for_all(one)?;
    }
    for one in &going {
        let site = sites
            .iter()
            .find(|s| s.workspace() == one.project)
            .ok_or_else(|| format!("{} is not one of the projects", one.project.display()))?;
        take_out(site, one, said)?;
    }
    Ok(going)
}

fn write_for_all(one: &Leftover) -> Result<(), String> {
    let name = &one.catalog;
    match &one.what {
        What::Entry { key, text, .. } => {
            let dir = scope_dir(None, name, Scope::Person)
                .ok_or("no per-user folder for the catalogs: set HOME")?;
            let rule = row(name).map_or_else(Default::default, |c| c.rule);
            shape::save(&dir, key, text, &rule)
                .map(drop)
                .map_err(|stop| stop.said())
        }
        What::Folders { paths, .. } => {
            for_all::change(name, |set| set.paths.clone_from(paths)).map(drop)
        }
        What::Template { file, .. } => {
            for_all::change(name, |set| set.template = Some(file.clone())).map(drop)
        }
    }
}

fn take_out(site: &Site, one: &Leftover, said: &str) -> Result<(), String> {
    match &one.what {
        What::Entry { file, text, .. } => {
            if read(file)? != *text {
                return Err(format!(
                    "{} changed while it was looked at, so it stays",
                    file.display()
                ));
            }
            fs::remove_file(file)
                .map_err(|e| format!("{} was not removed: {e}", file.display()))?;
            drop_empty_folders(site, &one.catalog, file)
        }
        What::Folders { rule, .. } | What::Template { rule, .. } => {
            rule_change::change(site, rule, None, rule_change::Scope::Project, said).map(drop)
        }
    }
}

/// Removes the folders that held `file` and nothing else, up to the catalog's own.
fn drop_empty_folders(site: &Site, name: &str, file: &Path) -> Result<(), String> {
    let Some(top) = scope_dir(Some(site), name, Scope::Team) else {
        return Ok(());
    };
    let folders = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&top));
    for dir in folders {
        if fs::paths_in(dir).map_or(true, |held| !held.is_empty()) {
            break;
        }
        fs::remove_dir(dir).map_err(|e| format!("{} was not removed: {e}", dir.display()))?;
    }
    Ok(())
}
