//! A project's drafts and ideas, the orders Hunt left, and the labels its records can carry.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::drafts::{self, Listed, Waiting};
use nightshift_application::app::issues::{self, Issue, IssuesError};
use nightshift_application::app::plans::PlansError;
use nightshift_application::rules::labels::Labels;

use super::plans::{failed, ok, project, with_body};
use super::Call;
use crate::Answer;

fn draft_json(listed: &Listed) -> Value {
    let d = &listed.draft;
    json!({
        "id": d.id, "kind": d.kind.word(), "state": d.state.word(), "title": d.title,
        "body": d.body, "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags, "after": d.after, "from": d.from, "created": d.created, "updated": listed.updated,
        "plan": d.plan, "closed": d.closed, "path": listed.path,
        "archivedShift": listed.archived_shift,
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

fn issue_json(issue: &Issue) -> Value {
    json!({
        "url": issue.url, "repository": issue.repository, "number": issue.number,
        "title": issue.title, "body": issue.body, "labels": issue.labels, "open": issue.open,
        "already": issue.already,
    })
}

/// Why GitHub's issues could not be read, in a code the app words.
fn issues_failed(what: &str, e: IssuesError) -> Answer {
    match e {
        IssuesError::NoCommand => {
            Answer::error(status("conflict"), error("githubCommandMissing"), None)
        }
        IssuesError::SignedOut => Answer::error(status("conflict"), error("githubSignedOut"), None),
        IssuesError::Failed(why) => {
            Answer::error(status("conflict"), error("githubFailed"), Some(&why))
        }
        IssuesError::Plans(e) => failed(what, e),
    }
}

/// The project's open issues to pick from, the named ones read, or the chosen ones brought in.
fn issues_route(call: &Call, p: &Path, bring_in: bool) -> Answer {
    if call.method == "GET" {
        return issues::open(p).map_or_else(
            |e| issues_failed("reading the open issues", e),
            |found| {
                let (repository, all) = found.map_or((None, Vec::new()), |(r, all)| (Some(r), all));
                ok(&json!({
                    "repository": repository,
                    "issues": all.iter().map(issue_json).collect::<Vec<_>>(),
                }))
            },
        );
    }
    with_body(call, |b| {
        if bring_in {
            return issues::bring_in(p, &b).map_or_else(
                |e| issues_failed("bringing issues in", e),
                |titles| ok(&json!({ "titles": titles })),
            );
        }
        issues::read(p, &b).map_or_else(
            |e| issues_failed("reading issues", e),
            |all| {
                ok(&json!({ "issues": all.iter().map(|n| json!({
                    "said": n.said, "issue": n.issue.as_ref().map(issue_json),
                })).collect::<Vec<_>>() }))
            },
        )
    })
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
    if let Some(h) = at("issues").filter(|_| get || post) {
        return Some(with(&h[0], &|p| issues_route(call, p, false)));
    }
    if !post {
        return None;
    }
    if let Some(h) = at("bringIn") {
        return Some(with(&h[0], &|p| issues_route(call, p, true)));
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
                drafts::close(p, &h[1], &b).map_or_else(
                    |e| failed("closing a draft", e),
                    |left| ok(&json!({ "draft": left.as_ref().map(draft_json) })),
                )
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
