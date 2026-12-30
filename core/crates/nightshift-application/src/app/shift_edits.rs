//! One edit to the items of a shift that runs or is paused: the same add, change, move and remove
//! a waiting plan takes, written on the list as it is now. A done item keeps its record.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use nightshift_domain::agent_line;
use nightshift_domain::list_note::WentTo;
use nightshift_domain::plan::{split_items, Split};
use nightshift_domain::plan_edit::{self, Edit};
use nightshift_domain::plan_records::{self, Plan};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::shift_records::ShiftState;

use super::plan_edits::{self, catalog_parts, needed, parts, place, refusal, text};
use super::plans::{self, PlansError};
use super::shift_actions::{self, StopOrder};
use super::shifts::{self, Role, Shift};
use crate::crew::agents;
use crate::project::site::Site;
use crate::shift::leaving;
use crate::shift::list_history;
use crate::system::lock::SHORT_WAIT;

/// Makes the edit `body` names on the items of the shift `shift_id`, as `who` made it.
///
/// # Errors
/// No such shift or item, the request is not one, the item is done, an agent works it and
/// `takeOff` is not set, the part changed since the revision it names, or the list cannot be
/// written.
pub fn edit(
    project: &Path,
    shift_id: &str,
    body: &Value,
    who: &str,
) -> Result<Option<String>, PlansError> {
    let f = plans::object(
        body,
        &[
            "op", "item", "title", "what", "verify", "evidence", "shows", "commit", "touches",
            "budget", "limits", "receipt", "priority", "place", "revision", "takeOff",
        ],
    )?;
    let (shift, agents) = live(project, shift_id)?;
    let site = site_of(project, &shift)?;
    let file = list_file(project, &shift)?;
    let op = needed(f, "op")?;
    let taking = op == "remove" || op == "move";
    let take = flag(f, "takeOff");
    let mut coordinator = false;
    let mut taken_id = None;
    if taking {
        let held = site.hold(SHORT_WAIT).ok_or(PlansError::Refused(None))?;
        assign_ids(&site, &file)?;
        let now = read_list(&file)?;
        let plan = plan_records::plan(&shift.live_name, &now, None);
        let (edit, part) = asked(project, f, &plan, &now)?;
        if let Some(id) = item_of(&edit) {
            ready(&plan, &id)?;
            unchanged(text(f, "revision")?, part)?;
            check_holders(project, &shift, &agents, &id, take)?;
            coordinator = holds_coordinator(project, &shift, &agents, &id);
            taken_id = Some(id.clone());
            drop(held);
            take_off(project, &shift, &agents, &id, take)?;
        } else {
            return Err(PlansError::Invalid);
        }
    }
    let _held = site.hold(SHORT_WAIT).ok_or(PlansError::Refused(None))?;
    assign_ids(&site, &file)?;
    let now = read_list(&file)?;
    let plan = plan_records::plan(&shift.live_name, &now, None);
    let (edit, part) = asked(project, f, &plan, &now)?;
    if let Some(id) = item_of(&edit) {
        if !matches!(edit, Edit::Add { .. }) {
            ready(&plan, &id)?;
        }
    }
    unchanged(text(f, "revision")?, part)?;
    let next = plan_edit::apply(&now, &edit).map_err(refusal)?;
    if next != now {
        crate::shift::punch_file::change(&file, &now, &next)
            .map_err(|e| PlansError::NotSaved(format!("{}: {e}", file.display())))?;
        list_history::note_as(&site, who, &[]).map_err(PlansError::NotSaved)?;
        if take && coordinator {
            if let Some(id) = taken_id {
                crate::host::pulse::taken::keep(&site, &id, op == "remove");
            }
        }
    }
    Ok(item_of(&edit))
}

/// Moves one item of the shift to a draft, a waiting plan, or a new plan.
///
/// # Errors
/// As [`edit`], or the destination refused the item.
pub fn send(
    project: &Path,
    shift_id: &str,
    body: &Value,
    _who: &str,
) -> Result<WentTo, PlansError> {
    let f = plans::object(body, &["item", "to", "draft", "newPlan", "takeOff"])?;
    let (shift, agents) = live(project, shift_id)?;
    let site = site_of(project, &shift)?;
    let file = list_file(project, &shift)?;
    let take = flag(f, "takeOff");
    let dest = destination(f)?;
    let held = site.hold(SHORT_WAIT).ok_or(PlansError::Refused(None))?;
    let now = read_list(&file)?;
    let plan = plan_records::plan(&shift.live_name, &now, None);
    let id = plan_edits::item(f, &plan)?;
    ready(&plan, &id)?;
    dest_open(project, &shift, &dest, &id, &now)?;
    check_holders(project, &shift, &agents, &id, take)?;
    let coordinator = holds_coordinator(project, &shift, &agents, &id);
    drop(held);
    take_off(project, &shift, &agents, &id, take)?;
    let mut args = vec![
        "plan-item".to_owned(),
        "--project".to_owned(),
        project.to_string_lossy().into_owned(),
        id.clone(),
        "--from".to_owned(),
        shift.live_name.clone(),
    ];
    match &dest {
        Dest::Draft => args.push("--draft".to_owned()),
        Dest::Plan(name) => {
            args.push("--to".to_owned());
            args.push(name.clone());
        }
    }
    if take {
        args.push("--take-off".to_owned());
    }
    super::verbs::run_accepted_on(&shift.live_name, project, &args, |c| c == 0)?;
    if take && coordinator {
        crate::host::pulse::taken::keep(&site, &id, false);
    }
    match dest {
        Dest::Draft => Ok(WentTo {
            kind: "draft".to_owned(),
            id: id.clone(),
            name: plan
                .items
                .iter()
                .find(|i| i.id.as_deref() == Some(id.as_str()))
                .map(|i| i.title.clone())
                .unwrap_or(id),
        }),
        Dest::Plan(name) => {
            let key = crate::planning::plans::find(&site, &name)
                .map(|w| w.key)
                .unwrap_or(name.clone());
            Ok(WentTo {
                kind: "plan".to_owned(),
                id: key,
                name,
            })
        }
    }
}

enum Dest {
    Draft,
    Plan(String),
}

/// Refuse a destination that would refuse the item after its holders have been taken off.
fn dest_open(
    project: &Path,
    shift: &Shift,
    dest: &Dest,
    id: &str,
    now: &str,
) -> Result<(), PlansError> {
    let Dest::Plan(name) = dest else {
        return Ok(());
    };
    if name == &shift.live_name || name == &shift.title {
        return Err(PlansError::Refused(Some(
            "This shift has started. Move the item onto a waiting plan.".to_owned(),
        )));
    }
    let site = plans::site(project)?;
    let Some(waiting) = crate::planning::plans::find(&site, name) else {
        return Ok(());
    };
    let file = waiting.list(&site);
    let text = crate::shift::punch_file::read(&file)
        .map_err(|e| PlansError::Unreadable(format!("{}: {e}", file.display())))?;
    let there = split_items(&text, Split::One(id));
    let block = split_items(now, Split::One(id));
    if !there.is_empty() && there != block {
        return Err(PlansError::Refused(Some(format!(
            "{} already has item {id}",
            waiting.key
        ))));
    }
    Ok(())
}

fn destination(f: &Map<String, Value>) -> Result<Dest, PlansError> {
    if flag(f, "draft") {
        return Ok(Dest::Draft);
    }
    if let Some(name) = text(f, "newPlan")?.filter(|n| !n.trim().is_empty()) {
        return Ok(Dest::Plan(name));
    }
    text(f, "to")?
        .filter(|n| !n.trim().is_empty())
        .map(Dest::Plan)
        .ok_or(PlansError::Invalid)
}

fn live(project: &Path, shift_id: &str) -> Result<(Shift, Vec<Shift>), PlansError> {
    let (shift, agents) = shifts::one(project, shift_id)?;
    if shift.archive.is_some() || shift.role != Role::Shift {
        return Err(PlansError::NotFound);
    }
    match shift.standing() {
        ShiftState::Armed | ShiftState::Stopped => Ok((shift, agents)),
        _ => Err(PlansError::Refused(Some(
            "This shift has ended. Its items stay as they are.".to_owned(),
        ))),
    }
}

fn site_of(project: &Path, shift: &Shift) -> Result<Site, PlansError> {
    Site::open(project, Some(shift.live_name.clone()))
        .map_err(|e| PlansError::Unreadable(format!("the layout table: {e:?}")))
}

fn list_file(project: &Path, shift: &Shift) -> Result<PathBuf, PlansError> {
    let rel = shift.punch_list.as_ref().ok_or(PlansError::NotFound)?;
    Ok(project.join(rel))
}

fn read_list(file: &Path) -> Result<String, PlansError> {
    crate::shift::punch_file::read(file)
        .map_err(|e| PlansError::Unreadable(format!("{}: {e}", file.display())))
}

fn assign_ids(site: &Site, file: &Path) -> Result<(), PlansError> {
    let markdown = read_list(file)?;
    let need = punch::items_without_id(&markdown);
    if need == 0 {
        return Ok(());
    }
    let mut taken = punch::item_ids(&markdown);
    let mut fresh = Vec::with_capacity(need);
    for _ in 0..need {
        let id = crate::record::ids::fresh(site, &taken).ok_or(PlansError::Refused(None))?;
        taken.push(id.clone());
        fresh.push(id);
    }
    let next = punch::assign_ids(&markdown, &fresh);
    crate::shift::punch_file::change(file, &markdown, &next)
        .map_err(|e| PlansError::NotSaved(format!("{}: {e}", file.display())))
}

fn asked(
    project: &Path,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
) -> Result<(Edit, Option<String>), PlansError> {
    let written = |id: &str| plan_edit::item_written(now, id);
    Ok(match needed(f, "op")?.as_str() {
        "add" => {
            let site = plans::site(project)?;
            let id = crate::record::ids::fresh(&site, &punch::item_ids(now))
                .ok_or(PlansError::Refused(None))?;
            (
                Edit::Add {
                    id,
                    title: needed(f, "title")?,
                    parts: catalog_parts(project, parts(f)?, None)?,
                    place: place(f)?,
                },
                None,
            )
        }
        "change" => {
            let id = plan_edits::item(f, plan)?;
            let part = written(&id);
            let had = plan.items.iter().find(|i| i.id.as_ref() == Some(&id));
            (
                Edit::Change {
                    id,
                    title: text(f, "title")?,
                    parts: catalog_parts(project, parts(f)?, had)?,
                },
                part,
            )
        }
        "move" => (
            Edit::Move {
                id: plan_edits::item(f, plan)?,
                place: place(f)?.ok_or(PlansError::Invalid)?,
            },
            None,
        ),
        "remove" => {
            let id = plan_edits::item(f, plan)?;
            let part = written(&id);
            (Edit::Remove { id }, part)
        }
        _ => return Err(PlansError::Invalid),
    })
}

fn item_of(edit: &Edit) -> Option<String> {
    match edit {
        Edit::Add { id, .. }
        | Edit::Change { id, .. }
        | Edit::Move { id, .. }
        | Edit::Remove { id } => Some(id.clone()),
        _ => None,
    }
}

fn ready(plan: &Plan, id: &str) -> Result<(), PlansError> {
    let Some(item) = plan.items.iter().find(|i| i.id.as_deref() == Some(id)) else {
        return Err(PlansError::NotFound);
    };
    if item.state != ItemState::Open {
        return Err(PlansError::Refused(Some(
            "A done item keeps its record. It is not edited, moved or deleted.".to_owned(),
        )));
    }
    let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
    if nightshift_domain::item_closing::in_body(&body).is_some() {
        return Err(PlansError::Refused(Some(
            "A done item keeps its record. It is not edited, moved or deleted.".to_owned(),
        )));
    }
    Ok(())
}

/// Refuse when someone works `item` and `take_off` is not set.
///
/// # Errors
/// Someone works it, named in the refusal.
pub fn check_holders(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    item: &str,
    take_off: bool,
) -> Result<(), PlansError> {
    let who = holders(project, shift, agents, item);
    if who.is_empty() || take_off {
        return Ok(());
    }
    Err(PlansError::Refused(Some(format!(
        "{} works on this item. Confirm to take them off, then change the list.",
        who.join(", ")
    ))))
}

/// Take whoever works `item` off it. Agents are stopped and waited for; the Coordinator is not
/// stopped.
///
/// # Errors
/// Someone works the item and `take_off` is not set, a stop refused, or an agent did not leave.
pub fn take_off(
    project: &Path,
    shift: &Shift,
    agents: &[Shift],
    item: &str,
    take_off: bool,
) -> Result<(), PlansError> {
    check_holders(project, shift, agents, item, take_off)?;
    let who = holders(project, shift, agents, item);
    if who.is_empty() {
        return Ok(());
    }
    let site = site_of(project, shift)?;
    for agent in agents.iter().filter(|a| a.item_id.as_deref() == Some(item)) {
        if !agents::running(&site, &agent.live_name) {
            continue;
        }
        shift_actions::stop(
            project,
            &agent.live_name,
            &StopOrder {
                reason: Some("taken off by the owner".to_owned()),
                now: false,
            },
        )?;
        leaving::wait_until_left(&site, &agent.live_name)
            .map_err(|why| PlansError::Refused(Some(why)))?;
    }
    Ok(())
}

fn holds_coordinator(project: &Path, shift: &Shift, agents: &[Shift], item: &str) -> bool {
    holders(project, shift, agents, item)
        .iter()
        .any(|w| w == "the Coordinator")
}

/// Who works `item` of `shift` now: a running agent of that item, else the Coordinator when the
/// item is in hand.
#[must_use]
pub fn holders(project: &Path, shift: &Shift, agents: &[Shift], item: &str) -> Vec<String> {
    let site = site_of(project, shift).ok();
    let mut who = Vec::new();
    let held_by_agent = agents.iter().any(|a| {
        a.item_id.as_deref() == Some(item)
            && site
                .as_ref()
                .is_some_and(|site| agents::running(site, &a.live_name))
    });
    if shift.in_hand.iter().any(|i| i == item) && !held_by_agent {
        who.push("the Coordinator".to_owned());
    }
    for agent in agents.iter().filter(|a| a.item_id.as_deref() == Some(item)) {
        let running = site
            .as_ref()
            .is_some_and(|site| agents::running(site, &agent.live_name));
        if running {
            who.push(agent_line::words(&agent.live_name));
        }
    }
    who
}

fn flag(f: &Map<String, Value>, name: &str) -> bool {
    f.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn unchanged(read_at: Option<String>, part: Option<String>) -> Result<(), PlansError> {
    let now = part.as_deref().map_or_default(plan_edits::revision);
    match read_at {
        Some(read_at) if read_at != now => Err(PlansError::Changed(part.unwrap_or_default())),
        _ => Ok(()),
    }
}

/// The parts the plan item template of the shift `folder` lists that the item form writes on
/// lines of their own.
#[must_use]
pub fn item_fields(project: &Path, folder: &Path) -> Vec<&'static str> {
    let Ok(site) = Site::open(project, None) else {
        return Vec::new();
    };
    let Some(file) = crate::planning::plan_choice::shift_item_template_file(&site, folder)
        .ok()
        .flatten()
    else {
        return Vec::new();
    };
    crate::system::fs::read_to_string(&file)
        .map_or_default(|text| plan_edit::template_fields(&text))
}

/// Record a later reading of the shift `name` as made by hand, when the list moved; whether it did.
///
/// # Errors
/// The list could not be noted.
pub fn note_shift(project: &Path, name: &str) -> Result<bool, String> {
    let site = Site::open(project, Some(name.to_owned()))
        .map_err(|e| format!("the layout table: {e:?}"))?;
    list_history::note(&site)
}

/// Who the app records for a change of the shift `name`.
#[must_use]
pub fn who_of(project: &Path, name: &str) -> String {
    Site::open(project, Some(name.to_owned())).map_or_else(
        |_| nightshift_domain::list_note::HAND.to_owned(),
        |site| list_history::who_writes(&site),
    )
}
