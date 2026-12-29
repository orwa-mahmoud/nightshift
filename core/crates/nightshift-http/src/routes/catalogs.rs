//! The catalogs, every project's and one project's: the trees, one entry, and each change.

use std::path::PathBuf;

use serde_json::{json, Value};

use nightshift_application::app::catalogs::{self, CatalogsError};
use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::{catalog_copies, profiles, projects};
use nightshift_domain::url_text::query_value;

use super::{internal, no_copy, Call};
use crate::Answer;

fn failure(what: &str, e: CatalogsError) -> Answer {
    match e {
        CatalogsError::NotFound => Answer::not_found(),
        CatalogsError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        CatalogsError::NoCopy(why) => no_copy(&why),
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

fn project(id: &str) -> Result<PathBuf, Answer> {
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

/// What a route `work`s out in the place it reads, or why there is no such place.
fn within<P>(place: Result<P, Answer>, work: impl FnOnce(P) -> Answer) -> Answer {
    place.map_or_else(|a| a, work)
}

/// What `change` makes of the request's body; `named` is what the body holds, for one that is not
/// JSON.
fn changed(
    call: &Call,
    what: &str,
    named: &str,
    change: impl FnOnce(&Value) -> Result<Value, CatalogsError>,
) -> Answer {
    match serde_json::from_slice::<Value>(call.body) {
        Ok(body) => answer(what, change(&body)),
        Err(_) => Answer::error(
            status("badRequest"),
            error("invalidRequest"),
            Some(&format!("{named} is not JSON")),
        ),
    }
}

/// Where a catalogs route reads: a project's folder, or `None` for the catalogs every project reads
/// (an answer when the project is not one), and the catalog the route names (empty when it names none).
type Place = (Result<Option<PathBuf>, Answer>, String);

/// The answer when `call` is a route of the profiles; `None` when it is not one.
fn profile_route(call: &Call, path: &str) -> Option<Answer> {
    let (get, post) = (call.method == "GET", call.method == "POST");
    if path_match(value("CATALOGS_PATHS", "profileUses"), path).is_some() {
        return get.then(|| answer("reading which profile each project uses", profiles::uses()));
    }
    if path_match(value("CATALOGS_PATHS", "commonProfileReview"), path).is_some() {
        let key = query_value(call.url, text("CATALOG_KEY_PARAM")).unwrap_or_default();
        if get {
            return Some(answer(
                "reading what a changed profile would do",
                profiles::review(None, &key),
            ));
        }
        return post.then(|| {
            changed(call, "applying a changed profile", "the apply", |body| {
                profiles::apply(None, &key, body, call.by_person)
            })
        });
    }
    if let Some(h) = path_match(value("CATALOGS_PATHS", "profileReview"), path) {
        let key = query_value(call.url, text("CATALOG_KEY_PARAM")).unwrap_or_default();
        if get {
            return Some(within(project(&h[0]), |folder| {
                answer(
                    "reading what a changed profile would do",
                    profiles::review(Some(&folder), &key),
                )
            }));
        }
        return post.then(|| {
            within(project(&h[0]), |folder| {
                changed(call, "applying a changed profile", "the apply", |body| {
                    profiles::apply(Some(&folder), &key, body, call.by_person)
                })
            })
        });
    }
    if let Some(h) = path_match(value("CATALOGS_PATHS", "profileReach"), path) {
        if get {
            let key = query_value(call.url, text("CATALOG_KEY_PARAM")).unwrap_or_default();
            return Some(within(project(&h[0]), |folder| {
                answer("reading who has a profile", profiles::reach(&folder, &key))
            }));
        }
        return post.then(|| {
            within(project(&h[0]), |folder| {
                changed(call, "copying a profile to a project", "the copy", |body| {
                    profiles::give(&folder, body)
                })
            })
        });
    }
    let h = path_match(value("CATALOGS_PATHS", "projectProfile"), path)?;
    post.then(|| {
        within(project(&h[0]), |folder| {
            changed(call, "choosing a project's profile", "the choice", |body| {
                profiles::choose(&folder, body)
            })
        })
    })
}

/// The answer when `call` is a catalogs route; `None` when it is not one. A project's routes read
/// its team's entries too; the common routes read the catalogs every project reads.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let place = |key: &str, common: &str| -> Option<Place> {
        if let Some(h) = path_match(value("CATALOGS_PATHS", key), path) {
            return Some((
                project(&h[0]).map(Some),
                h.get(1).cloned().unwrap_or_default(),
            ));
        }
        path_match(value("CATALOGS_PATHS", common), path)
            .map(|h| (Ok(None), h.first().cloned().unwrap_or_default()))
    };
    let (get, post) = (call.method == "GET", call.method == "POST");
    if let Some((folder, _)) = place("catalogs", "common") {
        return get.then(|| {
            within(folder, |f| {
                answer("reading the catalogs", catalogs::all(f.as_deref()))
            })
        });
    }
    if let Some(answered) = profile_route(call, path) {
        return Some(answered);
    }
    if path_match(value("CATALOGS_PATHS", "copies"), path).is_some() {
        if get {
            return Some(answer(
                "reading what projects keep of the catalogs",
                catalog_copies::all(),
            ));
        }
        return post.then(|| {
            let what = "taking copies of the catalogs out of projects";
            changed(call, what, "the choice", catalog_copies::remove)
        });
    }
    if let Some((folder, name)) = place("folders", "commonFolders") {
        if get {
            return Some(within(folder, |f| {
                answer(
                    "reading a catalog's folders",
                    catalogs::folders(f.as_deref(), &name),
                )
            }));
        }
        // A project's own are rules of the project, changed as its settings are.
        return (post && matches!(folder, Ok(None))).then(|| {
            changed(call, "changing a catalog's folders", "the change", |body| {
                catalogs::set_folders(&name, body)
            })
        });
    }
    if let Some((folder, name)) = place("entry", "commonEntry") {
        return get.then(|| {
            let key = query_value(call.url, text("CATALOG_KEY_PARAM")).unwrap_or_default();
            within(folder, |f| {
                answer(
                    "reading a catalog entry",
                    catalogs::entry(f.as_deref(), &name, &key),
                )
            })
        });
    }
    let (folder, name) = place("changes", "commonChanges")?;
    post.then(|| {
        within(folder, |f| {
            changed(call, "changing a catalog", "the change", |body| {
                catalogs::change(f.as_deref(), &name, body)
            })
        })
    })
}
