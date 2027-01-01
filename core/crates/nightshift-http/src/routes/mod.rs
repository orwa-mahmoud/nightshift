//! Each request to an operation: the method and path pick the operation, the body and query give
//! its input, and its result becomes the answer.

use nightshift_application::system::fs::OnDisk as _;
use serde_json::{json, Value};

use crate::{Answer, Shared};

mod agent_sessions;
mod agents;
mod attestation;
mod board;
mod catalogs;
mod characters;
mod chat;
pub(crate) use chat::{is_upload, upload};
mod computer_use;
mod control_room;
mod council;
mod delegations;
mod drafts;
mod findings;
mod health;
mod history;
mod missing;
mod plans;
mod removal;
mod retention;
mod schedules;
mod sharing;
mod shifts;
mod skills;
mod templates;
pub mod timeline;
mod told;
mod updates;
use nightshift_application::app::contract::{error, status, text, value};
use nightshift_application::app::person::{self, PersonError};
use nightshift_application::app::settings::ChangeError;
use nightshift_application::app::{folders, overview, plugin, projects, settings};
use nightshift_domain::punch::ItemState;

/// One request as the routes read it.
pub struct Call<'a> {
    pub method: &'a str,
    pub url: &'a str,
    /// The media type, lowercase, without its parameters.
    pub content_type: &'a str,
    /// The `Authorization` header, which a session's MCP endpoint reads.
    pub authorization: Option<&'a str>,
    /// The `Range` header, by which a player asks for a part of a recording.
    pub range: Option<&'a str>,
    /// Whether the person made this request with their own click on the app's screen.
    pub by_person: bool,
    pub body: &'a [u8],
}

/// An item's state as the contract names it.
fn item_state(s: ItemState) -> &'static str {
    match s {
        ItemState::Open => value("ITEM_STATES", "open"),
        ItemState::Ticked => value("ITEM_STATES", "ticked"),
        ItemState::Stopped => value("ITEM_STATES", "stopped"),
    }
}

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

/// What a request's body says; null when it is no JSON.
fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

/// A request that is refused as it is written, and why.
fn refused(detail: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(detail))
}

pub(crate) fn internal(what: &str, e: &str) -> Answer {
    eprintln!("ns ui: {what} failed: {e}");
    Answer::error(status("internalError"), error("internal"), None)
}

fn summary_json(p: &projects::Summary) -> Value {
    json!({
        "id": p.id, "otherIds": p.other_ids, "name": p.name, "path": p.path,
        "records": records_json(&p.records), "state": p.state.word(),
    })
}

fn records_json(r: &projects::Records) -> Value {
    json!({
        "folder": r.folder, "name": r.name, "chosenBy": r.chosen_by.word(), "other": r.other,
        "before": r.before,
        "trouble": r.trouble.as_ref().map(|t| json!({
            "kind": t.kind.word(), "said": t.said, "command": t.command, "left": t.left,
        })),
    })
}

fn plugin_status() -> Value {
    match plugin::runtime() {
        plugin::Runtime::Usable(p) => json!({
            "installed": true,
            "source": p.source.word(),
            "root": p.root.display().to_string(),
            "version": p.version,
        }),
        plugin::Runtime::Unusable { why, .. } => {
            json!({ "installed": false, "detail": why.text, "words": why.words.json() })
        }
        plugin::Runtime::Missing => json!({ "installed": false, "detail": null, "words": null }),
    }
}

/// The person's home folder as the paths on the list spell it: every link in it followed.
fn home_folder() -> Option<String> {
    let home = nightshift_application::project::paths::home()?;
    let real = nightshift_application::system::fs::resolved(&home).unwrap_or(home);
    Some(real.display().to_string())
}

fn projects_list() -> Answer {
    match projects::list() {
        Ok((list_path, all)) => Answer::json(
            status("ok"),
            &json!({
                "listPath": list_path,
                "home": home_folder(),
                "projects": all.iter().map(summary_json).collect::<Vec<_>>(),
            }),
        ),
        Err(e) => internal("reading the project list", &e),
    }
}

fn projects_overview() -> Answer {
    match overview::every_project() {
        Ok(overview) => Answer::json(status("ok"), &overview),
        Err(e) => internal("reading what goes on in the projects", &e),
    }
}

/// The answer when no copy of the plugin can do what was asked: that none is installed, or what is
/// wrong with the one there.
fn no_copy(why: &plugin::NoCopy) -> Answer {
    match why {
        plugin::NoCopy::Missing => Answer::error(status("conflict"), error("pluginMissing"), None),
        plugin::NoCopy::Unfit(what) => {
            Answer::refusal(status("conflict"), error("nsRefused"), what)
        }
    }
}

fn needs_plugin() -> Option<Answer> {
    plugin::found().err().map(|why| no_copy(&why))
}

fn add_project(body: &[u8]) -> Answer {
    let path = match text_field(body, "path") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    let home = nightshift_application::project::paths::home().unwrap_or_default();
    let folder = match folders::resolve(&path, &home) {
        Ok(f) => f,
        Err(e) => return refused(&e),
    };
    if !folder.holds_folder() {
        return refused(&format!("there is no folder at {}", folder.display()));
    }
    let own = serde_json::from_slice::<Value>(body)
        .is_ok_and(|v| v.get("own").and_then(Value::as_bool) == Some(true));
    match projects::add(&folder.display().to_string(), own) {
        Ok((did, p)) => Answer::json(
            status("ok"),
            &json!({
                "outcome": value("ADD_OUTCOMES", did.word()),
                "project": summary_json(&p),
            }),
        ),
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

fn setup_project(body: &[u8]) -> Answer {
    let id = match text_field(body, "projectId") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    let choices = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    match projects::setup(&id, &choices) {
        Ok((done, said, p)) => Answer::json(
            status("ok"),
            &json!({ "done": done, "said": said, "project": summary_json(&p) }),
        ),
        Err(e) => refused(&e),
    }
}

/// Preview the migration of a project's records, or do it.
fn migrate_project(body: &[u8]) -> Answer {
    let id = match text_field(body, "projectId") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    let asked = serde_json::from_slice::<Value>(body).unwrap_or_default();
    let apply = asked.get("apply").and_then(Value::as_bool) == Some(true);
    let team_copies = match asked.get("teamCopies") {
        None => Vec::new(),
        Some(ids) => match serde_json::from_value::<Vec<String>>(ids.clone()) {
            Ok(ids) => ids,
            Err(_) => {
                return Answer::error(
                    status("badRequest"),
                    error("invalidRequest"),
                    Some("teamCopies names each copy by its id"),
                )
            }
        },
    };
    migrated(projects::migrate(&id, &team_copies, apply))
}

/// Stop a shift that stands in the way of migrating a project's records.
fn stop_to_migrate(body: &[u8]) -> Answer {
    let fields = text_field(body, "projectId")
        .and_then(|id| text_field(body, "shift").map(|shift| (id, shift)));
    let (id, shift) = match fields {
        Ok(f) => f,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    migrated(projects::stop_to_migrate(&id, &shift))
}

/// The answer that says what migrating a project's records came to, or would.
fn migrated(came_to: Result<projects::Migrated, String>) -> Answer {
    match came_to {
        Ok(m) => Answer::json(
            status("ok"),
            &json!({
                "done": m.done, "able": m.able, "atWork": m.at_work.iter().map(|one| json!({ "shift": one.shift, "stopping": one.stopping })).collect::<Vec<_>>(), "moves": m.moves,
                "lists": m.lists, "contracts": m.contracts, "settings": m.settings, "links": m.links, "decisions": m.decisions, "snags": m.snags, "copies": m.copies, "said": m.said,
                "project": summary_json(&m.project),
            }),
        ),
        Err(e) => refused(&e),
    }
}

/// The answer to a change of a project's records folder that was not even looked into.
fn records_refused(why: &str) -> Answer {
    Answer::error(status("conflict"), error("nsRefused"), Some(why))
}

/// Preview a change of a project's records folder, or make it.
fn change_records(body: &[u8]) -> Answer {
    let id = match text_field(body, "projectId") {
        Ok(p) => p,
        Err(a) => return a,
    };
    if let Some(a) = needs_plugin() {
        return a;
    }
    let request = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    match projects::change_records(&id, &request) {
        Ok(r) => Answer::json(
            status("ok"),
            &json!({
                "done": r.done, "able": r.able, "atWork": r.at_work, "from": r.from, "to": r.to,
                "said": r.said, "why": r.why.map(|why| why.json()),
                "project": summary_json(&r.project),
            }),
        ),
        Err(e) => records_refused(&e),
    }
}

/// Why accepting a link that did not come from the person's own click is refused.
const ACCEPTED_BY_PERSON: &str =
    "only the person's own click in the app accepts a link that leads outside the project";

/// Accept a project's own link that leads outside it, when the person clicked it themselves.
fn accept_link(call: &Call) -> Answer {
    if !call.by_person {
        return Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(ACCEPTED_BY_PERSON),
        );
    }
    let (id, folder) = match (
        text_field(call.body, "projectId"),
        text_field(call.body, "folder"),
    ) {
        (Ok(id), Ok(folder)) => (id, folder),
        (Err(a), _) | (_, Err(a)) => return a,
    };
    match projects::accept_link(&id, &folder) {
        Ok(p) => Answer::json(status("ok"), &json!({ "project": summary_json(&p) })),
        Err(e) => records_refused(&e),
    }
}

fn found_projects() -> Answer {
    match projects::found() {
        Ok(all) => Answer::json(
            status("ok"),
            &json!({ "projects": all.iter().map(|(name, path)| json!({ "name": name, "path": path })).collect::<Vec<_>>() }),
        ),
        Err(e) => refused(&e),
    }
}

fn folder_listing(url: &str) -> Answer {
    let home = nightshift_application::project::paths::home().unwrap_or_default();
    let asked = |name: &str| nightshift_domain::url_text::query_value(url, name);
    let files = asked(text("FOLDER_FILES_PARAM")).is_some();
    match folders::list(asked("path").as_deref(), files, &home) {
        Ok(l) => {
            let mut listing = json!({
                "path": l.path,
                "parent": l.parent,
                "home": l.home,
                "projectId": l.project,
                "entries": l.entries.iter().map(|e| json!({ "name": e.name, "path": e.path, "hasNightshift": e.has_nightshift, "projectId": e.project })).collect::<Vec<_>>(),
            });
            if let Some(files) = l.files {
                listing["files"] = files
                    .iter()
                    .map(|f| json!({ "name": f.name, "path": f.path }))
                    .collect();
            }
            Answer::json(status("ok"), &listing)
        }
        Err(e) => refused(&e),
    }
}

fn settings_json(c: &settings::Current) -> Value {
    json!({ "settings": c.settings, "hasOwnBackground": c.has_own_background })
}

fn settings_answer(what: &str, result: Result<settings::Current, String>) -> Answer {
    match result {
        Ok(c) => Answer::json(status("ok"), &settings_json(&c)),
        Err(e) => internal(what, &e),
    }
}

fn update_settings(body: &[u8]) -> Answer {
    let Ok(parsed) = serde_json::from_slice::<Value>(body) else {
        return Answer::error(status("badRequest"), error("invalidSettings"), None);
    };
    match settings::parse_patch(&parsed) {
        Ok(patch) => match settings::update(&patch) {
            Err(ChangeError::Conflict(why)) => {
                Answer::error(status("badRequest"), error("invalidSettings"), Some(&why))
            }
            Err(ChangeError::Failed(why)) => internal("saving settings", &why),
            Ok(kept) => Answer::json(status("ok"), &settings_json(&kept)),
        },
        Err(e) => {
            eprintln!(
                "ns ui: refused an invalid settings change: field {}",
                e.field
            );
            Answer::error(status("badRequest"), error("invalidSettings"), None)
        }
    }
}

/// Why a change to signing that did not come from the person's own click is refused.
const SIGNING_BY_PERSON: &str = "only the person's own click in the app changes Sign what I do";

fn person_answer(what: &str, result: Result<Value, PersonError>) -> Answer {
    match result {
        Ok(setting) => Answer::json(status("ok"), &setting),
        Err(PersonError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidSettings"), Some(&why))
        }
        Err(PersonError::NotByPerson) => Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(SIGNING_BY_PERSON),
        ),
        Err(PersonError::Failed(why)) => internal(what, &why),
    }
}

fn own_background() -> Answer {
    match settings::background() {
        Ok(Some(image)) => Answer::bytes(status("ok"), &image.content_type, image.bytes)
            .with_header("cache-control", "no-store"),
        Ok(None) => Answer::not_found(),
        Err(e) => internal("reading the background", &e),
    }
}

fn set_background(call: &Call) -> Answer {
    if !settings::is_image_type(call.content_type) || call.body.is_empty() {
        return Answer::error(
            status("unsupportedMediaType"),
            error("unsupportedImage"),
            None,
        );
    }
    let image = settings::Image {
        bytes: call.body.to_vec(),
        content_type: call.content_type.to_owned(),
    };
    settings_answer("saving the background", settings::set_background(&image))
}

/// The longest message or stack a screen's error report keeps, and the longest path.
const REPORT_FIELD_MAX: usize = 20_000;
const REPORT_PATH_MAX: usize = 2_000;

fn clipped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A screen that breaks reports here, so the full error lands in the server's log.
fn client_error(body: &[u8]) -> Answer {
    let report = serde_json::from_slice::<Value>(body).ok();
    let field = |name: &str| report.as_ref().and_then(|r| r.get(name));
    let (Some(message), Some(path)) = (
        field("message").and_then(Value::as_str),
        field("path").and_then(Value::as_str),
    ) else {
        return Answer::error(status("badRequest"), error("invalidSettings"), None);
    };
    let stack = match field("stack") {
        Some(Value::String(s)) => clipped(s, REPORT_FIELD_MAX),
        Some(Value::Null) => String::new(),
        _ => return Answer::error(status("badRequest"), error("invalidSettings"), None),
    };
    eprintln!(
        "ns ui: a screen failed in the browser at {}: {}\n{stack}",
        clipped(path, REPORT_PATH_MAX),
        clipped(message, REPORT_FIELD_MAX)
    );
    Answer::no_content()
}

/// The answer to one call; one that names what is not there says what is.
#[must_use]
pub fn route(shared: &Shared, call: &Call) -> Answer {
    missing::named(shared, crate::path_of(call.url), answered(shared, call))
}

fn answered(shared: &Shared, call: &Call) -> Answer {
    if let Some(answer) = shifts::route(call)
        .or_else(|| plans::manage_route(call))
        .or_else(|| plans::route(call))
        .or_else(|| drafts::route(call))
        .or_else(|| findings::route(call))
        .or_else(|| history::route(call))
        .or_else(|| templates::route(call))
        .or_else(|| catalogs::route(call))
        .or_else(|| health::route(call))
        .or_else(|| removal::route(call))
        .or_else(|| retention::route(call))
        .or_else(|| attestation::route(call))
        .or_else(|| sharing::route(shared, call))
        .or_else(|| schedules::route(shared, call))
        .or_else(|| chat::route(shared, call))
        .or_else(|| control_room::route(shared, call))
        .or_else(|| council::route(shared, call))
        .or_else(|| board::route(shared, call))
        .or_else(|| characters::route(shared, call))
        .or_else(|| skills::route(shared, call))
        .or_else(|| told::route(shared, call))
        .or_else(|| delegations::route(shared, call))
        .or_else(|| agents::route(call))
        .or_else(|| agent_sessions::route(shared, call))
        .or_else(|| updates::route(shared, call))
    {
        return answer;
    }
    let (method, url, body) = (call.method, call.url, call.body);
    let path = crate::path_of(url);
    match (method, path) {
        ("GET", p) if p == value("API_PATHS", "plugin") => {
            Answer::json(status("ok"), &plugin_status())
        }
        ("GET", p) if p == value("START_PATHS", "command") => {
            Answer::json(status("ok"), &json!({ "command": shared.start_command }))
        }
        ("GET", p) if p == value("API_PATHS", "projects") => projects_list(),
        ("GET", p) if p == value("PROJECT_PATHS", "found") => found_projects(),
        ("GET", p) if p == value("PROJECT_PATHS", "overview") => projects_overview(),
        ("GET", p) if p == value("PROJECT_PATHS", "folders") => folder_listing(url),
        ("POST", p) if p == value("PROJECT_PATHS", "add") => add_project(body),
        ("POST", p) if p == value("PROJECT_PATHS", "remove") => remove_project(body),
        ("POST", p) if p == value("PROJECT_PATHS", "setup") => setup_project(body),
        ("POST", p) if p == value("PROJECT_PATHS", "migrate") => migrate_project(body),
        ("POST", p) if p == value("PROJECT_PATHS", "stopToMigrate") => stop_to_migrate(body),
        ("POST", p) if p == value("PROJECT_PATHS", "records") => change_records(body),
        ("POST", p) if p == value("PROJECT_PATHS", "acceptLink") => accept_link(call),
        ("GET", p) if p == value("SETTINGS_PATHS", "settings") => {
            settings_answer("reading settings", settings::read())
        }
        ("PUT", p) if p == value("SETTINGS_PATHS", "settings") => update_settings(body),
        ("GET", p) if p == value("SETTINGS_PATHS", "person") => {
            person_answer("reading the person's setting", person::read())
        }
        ("PUT", p) if p == value("SETTINGS_PATHS", "person") => person_answer(
            "saving the person's setting",
            person::change(
                &serde_json::from_slice(call.body).unwrap_or(Value::Null),
                call.by_person,
            ),
        ),
        ("GET", p) if p == value("SETTINGS_PATHS", "background") => own_background(),
        ("PUT", p) if p == value("SETTINGS_PATHS", "background") => set_background(call),
        ("DELETE", p) if p == value("SETTINGS_PATHS", "background") => {
            settings_answer("removing the background", settings::remove_background())
        }
        ("POST", p) if p == value("SETTINGS_PATHS", "clientErrors") => client_error(body),
        _ => Answer::not_found(),
    }
}
