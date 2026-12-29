//! Reading a project's records: the actions they hold and where each one points.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nightshift_domain::events::Kind as EventKind;
use nightshift_domain::layout::{LAYOUT_VERSION, STATE_FOLDER};
use nightshift_domain::url_text::percent_decoded;
use serde_json::Value;

use super::units::{inside, walk_with, Nested};
use crate::app::records::has_extension;
use crate::project::site::Site;

/// Every link between records under the state folder, every attributed action in its event
/// streams, and the items each item id is marked in.
#[derive(Default)]
pub(super) struct Records {
    /// `(from, to)`, both under the state folder; `from` an index when its name is one.
    pub(super) links: Vec<(String, String, bool)>,
    pub(super) actions: Vec<Action>,
    /// An item id to the records that mark it.
    pub(super) marks: BTreeMap<String, Vec<String>>,
}

/// One attributed action, as its event stream holds it.
#[derive(Debug, Clone)]
pub(super) struct Action {
    pub(super) stream: String,
    pub(super) id: String,
    pub(super) verb: String,
    pub(super) targets: Vec<String>,
    pub(super) signed: bool,
}

/// `rel`'s folder joined with `target`, climbing `..`; `None` when it climbs out of the state folder.
pub(super) fn resolve(from: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

pub(super) fn records(site: &Site, indexes: &BTreeSet<String>) -> Records {
    let ns = site.state().root();
    let events_folder = site
        .table()
        .path_at(LAYOUT_VERSION, "events")
        .and_then(|p| p.rsplit('/').next())
        .unwrap_or_default()
        .to_owned();
    let mark = regex::Regex::new(r"<!-- id: ([^ ]+) -->").expect("compiles");
    let mut out = Records::default();
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk_with(ns, ns, Nested::Skipped, &mut files, &mut links);
    let repo = site
        .layout()
        .relative("receipts-repo", "")
        .unwrap_or_default();
    for (rel, _, _) in files {
        if !repo.is_empty() && inside(&repo, &rel) {
            continue;
        }
        let name = rel.rsplit('/').next().unwrap_or_default();
        if has_extension(name, "md") {
            if let Ok(text) = fs::read_to_string(ns.join(&rel)) {
                let there = |to: &str| ns.join(to).is_named();
                let reading = (indexes.contains(name), &mark);
                read_record((&rel, &text), reading, &there, &mut out);
            }
        } else if has_extension(name, "jsonl")
            && rel.rsplit('/').nth(1) == Some(events_folder.as_str())
        {
            stream_actions(&ns.join(&rel), &rel, &mut out.actions);
        }
    }
    out
}

/// The links of the Markdown record at `rel` and the item ids it marks, into `out`; `index` says
/// whether its name is an index's. A link is read as a browser reads it, its escapes as what they
/// stand for, unless only the name as written is `there`.
fn read_record(
    (rel, text): (&str, &str),
    (index, mark): (bool, &regex::Regex),
    there: &dyn Fn(&str) -> bool,
    out: &mut Records,
) {
    for target in nightshift_domain::archive::relative_links(text) {
        let written = resolve(rel, target);
        let read = percent_decoded(target).and_then(|target| resolve(rel, &target));
        let as_written = written.as_deref().is_some_and(there);
        let to = read.filter(|to| !as_written || there(to)).or(written);
        out.links.extend(to.map(|to| (rel.to_owned(), to, index)));
    }
    for id in mark.captures_iter(text).filter_map(|c| c.get(1)) {
        out.marks
            .entry(id.as_str().to_owned())
            .or_default()
            .push(rel.to_owned());
    }
}

/// The attributed actions of one event stream: lines of kind `action` whose data holds a payload.
pub(super) fn stream_actions(path: &Path, rel: &str, out: &mut Vec<Action>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("kind").and_then(Value::as_str) != Some(EventKind::Action.word()) {
            continue;
        }
        let payload = &v["data"]["payload"];
        let text_of = |f: &str| {
            payload
                .get(f)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        out.push(Action {
            stream: rel.to_owned(),
            id: text_of("actionId"),
            verb: text_of("action"),
            targets: payload["targets"].as_array().map_or_default(|t| {
                t.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            }),
            signed: v["data"]["signature"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
        });
    }
}

/// The records under the state folder a target names; empty when it names none there.
pub(super) fn target_records(target: &str, records: &Records) -> Vec<String> {
    let Some((kind, id)) = target.split_once(':') else {
        return Vec::new();
    };
    match kind {
        "file" => id
            .strip_prefix(&format!("{STATE_FOLDER}/"))
            .map_or_default(|r| vec![r.to_owned()]),
        "item" => records.marks.get(id).cloned().unwrap_or_default(),
        _ => Vec::new(),
    }
}
