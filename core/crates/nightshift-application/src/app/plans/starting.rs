//! What a person chooses when a plan starts: its repositories, its branch and its seats.

use std::path::Path;

use nightshift_domain::plan_records as records;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::work_target;

use super::defaults::agent_defaults;
use super::{folder, list_file, site, PlansError};
use crate::app::records::{has_extension, text};

/// The repositories a person chose for a project that holds several, by name; none for any other.
#[must_use]
pub fn repositories(project: &Path) -> Vec<String> {
    let Ok(site) = site(project) else {
        return Vec::new();
    };
    if work_target::work_mode(&site) != Some(WorkMode::Workspace) {
        return Vec::new();
    }
    match nightshift_infra::repositories::selected(&site) {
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

/// What Start offers before it runs: the checkout's branch and the others it could work on, the
/// member settings the project keeps, and the coordinator default that names the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOptions {
    /// The branch the project's checkout is on; none outside a Git repository, on no branch, or in
    /// a project of several repositories.
    pub branch: Option<String>,
    /// The branches a start of the plan can work on.
    pub branches: Vec<String>,
    /// The names `ns start-shift --settings` takes.
    pub settings: Vec<String>,
    pub coordinator: records::RoleSeat,
    /// The project's plan room is open, and a shift never starts while it is.
    pub plan_room_open: bool,
    /// The shared rules, and the files of the plan, that others changed since the person's last
    /// start here.
    pub changed: Vec<String>,
}

/// The choices Start shows for the plan `key` of the project.
///
/// # Errors
/// The settings folder or the rules cannot be read.
pub fn start_options(project: &Path, key: &str) -> Result<StartOptions, PlansError> {
    let site = site(project)?;
    let list = text(&list_file(project, key)?)?.unwrap_or_default();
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
    let place = nightshift_infra::plans::waiting(&site)
        .into_iter()
        .find(|w| w.key == key)
        .map_or_default(|w| w.folder(&site));
    let changed =
        crate::verbs::share::followed_changes(&site, &place).map_err(PlansError::Unreadable)?;
    Ok(StartOptions {
        branch,
        branches,
        settings,
        coordinator,
        plan_room_open: nightshift_infra::plan_room::is_open(&site),
        changed,
    })
}
