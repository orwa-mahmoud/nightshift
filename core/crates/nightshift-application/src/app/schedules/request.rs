//! Reading a schedule request: where the schedule lives, its id and the fields it sets.

use std::path::PathBuf;

use crate::project::workspace::records_folder;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::scheduled::Schedule;
use serde_json::Value;

use super::{ScheduleError, ID_MAX};
use crate::app::contract::{list, value};
use crate::app::find::no_project;
use crate::app::projects;

/// Where a schedule lives: the person's own folder, or a project's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub person: bool,
    pub project: Option<PathBuf>,
}

impl Place {
    pub(super) fn of(s: &Schedule) -> Self {
        Self {
            person: s.scope == value("SCHEDULE_SCOPES", "person"),
            project: s.project_path.as_ref().map(PathBuf::from),
        }
    }

    /// The folder its records are in.
    pub(super) fn folder(&self) -> Result<PathBuf, ScheduleError> {
        let name = schedules_folder()?;
        match (&self.project, self.person) {
            (Some(project), false) => Ok(records_folder(project).join(name)),
            _ => crate::project::paths::user_folder()
                .map(|f| f.join(name))
                .ok_or_else(|| {
                    ScheduleError::Unreadable(
                        "no per-user folder for person schedules: set HOME".into(),
                    )
                }),
        }
    }
}

/// Where the layout keeps a schedules folder; the person's folder keeps the same name.
fn schedules_folder() -> Result<String, ScheduleError> {
    let table = crate::project::tables::layout_table()
        .map_err(|e| ScheduleError::Unreadable(format!("the layout table: {e:?}")))?;
    table
        .path_at(LAYOUT_VERSION, "schedules")
        .map(str::to_owned)
        .ok_or_else(|| ScheduleError::Unreadable("the layout keeps no schedules folder".into()))
}

/// The place a request names: the person, or a listed project by the app's id.
///
/// # Errors
/// The target names neither, or no listed project has that id.
pub fn place_of(target: &Value) -> Result<Place, ScheduleError> {
    let scope = target.get("scope").and_then(Value::as_str);
    if scope == Some(value("SCHEDULE_SCOPES", "person")) {
        return Ok(Place {
            person: true,
            project: None,
        });
    }
    let id = target
        .get("projectId")
        .and_then(Value::as_str)
        .filter(|_| scope == Some(value("SCHEDULE_SCOPES", "project")));
    let Some(id) = id else {
        return Err(ScheduleError::Invalid(
            "target must name the person, or a project by its id".into(),
        ));
    };
    match projects::by_id(id).map_err(ScheduleError::Unreadable)? {
        Some(p) => Ok(Place {
            person: false,
            project: Some(PathBuf::from(p.path)),
        }),
        None => Err(ScheduleError::Invalid(no_project(id))),
    }
}

/// A schedule's id as a request names it.
///
/// # Errors
/// It is not one.
pub fn id_of(v: Option<&Value>) -> Result<String, ScheduleError> {
    match v.and_then(Value::as_str) {
        Some(id)
            if (2..=ID_MAX).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) =>
        {
            Ok(id.to_owned())
        }
        Some(id) => Err(ScheduleError::Invalid(format!("no schedule called {id}"))),
        None => Err(ScheduleError::Invalid("id is required".into())),
    }
}

/// The plugin's flag for each field, so a person and an agent set a schedule with the plugin's
/// own words.
///
/// # Errors
/// A field that is not one, or a line break where one is not taken.
pub fn field_flags(fields: Option<&Value>) -> Result<Vec<String>, ScheduleError> {
    let Some(fields) = fields else {
        return Ok(Vec::new());
    };
    let f = fields
        .as_object()
        .ok_or_else(|| ScheduleError::Invalid("fields must be an object".into()))?;
    if let Some(c) = f.get("cadence") {
        if !c
            .as_str()
            .is_some_and(|c| list("CADENCES").iter().any(|k| k == c))
        {
            return Err(ScheduleError::Invalid(format!(
                "cadence must be one of {}",
                list("CADENCES").join(", ")
            )));
        }
    }
    let mut flags = Vec::new();
    for (key, flag) in [
        ("name", "--name"),
        ("cadence", "--cadence"),
        ("every", "--every"),
        ("time", "--time"),
        ("weekdays", "--weekdays"),
        ("monthday", "--monthday"),
        ("date", "--date"),
        ("timezone", "--timezone"),
        ("prompt", "--prompt"),
        ("plan", "--plan"),
        ("clean", "--clean"),
        ("skill", "--skill"),
        ("context", "--context"),
        ("host", "--host"),
        ("model", "--model"),
        ("effort", "--effort"),
        ("access", "--access"),
        ("overlap", "--overlap"),
        ("missed", "--missed"),
        ("limit", "--limit"),
        ("projects", "--projects"),
    ] {
        let Some(v) = f.get(key) else { continue };
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Array(items) => items
                .iter()
                .map(|i| i.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| ScheduleError::Invalid(format!("{flag} must list text")))?
                .join(","),
            _ => return Err(ScheduleError::Invalid(format!("{flag} cannot be {v}"))),
        };
        if text.contains('\n') && flag != "--prompt" && flag != "--context" {
            return Err(ScheduleError::Invalid(format!("{flag} must be one line")));
        }
        flags.extend([flag.to_owned(), text]);
    }
    Ok(flags)
}
