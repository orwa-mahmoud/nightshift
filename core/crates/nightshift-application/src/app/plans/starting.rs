//! What a person chooses when a plan starts: its repositories, its branch and its seats.

use std::path::Path;

use crate::checkout::work_target;
use crate::project::work_mode::WorkMode;
use nightshift_domain::agent_identity::Seat;

use super::defaults::agent_defaults;
use super::{folder, list_file, site, PlansError};
use crate::app::records::{has_extension, list_text};

/// The repositories a person chose for a project that holds several, by name; none for any other.
#[must_use]
pub fn repositories(project: &Path) -> Vec<String> {
    let Ok(site) = site(project) else {
        return Vec::new();
    };
    if work_target::work_mode(&site) != Some(WorkMode::Workspace) {
        return Vec::new();
    }
    match crate::checkout::repositories::selected(&site) {
        Ok(all) => all.into_iter().map(|r| r.name).collect(),
        Err(why) => {
            eprintln!(
                "ns ui: the repositories of {} could not be read: {}",
                project.display(),
                why.join("; ")
            );
            Vec::new()
        }
    }
}

/// A profile by the key the catalog holds and the title a person reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedProfile {
    pub key: String,
    pub title: String,
}

/// What Start offers before it runs: the checkout's branch and the others it could work on, the
/// member settings the project keeps, the coordinator default that names the host, and the
/// profile the plan holds, when it holds one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOptions {
    /// The branch the project's checkout is on; none outside a Git repository, on no branch, or in
    /// a project of several repositories.
    pub branch: Option<String>,
    /// The branches a start of the plan can work on.
    pub branches: Vec<String>,
    /// The names `ns start-shift --settings` takes.
    pub settings: Vec<String>,
    pub coordinator: Seat,
    /// The shared rules, and the files of the plan, that others changed since the person's last
    /// start here.
    pub changed: Vec<String>,
    /// True when the waiting plan has no profile of its own, so Start asks whether to choose one.
    pub asks_profile: bool,
    /// The profile the plan holds for itself; none when it has none.
    pub profile: Option<NamedProfile>,
    /// The profiles the catalog holds.
    pub profiles: Vec<NamedProfile>,
}

/// The profile the waiting plan `key` holds for itself: the name in its rules, or the copy beside
/// them. `None` when it has neither.
fn own_profile(
    site: &crate::project::site::Site,
    key: &str,
) -> Result<Option<NamedProfile>, PlansError> {
    let plan = crate::planning::plans::find(site, key).ok_or(PlansError::NotFound)?;
    let named = crate::planning::plan_choice::profile(site, &plan.key);
    let copy = crate::rules::profile::read_copy(&plan.dir).map_err(PlansError::Unreadable)?;
    match (named, copy) {
        (None, None) => Ok(None),
        (Some(key), copy) => {
            let text = copy.as_ref().map(|(text, _)| text.as_str());
            Ok(Some(NamedProfile {
                title: crate::rules::profile::title_of(site, &key, text),
                key,
            }))
        }
        (None, Some((text, _))) => {
            let title = nightshift_domain::catalog::heading(&text)
                .map(|(title, _)| title)
                .filter(|title| !title.is_empty())
                .unwrap_or_default();
            Ok(Some(NamedProfile {
                key: String::new(),
                title,
            }))
        }
    }
}

/// Every profile the catalog holds, by key and title.
fn catalog_profiles(site: &crate::project::site::Site) -> Vec<NamedProfile> {
    crate::installed::plugin::root().map_or_else(Vec::new, |root| {
        crate::rules::catalog::index("ns ui", &root, Some(site), crate::rules::profile::PROFILES)
            .into_iter()
            .map(|entry| NamedProfile {
                key: entry.key,
                title: entry.title,
            })
            .collect()
    })
}

/// The choices Start shows for the plan `key` of the project.
///
/// # Errors
/// The settings folder or the rules cannot be read.
pub fn start_options(project: &Path, key: &str) -> Result<StartOptions, PlansError> {
    let site = site(project)?;
    let list = list_text(&list_file(project, key)?)?.unwrap_or_default();
    let mut settings: Vec<String> =
        crate::app::records::file_names(&folder(project, "settings")?, |n| {
            has_extension(n, "json") && !n.starts_with('.')
        })?
        .into_iter()
        .filter_map(|n| {
            Path::new(&n)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    settings.sort();
    let [coordinator, _, _] = agent_defaults(project)?.seats;
    let (branch, branches) = crate::verbs::start_preflight::branches(&site, &list);
    let place = crate::planning::plans::waiting(&site)
        .into_iter()
        .find(|w| w.key == key)
        .map_or_default(|w| w.folder(&site));
    let changed =
        crate::verbs::share::followed_changes(&site, &place).map_err(PlansError::Unreadable)?;
    let profile = own_profile(&site, key)?;
    Ok(StartOptions {
        branch,
        branches,
        settings,
        coordinator,
        changed,
        asks_profile: profile.is_none(),
        profile,
        profiles: catalog_profiles(&site),
    })
}
