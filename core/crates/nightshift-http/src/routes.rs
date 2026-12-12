//! Each request to an operation: the method and path pick the operation, the body and query give
//! its input, and its result becomes the answer.

use serde_json::{json, Value};

use crate::contract::{error, status, value};
use crate::{Answer, Shared};
use nightshift_application::app::{folders, plugin, projects};

/// A field of a JSON body as text, or the contract's refusal naming what was missing.
fn text_field(body: &[u8], name: &str) -> Result<String, Answer> {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get(name).and_then(Value::as_str).map(str::to_owned))
        .ok_or_else(|| {
            Answer::error(
                status("badRequest"),
                error("invalidRequest"),
                Some(&format!("the request needs a text field {name}")),
            )
        })
}

/// A query parameter, percent-decoded.
fn query_param(url: &str, name: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (k == name).then(|| decode(v))
    })
}

fn decode(text: &str) -> String {
    let spaced = text.replace('+', " ");
    crate::guard::cookie_value(Some(&format!("v={spaced}")), "v").unwrap_or(spaced)
}

fn refused(detail: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(detail))
}

fn internal(what: &str, e: &str) -> Answer {
    eprintln!("ns ui: {what} failed: {e}");
    Answer::error(status("internalError"), error("internal"), None)
}

fn summary_json(p: &projects::Summary) -> Value {
    json!({ "id": p.id, "name": p.name, "path": p.path, "state": p.state.word() })
}

fn plugin_status() -> Value {
    match plugin::locate() {
        Some(p) => json!({
            "installed": true,
            "source": p.source.word(),
            "root": p.root.display().to_string(),
            "version": p.version,
        }),
        None => json!({ "installed": false }),
    }
}

fn projects_list() -> Answer {
    match projects::list() {
        Ok((list_path, all)) => Answer::json(
            200,
            &json!({ "listPath": list_path, "projects": all.iter().map(summary_json).collect::<Vec<_>>() }),
        ),
        Err(e) => internal("reading the project list", &e),
    }
}

fn needs_plugin() -> Option<Answer> {
    plugin::locate()
        .is_none()
        .then(|| Answer::error(status("conflict"), error("pluginMissing"), None))
}

fn add_project(body: &[u8]) -> Answer {
    let path = match text_field(body, "path") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    let home = nightshift_infra::paths::home().unwrap_or_default();
    let folder = match folders::resolve(&path, &home) {
        Ok(f) => f,
        Err(e) => return refused(&e),
    };
    if !folder.is_dir() {
        return refused(&format!("there is no folder at {}", folder.display()));
    }
    match projects::add(&folder.display().to_string()) {
        Ok(p) => Answer::json(200, &json!({ "project": summary_json(&p) })),
        Err(e) => refused(&e),
    }
}

fn remove_project(body: &[u8]) -> Answer {
    let id = match text_field(body, "projectId") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    match projects::remove(&id) {
        Ok(()) => Answer::no_content(),
        Err(e) => refused(&e),
    }
}

fn found_projects() -> Answer {
    match projects::found() {
        Ok(all) => Answer::json(
            200,
            &json!({ "projects": all.iter().map(|(name, path)| json!({ "name": name, "path": path })).collect::<Vec<_>>() }),
        ),
        Err(e) => refused(&e),
    }
}

fn folder_listing(url: &str) -> Answer {
    let home = nightshift_infra::paths::home().unwrap_or_default();
    match folders::list(query_param(url, "path").as_deref(), &home) {
        Ok(l) => Answer::json(
            200,
            &json!({
                "path": l.path,
                "parent": l.parent,
                "home": l.home,
                "entries": l.entries.iter().map(|e| json!({ "name": e.name, "path": e.path, "hasNightshift": e.has_nightshift })).collect::<Vec<_>>(),
                "cut": l.cut,
            }),
        ),
        Err(e) => refused(&e),
    }
}

/// The answer to `method path` with `body`.
#[must_use]
pub fn route(_shared: &Shared, method: &str, url: &str, body: &[u8]) -> Answer {
    let path = crate::path_of(url);
    match (method, path) {
        ("GET", p) if p == value("API_PATHS", "plugin") => Answer::json(200, &plugin_status()),
        ("GET", p) if p == value("API_PATHS", "projects") => projects_list(),
        ("GET", p) if p == value("PROJECT_PATHS", "found") => found_projects(),
        ("GET", p) if p == value("PROJECT_PATHS", "folders") => folder_listing(url),
        ("POST", p) if p == value("PROJECT_PATHS", "add") => add_project(body),
        ("POST", p) if p == value("PROJECT_PATHS", "remove") => remove_project(body),
        _ => Answer::error(status("notFound"), error("notFound"), None),
    }
}
