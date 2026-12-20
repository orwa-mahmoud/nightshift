//! A project's open findings: listed, closed with a disposition, or kept for later as a draft.

use std::path::Path;

use serde_json::{json, Value};

use nightshift_application::app::contract::{path_match, value};
use nightshift_application::app::findings::{self, Listed};

use super::plans::{failed, ok, project, with_body};
use super::Call;
use crate::Answer;

fn finding_json(l: &Listed) -> Value {
    let f = &l.found.finding;
    json!({
        "id": f.id, "title": f.title, "evidence": f.evidence, "day": f.day,
        "shift": l.found.shift, "shiftId": l.shift_id,
        "item": l.found.item.as_ref().map(|(id, title)| json!({ "id": id, "title": title })),
        "path": l.path,
    })
}

fn list(p: &Path) -> Answer {
    findings::open(p).map_or_else(
        |e| failed("reading the findings", e),
        |all| ok(&json!({ "findings": all.iter().map(finding_json).collect::<Vec<_>>() })),
    )
}

/// The answer when `call` is a findings route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let at = |key: &str| path_match(value("FINDING_PATHS", key), path);
    let with = |id: &str, work: &dyn Fn(&Path) -> Answer| match project(id) {
        Ok(p) => work(&p),
        Err(a) => a,
    };
    if call.method == "GET" {
        return at("findings").map(|h| with(&h[0], &list));
    }
    if call.method != "POST" {
        return None;
    }
    if let Some(h) = at("close") {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| match findings::close(p, &h[1], &b) {
                Ok(()) => list(p),
                Err(e) => failed("closing a finding", e),
            })
        }));
    }
    let h = at("draft")?;
    Some(with(&h[0], &|p| {
        findings::to_draft(p, &h[1]).map_or_else(
            |e| failed("keeping a finding as a draft", e),
            |id| ok(&json!({ "draftId": id })),
        )
    }))
}
