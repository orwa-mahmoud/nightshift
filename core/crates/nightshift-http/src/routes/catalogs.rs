//! A project's catalogs: the trees, one entry, and each change.

use serde_json::{json, Value};

use nightshift_application::app::catalogs::{self, CatalogsError};
use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::projects;
use nightshift_domain::url_text::query_value;

use super::{internal, Call};
use crate::Answer;

fn failure(what: &str, e: CatalogsError) -> Answer {
    match e {
        CatalogsError::NotFound => Answer::error(status("notFound"), error("notFound"), None),
        CatalogsError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        CatalogsError::PluginMissing => {
            Answer::error(status("conflict"), error("pluginMissing"), None)
        }
        CatalogsError::Refused { reason, detail } => Answer::json(
            status("conflict"),
            &json!({ "error": error("catalogRefused"), "reason": reason, "detail": detail }),
        ),
        CatalogsError::Broken(problems) => Answer::json(
            status("badRequest"),
            &json!({
                "error": error("catalogBroken"),
                "problems": problems.iter().map(|(line, text)| json!({
                    "key": null, "source": null, "location": null, "line": line, "text": text,
                })).collect::<Vec<_>>(),
            }),
        ),
        CatalogsError::Unreadable(why) => internal(what, &why),
    }
}

fn answer(what: &str, done: Result<Value, CatalogsError>) -> Answer {
    done.map_or_else(|e| failure(what, e), |v| Answer::json(status("ok"), &v))
}

fn project(id: &str) -> Result<std::path::PathBuf, Answer> {
    match projects::by_id(id) {
        Ok(Some(p)) if p.state == projects::State::Ready => Ok(p.path.into()),
        Ok(_) => Err(Answer::error(
            status("notFound"),
            error("unknownProject"),
            None,
        )),
        Err(e) => Err(internal("reading the project list", &e)),
    }
}

/// The answer when `call` is a catalogs route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(h) = path_match(value("CATALOGS_PATHS", "catalogs"), path) {
        return (call.method == "GET").then(|| match project(&h[0]) {
            Ok(folder) => answer("reading the catalogs", catalogs::all(&folder)),
            Err(a) => a,
        });
    }
    if let Some(h) = path_match(value("CATALOGS_PATHS", "entry"), path) {
        return (call.method == "GET").then(|| match project(&h[0]) {
            Ok(folder) => {
                let key = query_value(call.url, text("CATALOG_KEY_PARAM")).unwrap_or_default();
                answer(
                    "reading a catalog entry",
                    catalogs::entry(&folder, &h[1], &key),
                )
            }
            Err(a) => a,
        });
    }
    let h = path_match(value("CATALOGS_PATHS", "changes"), path)?;
    (call.method == "POST").then(|| match project(&h[0]) {
        Ok(folder) => match serde_json::from_slice::<Value>(call.body) {
            Ok(body) => answer(
                "changing a catalog",
                catalogs::change(&folder, &h[1], &body),
            ),
            Err(_) => Answer::error(
                status("badRequest"),
                error("invalidRequest"),
                Some("the change is not JSON"),
            ),
        },
        Err(a) => a,
    })
}
