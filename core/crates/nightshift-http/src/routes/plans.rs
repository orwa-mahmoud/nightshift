//! A project's waiting plans, its decisions, the role defaults and the contract template.

use std::path::PathBuf;

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::plans::{self, PlansError};
use nightshift_application::app::projects;
use nightshift_domain::plan_records::{Decision, HostSeat, Plan, Review, RoleSeat};
use nightshift_domain::punch::ItemState;
use nightshift_infra::record_index::{Query, Sort};

use super::{internal, Call};
use crate::Answer;

/// The one contract template there is, and where it comes from, as the contract types them.
const TEMPLATE_ID: &str = "punch-list";
const TEMPLATE_SOURCE: &str = "shipped";

fn failed(what: &str, e: PlansError) -> Answer {
    let (code, key) = match e {
        PlansError::NotFound => ("notFound", "notFound"),
        PlansError::Invalid => ("badRequest", "invalidRequest"),
        PlansError::PluginMissing => ("conflict", "pluginMissing"),
        PlansError::Refused => ("conflict", "nsRefused"),
        PlansError::Unreadable(why) => return internal(what, &why),
    };
    Answer::error(status(code), error(key), None)
}

fn project(id: &str) -> Result<PathBuf, Answer> {
    match projects::by_id(id) {
        Ok(Some(p)) if p.state == projects::State::Ready => Ok(PathBuf::from(p.path)),
        Ok(_) => Err(Answer::error(
            status("notFound"),
            error("unknownProject"),
            None,
        )),
        Err(e) => Err(internal("reading the project list", &e)),
    }
}

fn seat_json(s: &HostSeat) -> Value {
    let mut out = json!({ "host": s.host });
    if let Some(m) = &s.model {
        out["model"] = json!(m);
    }
    if let Some(e) = &s.effort {
        out["effort"] = json!(e);
    }
    out
}

fn item_state(s: ItemState) -> &'static str {
    match s {
        ItemState::Open => value("ITEM_STATES", "open"),
        ItemState::Ticked => value("ITEM_STATES", "ticked"),
        ItemState::Stopped => value("ITEM_STATES", "stopped"),
    }
}

fn plan_json(project: &std::path::Path, p: &Plan) -> Value {
    json!({
        "key": p.key,
        "path": plans::plan_path(project, &p.key).ok(),
        "name": p.name,
        "contract": p.contract,
        "gates": nightshift_domain::morning_read::gate_commands(&p.contract),
        "items": p.items.iter().map(|i| json!({
            "id": i.id,
            "number": i.number,
            "title": i.title,
            "state": item_state(i.state),
            "worker": i.worker.as_ref().map(seat_json),
            "review": i.review.as_ref().map(|r| match r {
                Review::None => json!("none"),
                Review::Seat(s) => seat_json(s),
            }),
            "fallback": i.fallback.iter().map(seat_json).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "record": p.record,
    })
}

fn decision_json(d: &Decision) -> Value {
    json!({
        "id": d.id, "title": d.title, "kind": d.kind, "status": d.status, "run": d.run, "item": d.item,
        "by": d.by, "created": d.created, "answered": d.answered, "answeredAt": d.answered_at,
        "answer": d.answer, "state": d.state.word(), "archived": d.archived, "notice": d.notice,
        "text": d.text, "path": d.path, "receipt": d.receipt,
    })
}

/// The decisions a request's address asks for: `state` (several, comma-separated), `kind`
/// (`decision` or `notice`), `run`, `item`, `by`, `parkedFrom`, `parkedTo`, `answeredFrom`,
/// `answeredTo` (days), `q` (words), `sort` and `order` (`asc` or `desc`). `None` for a value no
/// decision can have, so a mistyped filter is refused instead of answering with nothing.
fn decision_query(url: &str) -> Option<Query> {
    use nightshift_domain::decision::State;
    use nightshift_domain::url_text::query_value;
    let text = |name: &str| query_value(url, name).unwrap_or_default();
    let day = |name: &str| {
        let value = text(name);
        let shaped = value.len() == 10
            && value.char_indices().all(|(i, c)| match i {
                4 | 7 => c == '-',
                _ => c.is_ascii_digit(),
            });
        (value.is_empty() || shaped).then_some(value)
    };
    let states: Vec<String> = text("state")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if states.iter().any(|s| State::of(s).word() != s) {
        return None;
    }
    let notice = match text("kind").as_str() {
        "" => None,
        "decision" => Some(false),
        "notice" => Some(true),
        _ => return None,
    };
    let sort = match text("sort").as_str() {
        "" => Sort::default(),
        named => Sort::named(named)?,
    };
    let descending = match text("order").as_str() {
        "" | "asc" => false,
        "desc" => true,
        _ => return None,
    };
    Some(Query {
        states,
        notice,
        run: text("run"),
        item: text("item"),
        by: text("by"),
        parked_from: day("parkedFrom")?,
        parked_to: day("parkedTo")?,
        answered_from: day("answeredFrom")?,
        answered_to: day("answeredTo")?,
        words: text("q"),
        sort,
        descending,
    })
}

fn role_seat_json(s: &RoleSeat) -> Value {
    json!({ "host": s[0], "model": s[1], "effort": s[2] })
}

fn start_options_json(o: &plans::StartOptions) -> Value {
    json!({
        "branch": o.branch,
        "branches": o.branches,
        "settings": o.settings,
        "coordinator": role_seat_json(&o.coordinator),
    })
}

fn workers_json(seats: &[RoleSeat; 3]) -> Value {
    let one = role_seat_json;
    json!({
        "workers": {
            value("WORKER_ROLES", "coordinator"): one(&seats[0]),
            value("WORKER_ROLES", "helper"): one(&seats[1]),
            value("WORKER_ROLES", "reviewer"): one(&seats[2]),
        }
    })
}

fn body(call: &Call) -> Result<Value, Answer> {
    serde_json::from_slice(call.body)
        .map_err(|_| Answer::error(status("badRequest"), error("invalidRequest"), None))
}

fn ok(v: &Value) -> Answer {
    Answer::json(status("ok"), v)
}

fn answer_for(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("PLAN_PATHS", key), path);
    let (get, post) = (call.method == "GET", call.method == "POST");
    let with = |id: &str, work: &dyn Fn(PathBuf) -> Answer| match project(id) {
        Ok(p) => work(p),
        Err(a) => a,
    };
    let parsed = || body(call);
    if let Some(h) = at("plans") {
        return Some(with(&h[0], &|p| {
            if get {
                return plans::plans(&p).map_or_else(
                    |e| failed("reading plans", e),
                    |all| ok(&json!({ "plans": all.iter().map(|plan| plan_json(&p, plan)).collect::<Vec<_>>() })),
                );
            }
            if !post {
                return Answer::error(status("notFound"), error("notFound"), None);
            }
            match parsed() {
                Ok(b) => plans::create(&p, &b).map_or_else(
                    |e| failed("starting a plan", e),
                    |plan| ok(&json!({ "plan": plan_json(&p, &plan) })),
                ),
                Err(a) => a,
            }
        }));
    }
    if let (true, Some(h)) = (get, at("plan")) {
        return Some(with(&h[0], &|p| {
            plans::plan(&p, &h[1]).map_or_else(
                |e| failed("reading a plan", e),
                |plan| ok(&json!({ "plan": plan_json(&p, &plan) })),
            )
        }));
    }
    if let (true, Some(h)) = (get, at("templates")) {
        return Some(with(&h[0], &|_| match plans::template() {
            Ok(Some(text)) => ok(
                &json!({ "templates": [{ "id": TEMPLATE_ID, "source": TEMPLATE_SOURCE, "text": text }] }),
            ),
            Ok(None) => ok(&json!({ "templates": [] })),
            Err(e) => failed("reading the contract template", e),
        }));
    }
    if let (true, Some(h)) = (get, at("decisions")) {
        return Some(with(&h[0], &|p| {
            let Some(query) = decision_query(call.url) else {
                return failed("reading decisions", PlansError::Invalid);
            };
            plans::decisions(&p, &query).map_or_else(
                |e| failed("reading decisions", e),
                |all| {
                    ok(&json!({ "decisions": all.iter().map(decision_json).collect::<Vec<_>>() }))
                },
            )
        }));
    }
    if let (true, Some(h)) = (post, at("decision")) {
        return Some(with(&h[0], &|p| match parsed() {
            Ok(b) => plans::answer(&p, &h[1], &b).map_or_else(
                |e| failed("answering a decision", e),
                |d| ok(&json!({ "decision": decision_json(&d) })),
            ),
            Err(a) => a,
        }));
    }
    if let Some(h) = at("workers") {
        return Some(with(&h[0], &|p| {
            if get {
                return plans::workers(&p).map_or_else(
                    |e| failed("reading the role defaults", e),
                    |w| ok(&workers_json(&w)),
                );
            }
            if !post {
                return Answer::error(status("notFound"), error("notFound"), None);
            }
            match parsed() {
                Ok(b) => plans::set_workers(&p, &b).map_or_else(
                    |e| failed("setting a role default", e),
                    |w| ok(&workers_json(&w)),
                ),
                Err(a) => a,
            }
        }));
    }
    if let (true, Some(h)) = (post, at("assignment")) {
        return Some(with(&h[0], &|p| match parsed() {
            Ok(b) => plans::assign(&p, &h[1], &h[2], &b).map_or_else(
                |e| failed("assigning an item", e),
                |plan| ok(&json!({ "plan": plan_json(&p, &plan) })),
            ),
            Err(a) => a,
        }));
    }
    None
}

/// What Start reads before it runs a plan, and giving a staged plan's items their ids.
fn start_answer(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("PLAN_PATHS", key), path);
    if let (true, Some(h)) = (call.method == "GET", at("startOptions")) {
        return Some(match project(&h[0]) {
            Ok(p) => plans::start_options(&p).map_or_else(
                |e| failed("reading the start choices", e),
                |o| ok(&start_options_json(&o)),
            ),
            Err(a) => a,
        });
    }
    if let (true, Some(h)) = (call.method == "POST", at("itemIds")) {
        return Some(match project(&h[0]) {
            Ok(p) => plans::assign_ids(&p, &h[1]).map_or_else(
                |e| failed("giving a plan's items their ids", e),
                |plan| ok(&json!({ "plan": plan_json(&p, &plan) })),
            ),
            Err(a) => a,
        });
    }
    None
}

/// The answer when `call` is a plans route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    answer_for(call, path).or_else(|| start_answer(call, path))
}
