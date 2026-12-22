//! Who could work on what in a waiting plan: which items can go at the same time, how the items of
//! earlier shifts went with each model, and what an agent suggested for each item. A suggestion is
//! kept beside the plan, in the person's own app folder, and reaches the plan only when it is taken.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Map, Value};

use nightshift_domain::assignment_places::{words, Written};
use nightshift_domain::fits::OPEN_ITEM;
use nightshift_domain::plan_records::{HostSeat, Plan, PlanItem};
use nightshift_domain::punch::ItemState;
use nightshift_domain::review::Verdict;
use nightshift_domain::shift_estimate::{median, MIN_READINGS};
use nightshift_domain::side_by_side::{self, SideBySide};
use nightshift_domain::worker_seats::Seat;
use nightshift_domain::{plan_edit, session_spend, team};
use nightshift_infra::app_store::AppStore;
use nightshift_infra::hosts;

use super::council::{NsPlans, PlanFiles};
use super::plan_edits::{self, revision, Edited};
use super::plans::{self, PlansError};
use super::records::{in_folder, layout, RecordError};
use super::{history, settings, shifts};

/// What an agent suggested for one item, with the item's text as it read then: a suggestion made
/// for other words is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Suggestion {
    item: String,
    /// `None` when there was not enough to tell.
    seat: Option<Seat>,
    why: String,
    files: Vec<String>,
    revision: String,
}

impl Suggestion {
    fn to_json(&self) -> Value {
        json!({
            "item": self.item,
            "seat": self.seat.as_ref().map(team::seat_json),
            "why": self.why,
            "files": self.files,
            "revision": self.revision,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            item: v["item"].as_str()?.to_owned(),
            seat: if v["seat"].is_null() {
                None
            } else {
                Some(team::seat_of(&v["seat"]).ok()?)
            },
            why: v["why"].as_str()?.to_owned(),
            files: v["files"]
                .as_array()?
                .iter()
                .filter_map(|f| f.as_str().map(str::to_owned))
                .collect(),
            revision: v["revision"].as_str()?.to_owned(),
        })
    }
}

/// How the items one model built went on this project.
#[derive(Debug, Clone, Default)]
struct Went {
    done: u64,
    /// Given up: closed without being done.
    stopped: u64,
    /// Sent back by a reviewer or the person at least once.
    sent_back: u64,
    seconds: Vec<i128>,
}

/// The agent and model that worked longest on an item, with the time they took, from its sessions.
fn built_by(lines: &[String]) -> Option<(String, String, u64)> {
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut spent: BTreeMap<(String, String), u64> = BTreeMap::new();
    for session in session_spend::dedupe(&refs) {
        // A session whose agent named no model says nothing about one.
        let model = session.model.filter(|m| m != session_spend::UNNAMED);
        if let (Some(host), Some(model)) = (session.host, model) {
            *spent.entry((host, model)).or_default() += session.working_seconds.unwrap_or(0);
        }
    }
    spent
        .into_iter()
        .max_by_key(|(_, seconds)| *seconds)
        .map(|((host, model), seconds)| (host, model, seconds))
}

/// How every closed item of the project's shifts went, by the agent and model that built it.
fn went(project: &Path) -> Result<BTreeMap<(String, String), Went>, RecordError> {
    let table = layout()?;
    let mut out: BTreeMap<(String, String), Went> = BTreeMap::new();
    for shift in shifts::all(project)?
        .iter()
        .filter(|r| r.parent_id.is_none())
    {
        let reviews = shifts::reviews(shift)?;
        let receipts = in_folder(&table, &shift.dir, "receipts")?;
        let ledgers = in_folder(&table, &shift.dir, "item-sessions")?;
        for item in shift.items.iter().filter(|i| i.state != ItemState::Open) {
            let Some(receipt) = &item.receipt_id else {
                continue;
            };
            let lines = history::receipt_lines(&receipts, &ledgers, &format!("{receipt}.md"));
            let Some((host, model, seconds)) = built_by(&lines) else {
                continue;
            };
            let mine = out.entry((host, model)).or_default();
            if item.state == ItemState::Ticked {
                mine.done += 1;
            } else {
                mine.stopped += 1;
            }
            if reviews.iter().any(|r| {
                r.item_id == item.id
                    && r.review
                        .verdicts
                        .iter()
                        .any(|v| matches!(v, Verdict::SentBack { .. }))
            }) {
                mine.sent_back += 1;
            }
            if seconds > 0 {
                mine.seconds.push(i128::from(seconds));
            }
        }
    }
    Ok(out)
}

fn history_json(project: &Path) -> Value {
    let found = went(project).unwrap_or_else(|e| {
        eprintln!(
            "ns ui: how earlier items went in {} could not be read: {e:?}",
            project.display()
        );
        BTreeMap::new()
    });
    let mut all: Vec<_> = found.into_iter().collect();
    all.sort_by_key(|(_, w)| std::cmp::Reverse(w.done + w.stopped));
    all.into_iter()
        .map(|((host, model), w)| {
            let items = w.done + w.stopped;
            json!({
                "seat": { "host": host, "model": model },
                "items": items,
                "done": w.done,
                "sentBack": w.sent_back,
                "seconds": (!w.seconds.is_empty()).then(|| i64::try_from(median(w.seconds)).unwrap_or(i64::MAX)),
                "enough": items >= MIN_READINGS as u64,
            })
        })
        .collect()
}

fn store() -> Result<AppStore, PlansError> {
    settings::folder()
        .and_then(|dir| AppStore::open(&dir))
        .map_err(PlansError::Unreadable)
}

/// What a plan's suggestions are kept by: its identity, which it keeps through every name.
fn store_key(project: &Path, project_id: &str, key: &str) -> Result<String, PlansError> {
    let plan = NsPlans
        .identity(project, key)
        .map_err(PlansError::Unreadable)?
        .ok_or(PlansError::NotFound)?;
    Ok(format!("{project_id}/{plan}"))
}

/// What is suggested for the plan's items as they read now.
fn suggested(
    project: &Path,
    project_id: &str,
    key: &str,
    text: &str,
) -> Result<Vec<Suggestion>, PlansError> {
    let id = store_key(project, project_id, key)?;
    let mut rows: BTreeMap<String, String> = store()?
        .plan_suggestions()
        .map_err(PlansError::Unreadable)?
        .into_iter()
        .collect();
    // An earlier release kept them by the plan's folder, which may have another name since.
    let site = plans::site(project)?;
    let left = nightshift_infra::plans::exact(&site, key).and_then(|w| w.identity(&site));
    let folders = left.map_or_default(|i| i.folders);
    let kept = std::iter::once(id.clone())
        .chain(
            std::iter::once(key)
                .chain(folders.iter().map(String::as_str))
                .map(|folder| format!("{project_id}/{folder}")),
        )
        .find_map(|row| rows.remove(&row));
    let Some(record) = kept else {
        return Ok(Vec::new());
    };
    let all: Value = serde_json::from_str(&record)
        .map_err(|e| PlansError::Unreadable(format!("the suggestions for {id}: {e}")))?;
    Ok(all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Suggestion::from_json)
        .filter(|s| {
            plan_edit::item_written(text, &s.item).is_some_and(|now| revision(&now) == s.revision)
        })
        .collect())
}

fn keep(project: &Path, project_id: &str, key: &str, all: &[Suggestion]) -> Result<(), PlansError> {
    let record: Value = all.iter().map(Suggestion::to_json).collect();
    store()?
        .put_plan_suggestions(&store_key(project, project_id, key)?, &record.to_string())
        .map_err(PlansError::Unreadable)
}

fn order_json(order: &SideBySide) -> Value {
    json!({
        "items": order.items.iter().map(|i| json!({
            "number": i.number,
            "waitsFor": i.waits_for,
            "files": i.files,
            "shares": i.shares.iter().map(|(with, files)| json!({ "with": with, "files": files })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "together": order.together,
        "inTurn": order.in_turn,
        "waiting": order.waiting,
        "unclear": order.unclear,
    })
}

/// Who could work on what in the plan `key`, as the app's contract shapes it.
///
/// # Errors
/// No such plan, or its records cannot be read.
pub fn of(project: &Path, project_id: &str, key: &str) -> Result<Value, PlansError> {
    let plan = plans::plan(project, key)?;
    let text = NsPlans
        .read(project, key)
        .map_err(PlansError::Unreadable)?
        .text;
    let suggestions = suggested(project, project_id, key, &text)?;
    let guessed: BTreeMap<String, Vec<String>> = suggestions
        .iter()
        .map(|s| (s.item.clone(), s.files.clone()))
        .collect();
    let number = |id: &str| {
        plan.items
            .iter()
            .find(|i| i.id.as_deref() == Some(id))
            .map(|i| i.number)
    };
    Ok(json!({
        "order": order_json(&side_by_side::of(&plan.items, &guessed)),
        "history": history_json(project),
        "suggestions": suggestions.iter().map(|s| json!({
            "item": s.item,
            "number": number(&s.item),
            "seat": s.seat.as_ref().map(team::seat_json),
            "why": s.why,
            "files": s.files,
        })).collect::<Vec<_>>(),
        "asksFirst": hosts::names().into_iter().filter_map(|host| {
            let file = nightshift_infra::host_adapter::for_host(host)?.asks_first(project)?;
            Some(json!({ "host": host, "file": file.display().to_string() }))
        }).collect::<Vec<_>>(),
    }))
}

fn refused(why: impl Into<String>) -> PlansError {
    PlansError::Refused(Some(why.into()))
}

/// One suggestion of the request, for an open item of the plan.
fn read(v: &Value, items: &[PlanItem], text: &str) -> Result<Suggestion, PlansError> {
    let f = plans::object(v, &["item", "seat", "why", "files"])?;
    let said = f.get("item").map_or_default(|item| {
        item.as_str()
            .map_or_else(|| item.to_string(), str::to_owned)
    });
    let open = || items.iter().filter(|i| i.state == ItemState::Open);
    let item = open()
        .find(|i| i.id.as_ref() == Some(&said) || i.number.to_string() == said)
        .and_then(|i| i.id.clone())
        .ok_or_else(|| refused(OPEN_ITEM.refusal(&said, open())))?;
    let why = f
        .get("why")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .ok_or_else(|| refused("each suggestion says why, in a line the person reads"))?
        .to_owned();
    let seat = match f.get("seat") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let seat = team::seat_of(v).map_err(refused)?;
            match &seat {
                Seat::Host { host, .. } if hosts::known(host) => Some(seat),
                _ => {
                    return Err(refused(
                        "the suggestion names an agent Nightshift does not know",
                    ))
                }
            }
        }
    };
    let files = match f.get("files") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(all)) => all
            .iter()
            .map(|p| {
                p.as_str()
                    .filter(|p| side_by_side::is_path(p))
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        refused("each file is a path in the project, such as src/app.ts or docs/")
                    })
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(PlansError::Invalid),
    };
    let now = plan_edit::item_written(text, &item).unwrap_or_default();
    Ok(Suggestion {
        item,
        seat,
        why,
        files,
        revision: revision(&now),
    })
}

/// Writes one taken suggestion on its item: who builds it, and the files it touches.
fn take(project: &Path, key: &str, s: &Suggestion) -> Result<(), PlansError> {
    if let Some(seat) = &s.seat {
        // The suggestion is about the agent alone: the character and the skills stay.
        let plan = plans::plan(project, key)?;
        let now = plan.items.iter().find(|i| i.id.as_ref() == Some(&s.item));
        let mut said = now
            .and_then(|i| words(&Written::by_item(i).builder))
            .unwrap_or_default();
        said.seat = HostSeat::of(seat.clone());
        plans::assign(project, key, &s.item, &json!({ "builder": said.to_json() }))?;
    }
    touches(project, key, s)
}

/// Adds the files a suggestion names to those its item says it touches.
fn touches(project: &Path, key: &str, s: &Suggestion) -> Result<(), PlansError> {
    if s.files.is_empty() {
        return Ok(());
    }
    let plan = plans::plan(project, key)?;
    let mut files = plan
        .items
        .iter()
        .find(|i| i.id.as_ref() == Some(&s.item))
        .map_or_default(side_by_side::files);
    files.extend(s.files.iter().cloned());
    let mut seen = BTreeSet::new();
    files.retain(|f| seen.insert(f.clone()));
    plan_edits::edit(
        project,
        key,
        &json!({ "op": "touches", "item": s.item, "files": files }),
    )
    .map(|_| ())
}

/// Writes who works an item as the person chose it, with the files a suggestion for it named: they
/// hold whoever builds it, and say what can run at the same time.
///
/// # Errors
/// No such plan or item, the request is not one, or a record cannot be written.
pub fn assign(
    project: &Path,
    project_id: &str,
    key: &str,
    item: &str,
    body: &Value,
) -> Result<Plan, PlansError> {
    with_suggested_files(project, project_id, key, Some(item), || {
        plans::assign(project, key, item, body)
    })
}

/// Makes the edit `body` names, as [`plan_edits::edit`], with the files a suggestion named for the
/// item whose agents it changes.
///
/// # Errors
/// As [`plan_edits::edit`].
pub fn edit(
    project: &Path,
    project_id: &str,
    key: &str,
    body: &Value,
) -> Result<Edited, PlansError> {
    let is = |name: &str, word: &str| body[name].as_str() == Some(word);
    let builder = super::contract::value("PLAN_PLACES", "builder");
    let item = body["item"]
        .as_str()
        .filter(|_| is("op", "agent") && is("at", builder));
    let mut made = None;
    let plan = with_suggested_files(project, project_id, key, item, || {
        let edited = plan_edits::edit(project, key, body)?;
        made = edited.item;
        Ok(edited.plan)
    })?;
    Ok(Edited { plan, item: made })
}

/// What `work` made of the plan, then with the files a suggestion for `item` named, when there is
/// one.
fn with_suggested_files(
    project: &Path,
    project_id: &str,
    key: &str,
    item: Option<&str>,
    work: impl FnOnce() -> Result<Plan, PlansError>,
) -> Result<Plan, PlansError> {
    let suggestion = match item {
        None => None,
        Some(item) => {
            let text = NsPlans
                .read(project, key)
                .map_err(PlansError::Unreadable)?
                .text;
            suggested(project, project_id, key, &text)?
                .into_iter()
                .find(|s| s.item == item && !s.files.is_empty())
        }
    };
    let made = work()?;
    let Some(suggestion) = suggestion else {
        return Ok(made);
    };
    touches(project, key, &suggestion)?;
    plans::plan(project, key)
}

/// Keeps suggestions for the plan's items, takes some into the plan, or lets some go, and says who
/// could work on what then.
///
/// # Errors
/// No such plan or item, the request is not one, or a record cannot be written.
pub fn change(
    project: &Path,
    project_id: &str,
    key: &str,
    body: &Value,
) -> Result<Value, PlansError> {
    let f: &Map<String, Value> = plans::object(body, &["op", "items"])?;
    // A suggestion is for an item by its id, which an item still without one gets here as Start gives it.
    let plan = plans::assign_ids(project, key)?;
    let text = NsPlans
        .read(project, key)
        .map_err(PlansError::Unreadable)?
        .text;
    let mut kept = suggested(project, project_id, key, &text)?;
    match f.get("op").and_then(Value::as_str) {
        Some("suggest") => {
            let new = f
                .get("items")
                .and_then(Value::as_array)
                .ok_or(PlansError::Invalid)?
                .iter()
                .map(|v| read(v, &plan.items, &text))
                .collect::<Result<Vec<_>, _>>()?;
            kept.retain(|s| new.iter().all(|n| n.item != s.item));
            kept.extend(new);
        }
        Some(op @ ("accept" | "ignore")) => {
            let named: Option<Vec<&str>> = match f.get("items") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_array()
                        .and_then(|all| all.iter().map(Value::as_str).collect())
                        .ok_or(PlansError::Invalid)?,
                ),
            };
            let (chosen, rest): (Vec<_>, Vec<_>) = kept
                .into_iter()
                .partition(|s| named.as_ref().is_none_or(|n| n.contains(&s.item.as_str())));
            if op == "accept" {
                for s in &chosen {
                    take(project, key, s)?;
                }
            }
            kept = rest;
        }
        _ => return Err(PlansError::Invalid),
    }
    keep(project, project_id, key, &kept)?;
    of(project, project_id, key)
}

#[cfg(test)]
mod tests {
    use super::built_by;

    #[test]
    fn an_item_is_its_longest_workers_not_the_one_who_merged_it() {
        let lines = [
            "s1 100 700 600 10 5 stopped host=cursor/grok-4.7".to_owned(),
            "s2 700 760 60 10 5 ticked host=claude/opus".to_owned(),
            "s2 760 1960 1200 - - switched-away host=cursor/-".to_owned(),
        ];
        assert_eq!(
            built_by(&lines),
            Some(("cursor".to_owned(), "grok-4.7".to_owned(), 600))
        );
        assert_eq!(built_by(&[]), None);
    }
}
