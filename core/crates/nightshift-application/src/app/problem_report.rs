//! A bug report the app can open on the repository's form: the facts the computer already
//! knows, gathered here, and the private names taken out by the domain. Nothing is written
//! and nothing is sent.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_domain::problem_report::{self, Facts, Private};
use nightshift_infra::{git, paths, person, process};

use super::contract::{number, text};
use super::projects::{self, Summary};
use super::{agents, plugin, shifts};
use crate::host_registry;

/// The longest happened, steps or error the request may carry.
fn field_max() -> usize {
    usize::try_from(number("PROBLEM_REPORT_FIELD_MAX")).expect("PROBLEM_REPORT_FIELD_MAX fits")
}

/// Why a problem report was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// No such project.
    NotFound,
    /// The request does not read.
    Invalid(String),
    /// The project list cannot be read.
    Unreadable(String),
}

/// The filled form for `project_id` from the request body.
///
/// # Errors
/// No such project, a body that does not read, or a project list that cannot be read.
pub fn write(project_id: &str, body: &Value) -> Result<Value, ReportError> {
    let project = project(project_id)?;
    let asked = asked(body)?;
    let host = host_of(asked.host.as_deref());
    let facts = Facts {
        harness: problem_report::harness_of(&host).to_owned(),
        version: plugin_version(),
        host_version: host_version(&host),
        environment: environment(),
        happened: asked.happened,
        steps: asked.steps,
        error: asked.error,
    };
    let report = problem_report::write(&facts, &private_of(&project)?, &repository());
    Ok(json!({
        "url": report.url,
        "fields": {
            "harness": report.fields.harness,
            "version": report.fields.version,
            "host-version": report.fields.host_version,
            "environment": report.fields.environment,
            "what-happened": report.fields.what_happened,
            "repro": report.fields.repro,
        },
        "removed": report.removed,
    }))
}

struct Asked {
    host: Option<String>,
    happened: String,
    steps: String,
    error: String,
}

fn asked(body: &Value) -> Result<Asked, ReportError> {
    let fields = body
        .as_object()
        .ok_or_else(|| ReportError::Invalid("the request is an object".into()))?;
    if fields
        .keys()
        .any(|k| !matches!(k.as_str(), "host" | "happened" | "steps" | "error"))
    {
        return Err(ReportError::Invalid(
            "the request names host, happened, steps and error".into(),
        ));
    }
    let host = match fields.get("host") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) if !name.is_empty() => Some(name.clone()),
        Some(_) => {
            return Err(ReportError::Invalid("host is a name".into()));
        }
    };
    Ok(Asked {
        host,
        happened: required(fields.get("happened"), "happened")?,
        steps: required(fields.get("steps"), "steps")?,
        error: required(fields.get("error"), "error")?,
    })
}

fn required(value: Option<&Value>, name: &str) -> Result<String, ReportError> {
    let text = value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| ReportError::Invalid(format!("the request needs a text field {name}")))?;
    let max = field_max();
    if text.chars().count() > max {
        return Err(ReportError::Invalid(format!(
            "{name} is longer than {max} characters"
        )));
    }
    Ok(text.to_owned())
}

fn project(id: &str) -> Result<Summary, ReportError> {
    projects::by_id(id)
        .map_err(ReportError::Unreadable)?
        .filter(|p| p.state != projects::State::Missing)
        .ok_or(ReportError::NotFound)
}

fn host_of(named: Option<&str>) -> String {
    if let Some(host) = named {
        return host.to_owned();
    }
    agents::hosts()
        .into_iter()
        .find(|host| {
            agents::agent(host)
                .ok()
                .and_then(|a| a.get("installed").and_then(Value::as_bool))
                == Some(true)
        })
        .unwrap_or("other")
        .to_owned()
}

fn plugin_version() -> String {
    plugin::locate()
        .and_then(|copy| copy.version)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn host_version(host: &str) -> String {
    let title = host_registry::title(host);
    let version = agents::agent(host)
        .ok()
        .and_then(|a| a.get("version").and_then(Value::as_str).map(str::to_owned))
        .filter(|v| !v.is_empty());
    match version {
        Some(version) => format!("{title} {version}, the app"),
        None => format!("{title}, the app"),
    }
}

fn environment() -> String {
    let system = match process::system_name().as_str() {
        "Darwin" => "macOS".to_owned(),
        "Windows_NT" => "Windows".to_owned(),
        other if !other.is_empty() => other.to_owned(),
        _ => "unknown system".to_owned(),
    };
    let shell = shell_name();
    if shell.is_empty() {
        system
    } else {
        format!("{system} with {shell}")
    }
}

fn shell_name() -> String {
    let raw = std::env::var("SHELL")
        .or_else(|_| std::env::var("ComSpec"))
        .unwrap_or_default();
    Path::new(&raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_owned()
}

fn repository() -> String {
    let install = text("PLUGIN_INSTALL_URL");
    install
        .split_once('#')
        .map_or(install, |(base, _)| base)
        .trim_end_matches('/')
        .to_owned()
}

fn private_of(project: &Summary) -> Result<Private, ReportError> {
    let (_, listed) = projects::list().map_err(ReportError::Unreadable)?;
    let mut private = Private::default();
    for listed_project in &listed {
        private.projects.push(listed_project.name.clone());
        private.folders.push(listed_project.path.clone());
        private.folders.push(listed_project.records.folder.clone());
    }
    let all = shifts::all(Path::new(&project.path))
        .map_err(|why| ReportError::Unreadable(why.to_string()))?;
    for shift in all {
        private.shifts.push(shift.id.clone());
        if !shift.title.is_empty() {
            private.shifts.push(shift.title);
        }
        if !shift.live_name.is_empty() {
            private.shifts.push(shift.live_name);
        }
    }
    if let Some(home) = paths::home() {
        private.home = home.display().to_string();
        private.people.push(git::user_name_in(&home));
        if let Some(email) = git::said(&home, &["config", "user.email"]) {
            private.people.push(email);
        }
        if let Some(folder) = paths::user_folder() {
            let set = person::read(&folder).map_err(ReportError::Unreadable)?;
            private.people.push(set.name);
            private.people.push(set.computer);
        }
    }
    for key in ["USER", "USERNAME", "LOGNAME", "HOSTNAME", "COMPUTERNAME"] {
        if let Ok(value) = std::env::var(key) {
            private.people.push(value);
        }
    }
    private.people.retain(|n| !n.trim().is_empty());
    private.folders.retain(|n| !n.trim().is_empty());
    Ok(private)
}
