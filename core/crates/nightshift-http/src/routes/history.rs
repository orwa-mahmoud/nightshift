//! A project's history and the usage across projects.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::history::{self, Entry, Summarized};
use nightshift_domain::usage_rollup::{Filter, Overview, Totals};

use super::{internal, Call};
use crate::Answer;

/// The index fields a filed shift carries, as the contract names them, by their index key.
const SHIFT_FIELDS: [(&str, &str); 14] = [
    ("objective", "objective"),
    ("contracts", "contracts"),
    ("verification", "verification"),
    ("sources", "sources"),
    ("limits", "limits"),
    ("outcome", "outcome"),
    ("evidence", "evidence"),
    ("commits", "commits"),
    ("duration", "duration"),
    ("usage", "usage"),
    ("ending", "ending"),
    ("openItems", "open items"),
    ("earlier", "earlier"),
    ("recordGaps", "record gaps"),
];

fn totals_json(t: &Totals) -> Value {
    json!({
        "workingSeconds": t.working_seconds,
        "pausedSeconds": t.paused_seconds,
        "pauses": t.pauses.iter().map(|(reason, seconds)| json!({ "reason": reason, "seconds": seconds })).collect::<Vec<_>>(),
        "input": t.input,
        "cacheWrite": t.cache_write,
        "cacheRead": t.cache_read,
        "output": t.output,
        "reasoning": t.reasoning,
    })
}

fn overview_json(o: &Overview) -> Value {
    json!({
        "total": totals_json(&o.total),
        "byProject": o.by_project.iter().map(|(id, name, t)| json!({ "projectId": id, "name": name, "totals": totals_json(t) })).collect::<Vec<_>>(),
        "byShift": o.by_shift.iter().map(|r| json!({ "projectId": r.project_id, "shift": r.shift, "id": r.shift_id, "title": r.shift_title, "filed": r.filed, "teammate": r.teammate, "totals": totals_json(&r.totals) })).collect::<Vec<_>>(),
        "byModel": o.by_model.iter().map(|m| json!({ "model": m.model, "host": m.host, "connection": m.connection, "totals": totals_json(&m.totals) })).collect::<Vec<_>>(),
        "byTeammate": o.by_teammate.iter().map(|(who, t)| json!({ "teammate": who, "totals": totals_json(t) })).collect::<Vec<_>>(),
        "models": o.models,
        "projects": o.projects.iter().map(|(id, name)| json!({ "projectId": id, "name": name })).collect::<Vec<_>>(),
        "teammates": o.teammates,
    })
}

fn entry_json(entry: &Entry) -> Value {
    let s = &entry.shift;
    let mut out = json!({
        "folder": s.folder,
        "title": s.title,
        "version": s.version,
        "hostLine": s.host_line,
        "host": s.host,
        "shiftId": s.shift_id,
        "workTarget": s.work_target,
        "branch": s.branch,
        "base": s.base,
        "records": entry.records,
    });
    for (name, key) in SHIFT_FIELDS {
        out[name] = json!(s.field(key));
    }
    out
}

/// A shift's delivery summary as the contract shapes it.
fn summary_json(s: &Summarized) -> Value {
    json!({
        "folder": s.folder,
        "path": s.path,
        "title": s.delivery.title,
        "usage": s.delivery.usage,
        "records": s.records,
        "completed": s.coverage.completed,
        "covered": s.coverage.covered,
        "missing": s.coverage.missing,
        "items": s.delivery.items.iter().map(|i| json!({
            "number": i.number, "id": i.id, "title": i.title,
            "outcome": i.outcome, "verification": i.verification, "limitations": i.limitations,
            "decisions": i.decisions, "references": i.references,
        })).collect::<Vec<_>>(),
    })
}

/// The list of `filter` that the query's word `k` adds to; `None` for a word it does not know.
fn list_of<'a>(filter: &'a mut Filter, k: &str) -> Option<&'a mut Vec<String>> {
    if k == value("USAGE_QUERY", "model") {
        Some(&mut filter.models)
    } else if k == value("USAGE_QUERY", "project") {
        Some(&mut filter.projects)
    } else if k == value("USAGE_QUERY", "teammate") {
        Some(&mut filter.teammates)
    } else {
        None
    }
}

/// The filter a usage request asks for, or what is wrong with it.
fn filter_of(url: &str) -> Result<Filter, String> {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    let mut filter = Filter::default();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, raw) = pair.split_once('=').unwrap_or((pair, ""));
        let v = nightshift_domain::url_text::percent_decoded(&raw.replace('+', " "))
            .ok_or_else(|| format!("{k} is not readable text"))?;
        let epoch = |name: &str| {
            v.parse::<u64>()
                .map_err(|_| format!("{name} must be a whole number of seconds, not {v}"))
        };
        if k == value("USAGE_QUERY", "from") {
            filter.from = Some(epoch(k)?);
        } else if k == value("USAGE_QUERY", "to") {
            filter.to = Some(epoch(k)?);
        } else if let Some(list) = list_of(&mut filter, k) {
            if v.is_empty() {
                return Err(format!("{k} cannot be empty"));
            }
            list.push(v);
        }
    }
    if let (Some(from), Some(to)) = (filter.from, filter.to) {
        if from >= to {
            return Err(format!("from ({from}) must come before to ({to})"));
        }
    }
    Ok(filter)
}

/// The answer when `call` is a history route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    if call.method != "GET" {
        return None;
    }
    let path = crate::path_of(call.url);
    if path == value("API_PATHS", "usage") {
        return Some(match filter_of(call.url) {
            Ok(f) => history::overview(&f).map_or_else(
                |e| internal("adding up usage", &e),
                |o| Answer::json(status("ok"), &overview_json(&o)),
            ),
            Err(why) => Answer::error(status("badRequest"), error("invalidRequest"), Some(&why)),
        });
    }
    let h = path_match(value("API_PATHS", "projectHistory"), path)?;
    Some(match history::of(&h[0]) {
        Ok(Some((project, found))) => Answer::json(
            status("ok"),
            &json!({
                "projectId": project.id,
                "name": project.name,
                "indexPath": found.index_path,
                "entries": found.entries.iter().map(entry_json).collect::<Vec<_>>(),
                "summaries": found.summaries.iter().map(summary_json).collect::<Vec<_>>(),
                "condensed": found.condensed,
                "subjects": found.subjects.iter().map(|(name, text)| json!({ "name": name, "text": text })).collect::<Vec<_>>(),
                "usage": overview_json(&found.usage),
            }),
        ),
        Ok(None) => Answer::not_found(),
        Err(e) => internal("reading a history", &e),
    })
}
