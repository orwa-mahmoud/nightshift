//! The settings of a project a person changes in the app: asking the owner, its worktrees, and its rules.

use std::path::Path;

use crate::checkout::worktree_cleanup;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::owner_request;
use crate::rules::rule_change;
use crate::rules::rule_change::{Scope, StatedBy};
use crate::rules::settings_view;
use serde_json::Value;

use super::{base, line, object, PlansError};
use crate::app::verbs;
use crate::app::verbs::VerbError;

/// One of the three settings that say how the owner is asked, and the file that states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskSetting {
    pub key: String,
    pub value: String,
    /// `shift`, `rules` or `built-in`.
    pub source: String,
}

/// The `ask-owner` flags for the changes `body` asks for: `mode`, `waitMinutes`, `onTimeout`
/// and each key of `unset`.
fn ask_owner_changes(body: &Value) -> Result<Vec<String>, PlansError> {
    let f = object(body, &["mode", "waitMinutes", "onTimeout", "unset"])?;
    let mut flags = Vec::new();
    for (key, flag) in [("mode", "--mode"), ("onTimeout", "--on-timeout")] {
        if let Some(v) = f.get(key) {
            flags.extend([flag.to_owned(), line(v)?]);
        }
    }
    if let Some(v) = f.get("waitMinutes") {
        let minutes = v.as_u64().filter(|m| *m > 0).ok_or(PlansError::Invalid)?;
        flags.extend(["--wait".to_owned(), minutes.to_string()]);
    }
    if let Some(v) = f.get("unset") {
        for key in v.as_array().ok_or(PlansError::Invalid)? {
            flags.extend(["--unset".to_owned(), line(key)?]);
        }
    }
    Ok(flags)
}

/// Record the person's click for each change `args` ask `ns ask-owner` for that reaches an armed
/// shift.
///
/// # Errors
/// They cannot be read, or the click could not be recorded.
pub fn note_clicks(project: &Path, args: &[String]) -> Result<(), PlansError> {
    let calls = crate::verbs::ask_owner_changes(args).map_err(|_| PlansError::Invalid)?;
    for call in calls {
        let asked = crate::verbs::owner_change(&call, project).map_err(|_| PlansError::Invalid)?;
        let Some(asked) = asked.filter(|a| !a.settled) else {
            continue;
        };
        let site = Site::open(project, None).map_err(|e| PlansError::Unreadable(e.to_string()))?;
        owner_request::clicked(&site, &asked.change, IN_THE_APP)
            .map_err(|e| PlansError::Unreadable(e.to_string()))?;
    }
    Ok(())
}

/// How the owner is asked about a parked decision, for the project or for the shift named, after
/// the changes `body` asks for, when it asks for any: `mode`, `waitMinutes`, `onTimeout`, and
/// `unset`, the keys to hand back to the next source.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn ask_owner(
    project: &Path,
    live_name: Option<&str>,
    body: Option<&Value>,
) -> Result<Vec<AskSetting>, PlansError> {
    let mut args = base("ask-owner", project);
    if let Some(shift) = live_name {
        args.extend(["--shift".to_owned(), shift.to_owned()]);
    }
    if let Some(body) = body {
        args.extend(ask_owner_changes(body)?);
        note_clicks(project, &args[1..])?;
    }
    let out = verbs::run_accepted(project, &args, &[], |c| c == 0).map_err(|e| match e {
        // The verb's own usage refusal is the request's fault, not the records'.
        VerbError::Refused { code: Some(1), .. } if body.is_some() => PlansError::Invalid,
        other => other.into(),
    })?;
    let settings: Vec<AskSetting> = out
        .lines()
        .filter_map(|l| {
            // What else it says, such as the folder it wrote to, is no setting.
            let mut parts = l.splitn(3, ' ');
            Some(AskSetting {
                key: parts
                    .next()
                    .filter(|key| crate::verbs::ASK_OWNER_KEYS.contains(key))?
                    .to_owned(),
                value: parts.next()?.to_owned(),
                source: parts.next()?.to_owned(),
            })
        })
        .collect();
    if settings.is_empty() {
        return Err(PlansError::Refused(None));
    }
    Ok(settings)
}

/// What a shift's log says of a setting changed on a screen.
pub(crate) const IN_THE_APP: &str = "changed in the app";

/// Whether merged Builder worktrees are removed by themselves, and who says so, for the project or
/// the run named, after the change `body` asks for, when it asks for one: `autoRemoveMerged`, true
/// or false, or null to hand it back to the next source.
///
/// # Errors
/// The request is not one, or the rules cannot be read or written.
pub fn worktrees(
    project: &Path,
    run_name: Option<&str>,
    body: Option<&Value>,
) -> Result<(bool, StatedBy), PlansError> {
    let refused = |why: String| PlansError::Refused(Some(why));
    let workspace = workspace_root(project).map_err(|_| PlansError::NotFound)?;
    let site = Site::open(&workspace, run_name.map(str::to_owned))
        .map_err(|e| PlansError::Unreadable(e.to_string()))?;
    let rule = worktree_cleanup::rule();
    let scope = if run_name.is_some() {
        Scope::Shift
    } else {
        Scope::Project
    };
    if let Some(body) = body {
        let value = match object(body, &["autoRemoveMerged"])?.get("autoRemoveMerged") {
            Some(Value::Bool(on)) => Some(on.to_string()),
            Some(Value::Null) => None,
            _ => return Err(PlansError::Invalid),
        };
        rule_change::change(&site, &rule, value.as_deref(), scope, IN_THE_APP).map_err(refused)?;
    }
    if scope == Scope::Project {
        // The project's own file answers, whatever run happens to be selected.
        let held = rule_change::preview(&site, &rule, None, scope).map_err(refused)?;
        return Ok(match held.old.as_ref().and_then(Value::as_bool) {
            Some(on) => (on, StatedBy::Project),
            None => (true, StatedBy::Nobody),
        });
    }
    let by = rule_change::stated_by(&site, &rule).map_err(PlansError::Unreadable)?;
    let on = worktree_cleanup::enabled(&site).map_err(PlansError::Unreadable)?;
    Ok((on, by))
}

/// The project's site, when it holds the waiting plan `place` names.
fn placed(project: &Path, place: &settings_view::Place) -> Result<Site, PlansError> {
    let workspace = workspace_root(project).map_err(|_| PlansError::NotFound)?;
    let site = Site::open(&workspace, None).map_err(|e| PlansError::Unreadable(e.to_string()))?;
    if let settings_view::Place::Plan(key) = place {
        if crate::planning::plans::find(&site, key).is_none() {
            return Err(PlansError::NotFound);
        }
    }
    Ok(site)
}

/// The settings of the project, of one waiting plan or of one shift, after the change `body` asks
/// for, when it asks for one: `name`, the setting's full name, and either `value`, its new value,
/// or `reset` true, which takes the place's own value off so the next one answers.
///
/// # Errors
/// The request is not one, the plan is not there, the change was refused, or the rules cannot be
/// read.
pub fn settings(
    project: &Path,
    place: &settings_view::Place,
    body: Option<&Value>,
) -> Result<settings_view::View, PlansError> {
    settings_as(project, place, body, settings_view::Choosing::default())
}

/// The settings at `place`, with the profile `choosing` names about to be chosen. A change in
/// `body` is written first; the preview is read-only and is not kept.
///
/// # Errors
/// As [`settings`], or the profile about to be chosen is not in the catalog.
pub fn settings_as(
    project: &Path,
    place: &settings_view::Place,
    body: Option<&Value>,
    choosing: settings_view::Choosing,
) -> Result<settings_view::View, PlansError> {
    let site = placed(project, place)?;
    if let Some(body) = body {
        let f = object(body, &["name", "value", "reset"])?;
        let name = f
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            .ok_or(PlansError::Invalid)?;
        let value = match (f.get("reset"), f.get("value")) {
            (Some(Value::Bool(true)), None) => None,
            (None | Some(Value::Bool(false)), Some(value)) => Some(value),
            _ => return Err(PlansError::Invalid),
        };
        settings_view::change(&site, place, name.trim(), value, IN_THE_APP)
            .map_err(|why| PlansError::Refused(Some(why)))?;
    }
    settings_view::view(&site, place, choosing).map_err(PlansError::Unreadable)
}

/// What a shift of the project, of the waiting plan or of the shift at `place` may do, with the
/// profile or the member settings about to be chosen for it in force.
///
/// # Errors
/// The plan is not there, or the rules cannot be read.
pub fn permissions(
    project: &Path,
    place: &settings_view::Place,
    choosing: settings_view::Choosing,
) -> Result<settings_view::Permissions, PlansError> {
    let site = placed(project, place)?;
    settings_view::permissions(&site, place, choosing).map_err(PlansError::Unreadable)
}
