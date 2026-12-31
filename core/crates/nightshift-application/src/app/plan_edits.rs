//! One edit to a waiting plan, from its page or a conversation: made on the plan as it is now and
//! written only while it still is, so a change made in an editor or by another session stays. A
//! part that was read before such a change is refused with what it says now.

use std::path::Path;

use super::plans::site;
use serde_json::{json, Map, Value};

use crate::crew::cast;
use crate::planning::plan_choice;
use crate::planning::plan_warnings;
use crate::project::site::Site;
use crate::rules::rules_loader;
use nightshift_domain::agent_edit::{self, Line};
use nightshift_domain::ask::{Mode, OnTimeout};
use nightshift_domain::assignment_places::written_json;
use nightshift_domain::budget::{Budget, Limit};
use nightshift_domain::commit_policy::Commits;
use nightshift_domain::competition::{Candidates, Pace, Plan as Competition};
use nightshift_domain::competition_edit::Change as CompetitionChange;
use nightshift_domain::evidence::{self, Shows};
use nightshift_domain::fits::ITEM;
use nightshift_domain::judging::Strategy;
use nightshift_domain::own_parts;
use nightshift_domain::plan_edit::{self, Edit, Lack, Parts, Refused};
use nightshift_domain::plan_records::Plan;
use nightshift_domain::punch;
use nightshift_domain::shift_choices::{
    Checks, Choices, Questions, BUGS_RULE, COMMIT_RULE, DEFAULT_BUGS, DEFAULT_COMMIT, DEFAULT_PUSH,
    PUSH_RULE,
};
use nightshift_domain::team;
use nightshift_domain::worker_choice::name_ok;
use nightshift_domain::worker_seats::Role;

use super::council::{NsPlans, PlanFiles, PlanText, Written};
use super::plans::{self, PlansError};
use super::verbs;

/// The site of the waiting plan `key`, whose own rules name its helpers.
fn of_plan(project: &Path, key: &str) -> Result<Site, PlansError> {
    let site = site(project)?;
    let waiting = crate::planning::plans::named(&site, key).map_err(|_| PlansError::NotFound)?;
    Ok(site.for_waiting(&waiting.key, &waiting.dir))
}

/// How many times an edit is made again on a plan that moved on while it was written.
const TRIES: usize = 4;
/// The candidates of a competition that is asked for without a number.
const FIRST_CANDIDATES: usize = 2;

/// An edit's outcome: the plan as it stands, and the item it wrote.
#[derive(Debug, Clone)]
pub struct Edited {
    pub plan: Plan,
    pub item: Option<String>,
}

/// What a part of a plan is at, so a change made since it was read is seen.
#[must_use]
pub fn revision(part: &str) -> String {
    nightshift_domain::digest::sha256_hex(part.as_bytes())
}

fn read(project: &Path, key: &str) -> Result<PlanText, PlansError> {
    NsPlans.read(project, key).map_err(PlansError::Unreadable)
}

/// The text argument `name`; `None` when it is left out.
pub(crate) fn text(f: &Map<String, Value>, name: &str) -> Result<Option<String>, PlansError> {
    match f.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(PlansError::Invalid),
    }
}

pub(crate) fn needed(f: &Map<String, Value>, name: &str) -> Result<String, PlansError> {
    text(f, name)?
        .filter(|s| !s.trim().is_empty())
        .ok_or(PlansError::Invalid)
}

pub(crate) fn place(f: &Map<String, Value>) -> Result<Option<usize>, PlansError> {
    match f.get("place") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .map(Some)
            .ok_or(PlansError::Invalid),
    }
}

pub(crate) fn parts(f: &Map<String, Value>) -> Result<Parts, PlansError> {
    Ok(Parts {
        what: text(f, "what")?,
        verify: text(f, "verify")?,
        evidence: text(f, "evidence")?,
        shows: f
            .get("shows")
            .map(|v| said_or_off(v, shows_of))
            .transpose()?,
        commit: text(f, "commit")?,
        touches: text(f, "touches")?,
        budget: text(f, "budget")?,
        limits: f
            .get("limits")
            .map(|v| said_or_off(v, budget_of))
            .transpose()?,
        receipt: text(f, "receipt")?,
        priority: text(f, "priority")?,
    })
}

/// What a request says of a part that null takes off, as `read` reads it.
fn said_or_off<T>(
    v: &Value,
    read: impl Fn(&Value) -> Result<T, PlansError>,
) -> Result<Option<T>, PlansError> {
    (!v.is_null()).then(|| read(v)).transpose()
}

/// `shows` of a request: its kinds and words.
fn shows_of(v: &Value) -> Result<Shows, PlansError> {
    let said = plans::object(v, &["kinds", "words"])?;
    let kinds = said
        .get("kinds")
        .and_then(Value::as_array)
        .ok_or(PlansError::Invalid)?
        .iter()
        .map(|k| k.as_str().map(str::to_owned).ok_or(PlansError::Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let words = match said.get("words") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(PlansError::Invalid),
    };
    Ok(Shows { kinds, words })
}

/// `limits` of a request: the four numbers.
fn budget_of(v: &Value) -> Result<Budget, PlansError> {
    let said = plans::object(v, &["soft", "hard"])?;
    Ok(Budget {
        soft: limit_of(said.get("soft"))?,
        hard: limit_of(said.get("hard"))?,
    })
}

fn limit_of(v: Option<&Value>) -> Result<Limit, PlansError> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Ok(Limit::default());
    };
    let said = plans::object(v, &["seconds", "tokens"])?;
    Ok(Limit {
        seconds: count(said.get("seconds"))?,
        tokens: count(said.get("tokens"))?,
    })
}

/// A limit's seconds or tokens: null or left out for none, a whole number above zero otherwise.
fn count(v: Option<&Value>) -> Result<Option<u64>, PlansError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                if i < 0 {
                    return Err(PlansError::Refused(Some(
                        "A limit cannot be negative.".to_owned(),
                    )));
                }
                if i == 0 {
                    return Err(PlansError::Refused(Some(
                        "A limit of zero is no limit: leave it empty, or give a time or a token count above zero."
                            .to_owned(),
                    )));
                }
                return u64::try_from(i).map(Some).map_err(|_| PlansError::Invalid);
            }
            n.as_u64()
                .filter(|n| *n > 0)
                .map(Some)
                .ok_or(PlansError::Invalid)
        }
        Some(_) => Err(PlansError::Invalid),
    }
}

/// Catalog keys the parts name: a receipt, a priority, and evidence kinds the item does not already
/// name. A priority given by its name is written as its key.
pub(crate) fn catalog_parts(
    project: &Path,
    mut parts: Parts,
    had: Option<&nightshift_domain::plan_records::PlanItem>,
) -> Result<Parts, PlansError> {
    let site = site(project)?;
    if let Some(key) = parts
        .receipt
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        hold_key(&site, "receipts", key)?;
    }
    if let Some(said) = parts
        .priority
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        let labels =
            crate::rules::labels::Labels::of(Some(&site), crate::rules::labels::PRIORITIES);
        let Some(key) = labels.key_of(said) else {
            return Err(PlansError::Refused(Some(crate::rules::labels::none_named(
                crate::rules::labels::PRIORITIES,
                said,
                labels.offered(),
            ))));
        };
        parts.priority = Some(key.to_owned());
    }
    if let Some(Some(shows)) = &parts.shows {
        let already = had
            .and_then(|item| plan_edit::parts(&item.body).evidence)
            .map_or_default(|said| evidence::kinds(&said));
        for key in &shows.kinds {
            if already.iter().any(|k| k == key) {
                continue;
            }
            hold_key(&site, "evidence", key)?;
        }
    }
    Ok(parts)
}

/// That the catalog `name` holds `key`.
fn hold_key(site: &Site, name: &str, key: &str) -> Result<(), PlansError> {
    if crate::rules::catalog::entry_in_force(site, name, key).is_some() {
        return Ok(());
    }
    let root = super::plugin::found().map_err(PlansError::NoCopy)?.root;
    Err(PlansError::Refused(Some(crate::rules::catalog::no_entry(
        &root,
        Some(site),
        name,
        key,
    ))))
}

/// The id of the item the request names, by its id or by its place in the list.
pub(crate) fn item(f: &Map<String, Value>, plan: &Plan) -> Result<String, PlansError> {
    let (said, id) = match f.get("item") {
        Some(Value::String(id)) => (id.clone(), Some(id.clone())),
        Some(Value::Number(n)) => (
            n.to_string(),
            plan.items
                .iter()
                .find(|i| Some(i.number) == n.as_u64().and_then(|n| usize::try_from(n).ok()))
                .and_then(|i| i.id.clone()),
        ),
        _ => return Err(PlansError::Invalid),
    };
    id.filter(|id| plan.items.iter().any(|i| i.id.as_ref() == Some(id)))
        .ok_or_else(|| PlansError::Refused(Some(ITEM.refusal(&said, &plan.items))))
}

/// How the shift works, as the request says it: a choice left out or null stays as it is.
fn shift_choices(f: &Map<String, Value>) -> Result<Choices, PlansError> {
    let read = |v: &Value| (!v.is_null()).then(|| v.clone());
    let refused = |why: String| PlansError::Refused(Some(why));
    Ok(Choices {
        checks: f
            .get("checks")
            .and_then(read)
            .map(|v| Checks::from_json(&v))
            .transpose()
            .map_err(refused)?,
        questions: f
            .get("questions")
            .and_then(read)
            .map(|v| Questions::from_json(&v))
            .transpose()
            .map_err(refused)?,
        hours: match f.get("hours") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_u64().ok_or(PlansError::Invalid)?),
        },
        commit: switch(f, "commit")?,
        push: switch(f, "push")?,
        bugs: switch(f, "bugs")?,
    })
}

/// The switch `name` of a request: true or false, `None` when it is left out or null.
fn switch(f: &Map<String, Value>, name: &str) -> Result<Option<bool>, PlansError> {
    match f.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or(PlansError::Invalid),
    }
}

/// Keeps how the plan `key`'s shift works beside the plan, never in its text.
fn keep_shift(project: &Path, key: &str, choices: &Choices) -> Result<(), PlansError> {
    let site = site(project)?;
    let folder = crate::planning::plans::find(&site, key).ok_or(PlansError::NotFound)?;
    let text = read(project, key)?.text;
    plan_choice::keep_settings(&site, &folder.key, &text, choices, &[])
        .map_err(PlansError::Unreadable)
}

/// The judge, Coordinator and judging agents the request names; a part left out stays.
fn judge_named(f: &Map<String, Value>, to: &mut CompetitionChange) -> Result<(), PlansError> {
    let Some(v) = f.get("judge") else {
        return Ok(());
    };
    let j = plans::object(v, &["person", "coordinator", "agents"])?;
    let is = |key: &str| match j.get(key) {
        None => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or(PlansError::Invalid),
    };
    to.person = is("person")?;
    to.coordinator = is("coordinator")?;
    to.judges = match j.get("agents") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .ok_or(PlansError::Invalid)?
                .iter()
                .map(plans::assignment)
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    Ok(())
}

/// Which competition the request asks of an item: the candidates it names, over those there now, its
/// judge and its strategy; a part left out stays.
fn competition_edit(
    f: &Map<String, Value>,
    id: String,
    now: Option<&Competition>,
) -> Result<Edit, PlansError> {
    let count = match f.get("count") {
        None => None,
        Some(v) => Some(
            v.as_u64()
                .filter(|n| (1..=super::contract::number("CANDIDATES_MAX")).contains(n))
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(PlansError::Invalid)?,
        ),
    };
    if count == Some(1) {
        return Ok(Edit::NoCompetition { id });
    }
    let pace = match f.get("pace").map(Value::as_str) {
        None => None,
        Some(Some("together")) => Some(Pace::Together),
        Some(Some("sequential")) => Some(Pace::Sequential),
        Some(Some("groups")) => {
            let size = f.get("groupSize").and_then(Value::as_u64);
            let size = size.and_then(|n| usize::try_from(n).ok());
            Some(Pace::Groups(
                size.filter(|n| *n > 0).ok_or(PlansError::Invalid)?,
            ))
        }
        Some(_) => return Err(PlansError::Invalid),
    };
    let seats = match f.get("candidates") {
        None => None,
        Some(v) => Some(
            v.as_array()
                .ok_or(PlansError::Invalid)?
                .iter()
                .map(|s| {
                    if s.is_null() {
                        Ok(String::new())
                    } else {
                        plans::assignment(s)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    let candidates = (count.is_some() || pace.is_some() || seats.is_some()).then(|| {
        let mut all = now.map_or(
            Candidates {
                count: FIRST_CANDIDATES,
                pace: Pace::Together,
                seats: Vec::new(),
            },
            Competition::candidates,
        );
        all.seats = seats.unwrap_or(all.seats);
        all.count = count.unwrap_or(all.count.max(all.seats.len()));
        all.pace = pace.unwrap_or(all.pace);
        all
    });
    let mut to = CompetitionChange::default();
    judge_named(f, &mut to)?;
    to.strategy = match text(f, "strategy")? {
        None => None,
        Some(word) => Some(Strategy::parse(&word).map_err(|_| PlansError::Invalid)?),
    };
    if let Some(candidates) = candidates {
        to = to.candidates(candidates);
    }
    Ok(Edit::Competition { id, to })
}

/// Where a plan says who the agent the request names is: its place, its item and its entry, which
/// is left out for a new one.
fn agent_line(f: &Map<String, Value>, plan: &Plan) -> Result<Line, PlansError> {
    let entry = match f.get("entry") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or(PlansError::Invalid)?,
        ),
    };
    let on_item = || item(f, plan);
    let of_plan = || match f.get("item") {
        None | Some(Value::Null) => Ok(None),
        Some(_) => on_item().map(Some),
    };
    let is = |key: &str, word: &str| super::contract::value("PLAN_PLACES", key) == word;
    Ok(match needed(f, "at")?.as_str() {
        at if is("coordinator", at) => Line::Coordinator,
        at if is("anyBuilder", at) => Line::AnyBuilder {
            entry,
            count: match f.get("count") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().filter(|n| *n > 0).ok_or(PlansError::Invalid)?),
            },
        },
        at if is("builder", at) => Line::Role {
            role: Role::Builder,
            item: of_plan()?,
        },
        at if is("reviewer", at) => Line::Entry {
            role: Role::Review,
            item: of_plan()?,
            entry,
        },
        at if is("fallback", at) => Line::Entry {
            role: Role::Fallback,
            item: of_plan()?,
            entry,
        },
        at if is("candidate", at) => Line::Candidate {
            item: on_item()?,
            entry: entry.ok_or(PlansError::Invalid)?,
        },
        at if is("judge", at) => Line::Judge {
            item: on_item()?,
            entry,
        },
        _ => return Err(PlansError::Invalid),
    })
}

/// `line` at the entry that still says what the request read there. An entry that moved, because
/// another one was added or taken out meanwhile, is found where it is now; one that says something
/// else by now is refused with what it says.
fn still_there(
    whose: &Site,
    f: &Map<String, Value>,
    line: Line,
    now: &str,
) -> Result<Line, PlansError> {
    let Some(was) = f.get("was") else {
        return Ok(line);
    };
    let known = |name: &str| cast::known(whose, name);
    let takes_over = matches!(
        line,
        Line::Entry {
            role: Role::Fallback,
            ..
        }
    );
    let none = super::contract::value("REVIEW_CHOICES", "none");
    let said = agent_edit::said(now, &line).map_err(refusal)?;
    let reads = |words: &str| {
        if words == none {
            json!(none)
        } else {
            written_json(words, &known, &name_ok, takes_over)
        }
    };
    let changed = || PlansError::Changed(said.join("; "));
    let holds = |n: usize| said.get(n).is_some_and(|words| reads(words) == *was);
    let (entry, is_list) = match &line {
        Line::Coordinator | Line::Role { .. } => (Some(1), false),
        Line::AnyBuilder { entry, .. } | Line::Entry { entry, .. } | Line::Judge { entry, .. } => {
            (*entry, true)
        }
        // Their number is who they are, so one is never looked for elsewhere.
        Line::Candidate { entry, .. } => (Some(*entry), false),
    };
    let Some(entry) = entry else {
        return Ok(line);
    };
    let is_silent = was.is_null() && said.get(entry - 1).is_none_or(String::is_empty);
    if is_silent || holds(entry - 1) {
        return Ok(line);
    }
    let mut elsewhere = (0..said.len()).filter(|n| holds(*n));
    let (Some(at), None) = (elsewhere.next().filter(|_| is_list), elsewhere.next()) else {
        return Err(changed());
    };
    let entry = Some(at + 1);
    Ok(match line {
        Line::AnyBuilder { count, .. } => Line::AnyBuilder { entry, count },
        Line::Entry { role, item, .. } => Line::Entry { role, item, entry },
        Line::Judge { item, .. } => Line::Judge { item, entry },
        other => other,
    })
}

/// The edit that writes one agent of the plan, as the request says it.
fn agent_edit_of(
    whose: &Site,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
) -> Result<Edit, PlansError> {
    let line = still_there(whose, f, agent_line(f, plan)?, now)?;
    let none = super::contract::value("REVIEW_CHOICES", "none");
    let is_review = matches!(
        line,
        Line::Entry {
            role: Role::Review,
            ..
        }
    );
    let words = match f.get("to").ok_or(PlansError::Invalid)? {
        Value::Null => String::new(),
        Value::String(s) if is_review && s == none => s.clone(),
        v if v.get("unread").is_some() => return Err(PlansError::Invalid),
        v => plans::assignment(v)?,
    };
    Ok(Edit::Agent { line, words })
}

pub(crate) fn refusal(why: Refused) -> PlansError {
    match why {
        Refused::NoItem => PlansError::NotFound,
        Refused::Invalid(why) => PlansError::Refused(verbs::sentence(&why)),
    }
}

/// The texts of the list `name`.
fn texts(f: &Map<String, Value>, name: &str) -> Result<Vec<String>, PlansError> {
    f.get(name)
        .and_then(Value::as_array)
        .and_then(|all| all.iter().map(|v| v.as_str().map(str::to_owned)).collect())
        .ok_or(PlansError::Invalid)
}

/// The edit that says which repositories an item works in, and the item as it reads now.
fn repositories_edit(
    project: &Path,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
) -> Result<(Edit, Option<String>), PlansError> {
    let names = texts(f, "names")?;
    let known = plans::repositories(project);
    let id = item(f, plan)?;
    // A name the line has already may stay while another is changed.
    let had = plan
        .items
        .iter()
        .find(|i| i.id.as_ref() == Some(&id))
        .and_then(|i| nightshift_domain::repositories::named(&i.body))
        .unwrap_or_default();
    let is_new = |n: &&String| !known.contains(n) && !had.contains(n);
    if let Some(unknown) = names.iter().find(is_new) {
        let choose = if known.is_empty() {
            "none is chosen for it yet".to_owned()
        } else {
            format!("choose from {}", known.join(", "))
        };
        return Err(PlansError::Refused(Some(format!(
            "This project works in no repository called {unknown}: {choose}."
        ))));
    }
    let part = plan_edit::item_written(now, &id);
    Ok((Edit::Repositories { id, names }, part))
}

/// The edit `op` about who works the plan and who commits.
fn who_edit(
    whose: &Site,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
    op: &str,
) -> Result<Edit, PlansError> {
    Ok(match op {
        "agent" => agent_edit_of(whose, f, plan, now)?,
        "commits" => {
            let to = match text(f, "commits")? {
                None => None,
                Some(key) => Some(Commits::from_key(&key).ok_or(PlansError::Invalid)?),
            };
            Commits::edit(to)
        }
        "at-once" => {
            let words = match f.get("atOnce") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().ok_or(PlansError::Invalid)?),
            };
            team::at_once_edit(now, words)
        }
        "team" => {
            let change = team::Change::from_json(&Value::Object(f.clone()))
                .map_err(|why| PlansError::Refused(Some(why)))?;
            change.edit()
        }
        "roles" => Edit::Roles {
            set: plans::role_lines(f)?,
        },
        _ => return Err(PlansError::Invalid),
    })
}

/// A change to one of the plan's sections, and the section as it reads now.
fn section_edit(
    f: &Map<String, Value>,
    op: &str,
    now: &str,
) -> Result<(Edit, Option<String>), PlansError> {
    let heading = needed(f, "heading")?;
    let part = plan_edit::words_text(now, &heading);
    let edit = match op {
        "move-section" => Edit::MoveSection {
            heading,
            place: place(f)?.ok_or(PlansError::Invalid)?,
        },
        "remove-section" => Edit::Section {
            heading,
            text: String::new(),
            rename: None,
        },
        _ => Edit::Section {
            heading,
            text: text(f, "text")?.ok_or(PlansError::Invalid)?,
            rename: text(f, "to")?,
        },
    };
    Ok((edit, part))
}

/// What the request asks for on the plan as it is now, and the part it changes as that reads now.
/// `whose` is the waiting plan or the shift the list is of, whose own rules name its helpers.
pub(super) fn asked(
    project: &Path,
    whose: &Site,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
) -> Result<(Edit, Option<String>), PlansError> {
    let written = |id: &str| plan_edit::item_written(now, id);
    Ok(match needed(f, "op")?.as_str() {
        "add" => {
            let site = site(project)?;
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
            let id = item(f, plan)?;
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
                id: item(f, plan)?,
                place: place(f)?.ok_or(PlansError::Invalid)?,
            },
            None,
        ),
        "remove" => {
            let id = item(f, plan)?;
            let part = written(&id);
            (Edit::Remove { id }, part)
        }
        "gates" => {
            let edit = match text(f, "text")? {
                Some(text) => Edit::GatesText { text },
                None => Edit::Gates {
                    commands: texts(f, "commands")?,
                },
            };
            (edit, Some(own_parts::gates_of(now)))
        }
        "opening" => (
            Edit::Opening {
                text: text(f, "text")?.ok_or(PlansError::Invalid)?,
            },
            Some(plan_edit::opening_text(now)),
        ),
        op @ ("section" | "move-section" | "remove-section") => section_edit(f, op, now)?,
        // The choices themselves are kept beside the plan; a plan written earlier loses the lines
        // that said them.
        "shift" => (Choices::lines_off(), None),
        "touches" => {
            let files = texts(f, "files")?;
            let id = item(f, plan)?;
            let part = written(&id);
            (Edit::Touches { id, files }, part)
        }
        "repositories" => repositories_edit(project, f, plan, now)?,
        "competition" => {
            let id = item(f, plan)?;
            let part = written(&id);
            let found = plan.items.iter().find(|i| i.id.as_ref() == Some(&id));
            let now = found.and_then(|i| i.competition.as_ref());
            (competition_edit(f, id, now)?, part)
        }
        op => (who_edit(whose, f, plan, now, op)?, None),
    })
}

/// How the plan's shift would work: each choice with where it comes from, the plan itself (its own
/// rules beside it, or the lines a plan written earlier says it in), the project's rules or the
/// default every shift starts with.
fn shift_json(project: &Path, key: &str, text: &str) -> Value {
    let site = Site::open(project, None).ok().map(|site| site.of_project());
    let kept = site.as_ref().and_then(|site| {
        let folder = crate::planning::plans::find(site, key)?;
        plan_choice::settings(site, &folder.key)
            .map_err(|why| {
                eprintln!("ns ui: the settings of the plan {key} could not be read: {why}");
            })
            .ok()
    });
    let mine = kept.unwrap_or_default().or(Choices::of(text));
    let rules = site.as_ref().and_then(|site| {
        rules_loader::load(
            site,
            rules_loader::Strictness::Lenient,
            &crate::record::decisions::ParkNotice,
        )
        .ok()
    });
    let said = |block: &str, key: &str| {
        rules
            .as_ref()
            .and_then(|r| r.get_in(block, key))
            .filter(|v| !v.is_empty())
    };
    let from = |plan: bool, project: bool| match (plan, project) {
        (true, _) => "plan",
        (_, true) => "project",
        _ => "built-in",
    };
    let profile = said("shift", "verificationProfile");
    let every = said("shift", "verificationEvery").unwrap_or_default();
    let of_profile = site.as_ref().and_then(|site| {
        let folder = crate::planning::plans::find(site, key)?;
        let found = crate::rules::profile::in_force(site, Some(&folder.key));
        found
            .map_err(|why| {
                eprintln!("ns ui: the profile of the plan {key} could not be read: {why}");
            })
            .ok()??
            .1
            .checks
    });
    let checks_from = match of_profile {
        Some(_) if mine.checks.is_none() => "profile",
        _ => from(mine.checks.is_some(), profile.is_some()),
    };
    let checks = mine.checks.or(of_profile).or_else(|| {
        profile
            .as_ref()
            .map_or(Some(Checks::Never), |p| Checks::of_rules(p, &every))
    });
    let mode = said("askOwner", "mode");
    let questions = mine.questions.unwrap_or_else(|| {
        Questions::of_rules(
            mode.as_deref().and_then(Mode::parse).unwrap_or_default(),
            said("askOwner", "waitMinutes").and_then(|m| m.parse().ok()),
            said("askOwner", "onTimeout").and_then(|w| OnTimeout::parse(&w)),
        )
    });
    json!({
        "checks": { "value": checks.map(Checks::to_json), "source": checks_from },
        "questions": { "value": questions.to_json(), "source": from(mine.questions.is_some(), mode.is_some()) },
        "hours": { "value": mine.hours.unwrap_or(0), "source": from(mine.hours.is_some(), false) },
        "commit": switch_json(mine.commit, said("shift", COMMIT_RULE).as_deref(), DEFAULT_COMMIT),
        "push": switch_json(mine.push, said("shift", PUSH_RULE).as_deref(), DEFAULT_PUSH),
        "bugs": switch_json(mine.bugs, said("shift", BUGS_RULE).as_deref(), DEFAULT_BUGS),
    })
}

/// A switch of the plan's shift with where it comes from: the plan's own value, else the project's
/// words for it, else the built-in.
fn switch_json(mine: Option<bool>, project: Option<&str>, built_in: bool) -> Value {
    let project = project.and_then(|w| w.parse::<bool>().ok());
    match (mine, project) {
        (Some(on), _) => json!({ "value": on, "source": "plan" }),
        (None, Some(on)) => json!({ "value": on, "source": "project" }),
        (None, None) => json!({ "value": built_in, "source": "built-in" }),
    }
}

/// Refuses an edit made from words that have changed since: `part` is how they read now, `None`
/// while the plan has none, and `read_at` the revision the edit was made from, when it names one. An
/// empty revision is that of a part the plan did not have.
pub(super) fn unchanged(read_at: Option<String>, part: Option<String>) -> Result<(), PlansError> {
    let now = part.as_deref().map_or_default(revision);
    match read_at {
        Some(read_at) if read_at != now => Err(PlansError::Changed(part.unwrap_or_default())),
        _ => Ok(()),
    }
}

/// The id of the one item an edit is about.
pub(super) fn item_of(edit: &Edit) -> Option<String> {
    match edit {
        Edit::Add { id, .. }
        | Edit::Change { id, .. }
        | Edit::Move { id, .. }
        | Edit::Touches { id, .. }
        | Edit::Repositories { id, .. }
        | Edit::Competition { id, .. }
        | Edit::NoCompetition { id }
        | Edit::Remove { id }
        | Edit::Agent {
            line: Line::Candidate { item: id, .. } | Line::Judge { item: id, .. },
            ..
        }
        | Edit::Agent {
            line: Line::Role { item: Some(id), .. } | Line::Entry { item: Some(id), .. },
            ..
        } => Some(id.clone()),
        _ => None,
    }
}

/// Refuses words nobody can read that are not in the plan already: they are only ever kept.
pub(super) fn only_words_there(v: &Value, now: &str) -> Result<(), PlansError> {
    match v {
        Value::Object(f) => {
            if let Some(words) = f.get("unread").and_then(|u| u["words"].as_str()) {
                if !now.contains(words) {
                    return Err(PlansError::Invalid);
                }
            }
            f.values().try_for_each(|v| only_words_there(v, now))
        }
        Value::Array(all) => all.iter().try_for_each(|v| only_words_there(v, now)),
        _ => Ok(()),
    }
}

/// Makes the edit `body` names in the plan `key`.
///
/// # Errors
/// No such plan or item, the request is not one, the part changed since the revision it names, or
/// the plan cannot be written.
pub fn edit(project: &Path, key: &str, body: &Value) -> Result<Edited, PlansError> {
    let f = plans::object(
        body,
        &[
            "op",
            "item",
            "title",
            "what",
            "verify",
            "evidence",
            "shows",
            "commit",
            "touches",
            "budget",
            "limits",
            "receipt",
            "priority",
            "place",
            "commands",
            "heading",
            "text",
            "checks",
            "questions",
            "hours",
            "coordinator",
            "builders",
            "onlyDirects",
            "files",
            "names",
            "builder",
            "review",
            "reviewing",
            "reviewRounds",
            "reviewMessage",
            "fallback",
            "count",
            "pace",
            "groupSize",
            "candidates",
            "judge",
            "strategy",
            "revision",
            "at",
            "entry",
            "was",
            "to",
            "commits",
            "push",
            "atOnce",
        ],
    )?;
    if f.get("op").and_then(Value::as_str) == Some("shift") {
        keep_shift(project, key, &shift_choices(f)?)?;
    }
    let whose = of_plan(project, key)?;
    for _ in 0..TRIES {
        // An item still without an id gets one the way Start gives it, so it can be named.
        let plan = plans::assign_ids(project, key)?;
        let now = read(project, key)?;
        let (edit, part) = asked(project, &whose, f, &plan, &now.text)?;
        unchanged(text(f, "revision")?, part)?;
        only_words_there(body, &now.text)?;
        let next = plan_edit::apply(&now.text, &edit).map_err(refusal)?;
        let item = item_of(&edit).filter(|_| !matches!(edit, Edit::Remove { .. }));
        if next != now.text {
            super::plugin::found().map_err(PlansError::NoCopy)?;
            match NsPlans
                .write(project, key, &now.revision, &next)
                .map_err(PlansError::NotSaved)?
            {
                Written::Saved(_) => {}
                Written::Stale(_) => continue,
            }
        }
        return Ok(Edited {
            plan: plans::plan(project, key)?,
            item,
        });
    }
    Err(PlansError::Refused(Some(
        "The plan keeps changing. Try again in a moment.".to_owned(),
    )))
}

/// What the text of a plan of `project` lacks and is said, as the contract's `PlanLack` shapes each.
///
/// # Errors
/// The layout table cannot be read.
pub fn lacks_json(project: &Path, text: &str) -> Result<Value, PlansError> {
    Ok(plan_warnings::said(&site(project)?, text)
        .iter()
        .map(|lack| match lack {
            Lack::Evidence(items) => json!({ "kind": "evidence", "items": items }),
            Lack::Gates => json!({ "kind": "gates", "items": [] }),
            Lack::Missing { place, waits_for } => {
                json!({ "kind": "missing", "items": [place], "waitsFor": waits_for })
            }
            Lack::Later { place, waits_for } => {
                json!({ "kind": "later", "items": [place], "waitsFor": waits_for })
            }
        })
        .collect())
}

/// Who works the shift of the list `text` and who commits what Builders make, each line as written.
/// `whose` is the waiting plan or the shift it is of.
#[must_use]
pub fn team_json(whose: &Site, text: &str) -> Value {
    let known = |name: &str| cast::known(whose, name);
    let commits = Commits::said(text);
    let source = if commits.is_some() {
        "plan"
    } else {
        "built-in"
    };
    let mut out = team::as_written(text, &known, &name_ok);
    out["commits"] = json!({ "value": commits.unwrap_or_default().key(), "source": source });
    out
}

/// The contract and the gates of a list, each part with what it is at.
pub struct Words {
    /// The text above the contract's first section.
    pub opening: Value,
    /// The contract's sections.
    pub sections: Value,
    /// The gates as they are written.
    pub gates: Value,
}

impl Words {
    #[must_use]
    pub fn of(list: &str) -> Self {
        let part = |heading: &str, text: &str| json!({ "heading": heading, "text": text, "revision": revision(text) });
        Self {
            opening: part("", &plan_edit::opening_text(list)),
            sections: plan_edit::section_names(list)
                .into_iter()
                .map(|heading| {
                    let words = plan_edit::words_text(list, &heading).unwrap_or_default();
                    part(&heading, &words)
                })
                .collect(),
            gates: part("", &own_parts::gates_of(list)),
        }
    }
}

/// What a plan's page shows beyond the plan's own fields.
pub struct Extras {
    /// The contract and the gates.
    pub words: Words,
    pub lacks: Value,
    /// How its shift would work.
    pub shift: Value,
    /// Who works it.
    pub team: Value,
    /// The parts the plan item template in use lists that the item form writes on lines of their
    /// own, by their keys.
    pub item_fields: Vec<&'static str>,
    pub text: String,
}

/// What the page of the plan `key` shows beyond its own fields.
///
/// # Errors
/// The plan cannot be read.
pub fn extras(project: &Path, key: &str) -> Result<Extras, PlansError> {
    let now = read(project, key)?;
    Ok(Extras {
        words: Words::of(&now.text),
        lacks: lacks_json(project, &now.text)?,
        shift: shift_json(project, key, &now.text),
        team: team_json(&of_plan(project, key)?, &now.text),
        item_fields: item_fields(project, key)?,
        text: now.text,
    })
}

/// The parts the plan item template of the plan `key` lists that the item form writes on lines of
/// their own: the template the plan took, else the one in use. None when there is no template, or
/// when it cannot be read, which is logged and leaves the rest of the plan's page as it is.
///
/// # Errors
/// The layout table cannot be read.
fn item_fields(project: &Path, key: &str) -> Result<Vec<&'static str>, PlansError> {
    let site = site(project)?;
    let folder = crate::planning::plans::find(&site, key).map(|w| w.key);
    let Some(file) = plan_choice::item_template_file(&site, folder.as_deref()) else {
        return Ok(Vec::new());
    };
    match crate::system::fs::read_to_string(&file) {
        Ok(text) => Ok(plan_edit::template_fields(&text)),
        Err(e) => {
            eprintln!(
                "ns ui: the plan item template {} could not be read: {e:?}",
                file.display()
            );
            Ok(Vec::new())
        }
    }
}
