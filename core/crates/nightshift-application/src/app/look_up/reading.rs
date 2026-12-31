//! One record read whole, by the link an answer gave to it.

use std::path::Path;

use nightshift_domain::find::Kind;
use nightshift_domain::item_closing::Closing;
use serde_json::{json, Map, Value};

use super::answers::{
    carried_json, clipped, computer_use_json, decision_json, draft_json, finding_json, plain,
    project_use_json, shift_json, unreadable,
};
use super::{decisions_of, given};
use crate::app::contract::text;
use crate::app::projects::Summary;
use crate::app::{computer_use, drafts, find, findings, overview, plans, records, shifts};

/// What a link of the app names: its project, then a shift or a plan of it, and what it highlights.
struct Named<'a> {
    project: String,
    page: Option<(&'a str, String)>,
    highlight: Option<(String, String)>,
}

fn decoded(part: &str) -> String {
    nightshift_domain::url_text::percent_decoded(part).unwrap_or_else(|| part.to_owned())
}

fn named(link: &str) -> Option<Named<'_>> {
    let (path, query) = link.split_once('?').unwrap_or((link, ""));
    let mut parts = path.strip_prefix(find::PROJECT_PAGE)?.split('/');
    let project = decoded(parts.next()?);
    let page = parts
        .next()
        .zip(parts.next())
        .map(|(k, id)| (k, decoded(id)));
    let key = format!("{}=", text("HIGHLIGHT_PARAM"));
    let highlight = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&key))
        .map(decoded)
        .and_then(|v| {
            v.split_once(':')
                .map(|(k, id)| (k.to_owned(), id.to_owned()))
        });
    Some(Named {
        project,
        page,
        highlight,
    })
}

fn read_shift(
    project: &Summary,
    id: &str,
    highlight: Option<&(String, String)>,
) -> Result<Value, String> {
    let folder = Path::new(&project.path);
    let gone = |e| unreadable(project, "shift", e);
    let (shift, agents) = shifts::one(folder, id).map_err(gone)?;
    let receipt_of = |item: &str| {
        shift
            .items
            .iter()
            .find(|i| i.id == item)
            .and_then(|i| i.receipt_id.clone())
    };
    let receipt = highlight.and_then(|(kind, id)| match kind.as_str() {
        k if k == Kind::Receipt.key() => Some(id.clone()),
        k if k == Kind::Item.key() => receipt_of(id),
        _ => None,
    });
    if let Some(receipt) = receipt {
        let (_, markdown) = shifts::receipt(folder, id, &receipt).map_err(gone)?;
        return Ok(json!({ "receipt": clipped(&markdown) }));
    }
    let (checks, review) = shifts::undecided(folder)
        .and_then(|undecided| shifts::insight(folder, &shift, &agents, &undecided))
        .map_err(gone)?;
    let page = find::shift_path(&project.id, &shift.id);
    let mut out = shift_json(project, &shift);
    out["list"] = shift
        .items
        .iter()
        .map(|i| {
            json!({
                "number": i.number, "item": plain(&i.title), "state": i.state.as_str(),
                "closedAs": i.closing.map(Closing::words),
                "receipt": i.receipt_id.as_ref().map(|r| find::highlighted(&page, Kind::Receipt, r)),
            })
        })
        .collect();
    out["checks"] = checks
        .iter()
        .map(|c| json!({ "command": c.command, "result": c.result.key() }))
        .collect();
    // Of an archived shift, what it left open and where in the project that is now.
    out["movedToProject"] = shifts::carried(folder, &shift)
        .map_err(gone)?
        .iter()
        .map(|c| carried_json(project, &shift, c))
        .collect();
    let used = computer_use::of(folder, id).map_err(gone)?;
    out["computerUse"] = computer_use_json(&used);
    out["toLookAt"] = review
        .findings
        .iter()
        .map(|f| json!({ "kind": f.kind.key(), "title": plain(&f.title), "note": f.note }))
        .collect();
    Ok(out)
}

pub(super) fn read_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let link = given(args, "link").ok_or("link is the link of a result, as it was given")?;
    let named = named(link).ok_or_else(|| format!("{link} is no link to a project's record"))?;
    let project = projects
        .iter()
        .find(|p| p.id == named.project)
        .ok_or_else(|| format!("{link} is in no project this conversation reads"))?;
    let folder = Path::new(&project.path);
    match (&named.page, &named.highlight) {
        (Some((kind, id)), highlight) if find::SHIFTS_SEGMENT.trim_matches('/') == *kind => {
            read_shift(project, id, highlight.as_ref())
        }
        (Some((kind, key)), _) if find::PLANS_SEGMENT.trim_matches('/') == *kind => {
            let path = plans::plan_path(folder, key).map_err(|e| unreadable(project, "plan", e))?;
            let markdown = records::list_text(&folder.join(path))
                .map_err(|e| unreadable(project, "plan", e))?
                .ok_or_else(|| format!("{link} names a plan that is no longer waiting"))?;
            let lacks = crate::app::plan_edits::lacks_json(folder, &markdown)
                .map_err(|e| unreadable(project, "plan", e))?;
            Ok(
                json!({ "plan": clipped(&markdown), "planKey": key, "projectId": project.id, "lacks": lacks }),
            )
        }
        (None, Some((kind, id))) if kind == Kind::Decision.key() => {
            let all = decisions_of(project)?;
            let d = all
                .iter()
                .find(|d| d.id == *id)
                .ok_or_else(|| format!("{link} names no decision"))?;
            let mut out = decision_json(project, d);
            out["text"] = json!(clipped(&d.text));
            Ok(out)
        }
        (None, Some((kind, id))) if kind == Kind::Finding.key() => {
            let open = findings::open(folder).map_err(|e| unreadable(project, "snag logs", e))?;
            open.iter()
                .find(|f| f.found.finding.id == *id)
                .map(|f| finding_json(project, f))
                .ok_or_else(|| format!("{link} names a finding that is closed now"))
        }
        (None, Some((kind, id))) if kind == Kind::Draft.key() => {
            let found = drafts::one(folder, id).map_err(|e| unreadable(project, "draft", e))?;
            let mut out = draft_json(project, &found);
            out["text"] = json!(clipped(&found.draft.body));
            Ok(out)
        }
        (None, _) => {
            let used =
                computer_use::of_project(folder).map_err(|e| unreadable(project, "shifts", e))?;
            let mut out = overview::answer(std::slice::from_ref(project));
            out["computerUse"] = project_use_json(project, &used);
            Ok(out)
        }
        _ => Err(format!("{link} is a page the person reads in the app")),
    }
}
