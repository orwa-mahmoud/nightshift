//! A project's drafts and ideas, the orders Hunt left, and the labels its records can carry.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_application::app::contract::{path_match, value};
use nightshift_application::app::drafts::{self, Listed, Waiting};
use nightshift_application::app::plans::PlansError;
use nightshift_infra::labels::Labels;

use super::plans::{failed, ok, project, with_body};
use super::Call;
use crate::Answer;

fn draft_json(listed: &Listed) -> Value {
    let d = &listed.draft;
    json!({
        "id": d.id, "kind": d.kind.word(), "state": d.state.word(), "title": d.title,
        "body": d.body, "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags, "after": d.after, "from": d.from, "created": d.created,
        "plan": d.plan, "closed": d.closed, "path": listed.path,
    })
}

fn waiting_json(w: &Waiting) -> Value {
    json!({
        "drafts": w.drafts.iter().map(draft_json).collect::<Vec<_>>(),
        "orders": w.orders.iter().map(|o| json!({
            "title": o.title, "body": o.body, "created": o.created, "hours": o.hours,
        })).collect::<Vec<_>>(),
        "ordersPath": w.orders_path,
    })
}

fn labels_json(labels: &Labels) -> Value {
    labels
        .0
        .iter()
        .map(|l| json!({ "key": l.key, "name": l.name, "when": l.when, "color": l.color, "hidden": l.hidden }))
        .collect()
}

/// The project's priorities; none when its records cannot be read, so its plans still show.
pub(super) fn priorities(p: &Path) -> Labels {
    drafts::labels(p).map_or_default(|(priorities, _)| priorities)
}

fn one(what: &str, found: Result<Listed, PlansError>) -> Answer {
    found.map_or_else(
        |e| failed(what, e),
        |d| ok(&json!({ "draft": draft_json(&d) })),
    )
}

fn all(what: &str, found: Result<Waiting, PlansError>) -> Answer {
    found.map_or_else(|e| failed(what, e), |w| ok(&waiting_json(&w)))
}

/// The answer when `call` is a drafts route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let at = |key: &str| path_match(value("DRAFT_PATHS", key), path);
    let (get, post) = (call.method == "GET", call.method == "POST");
    let with = |id: &str, work: &dyn Fn(&Path) -> Answer| match project(id) {
        Ok(p) => work(&p),
        Err(a) => a,
    };
    if let (true, Some(h)) = (get, at("drafts")) {
        return Some(with(&h[0], &|p| all("reading drafts", drafts::waiting(p))));
    }
    if let (true, Some(h)) = (get, at("labels")) {
        return Some(with(&h[0], &|p| {
            drafts::labels(p).map_or_else(
                |e| failed("reading the labels", e),
                |(priorities, tags)| {
                    ok(&json!({ "priorities": labels_json(&priorities), "tags": labels_json(&tags) }))
                },
            )
        }));
    }
    if !post {
        return None;
    }
    if let Some(h) = at("drafts") {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| one("writing a draft", drafts::create(p, &b)))
        }));
    }
    if let Some(h) = at("draft") {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| {
                one("changing a draft", drafts::change(p, &h[1], &b))
            })
        }));
    }
    if let Some(h) = at("move") {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| {
                one("closing a draft", drafts::close(p, &h[1], &b))
            })
        }));
    }
    let h = at("toPlan")?;
    Some(with(&h[0], &|p| {
        with_body(call, |b| {
            all("putting drafts into a plan", drafts::to_plan(p, &b))
        })
    }))
}
