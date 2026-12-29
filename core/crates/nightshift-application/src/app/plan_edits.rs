//! One edit to a waiting plan, from its page or a conversation: made on the plan as it is now and
//! written only while it still is, so a change made in an editor or by another session stays. A
//! part that was read before such a change is refused with what it says now.

use std::path::Path;

use super::plans::site;
use serde_json::{json, Map, Value};

use crate::crew::cast;
use crate::planning::plan_choice;
use crate::rules::rules_loader;
use nightshift_domain::agent_edit::{self, Line};
use nightshift_domain::ask::{Mode, OnTimeout};
use nightshift_domain::assignment_places::written_json;
use nightshift_domain::commit_policy::Commits;
use nightshift_domain::competition::{Candidates, Pace, Plan as Competition};
use nightshift_domain::competition_edit::Change as CompetitionChange;
use nightshift_domain::fits::ITEM;
use nightshift_domain::judging::Strategy;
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
fn text(f: &Map<String, Value>, name: &str) -> Result<Option<String>, PlansError> {
    match f.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(PlansError::Invalid),
    }
}

fn needed(f: &Map<String, Value>, name: &str) -> Result<String, PlansError> {
    text(f, name)?
        .filter(|s| !s.trim().is_empty())
        .ok_or(PlansError::Invalid)
}

fn place(f: &Map<String, Value>) -> Result<Option<usize>, PlansError> {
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

fn parts(f: &Map<String, Value>) -> Result<Parts, PlansError> {
    Ok(Parts {
        what: text(f, "what")?,
        verify: text(f, "verify")?,
        evidence: text(f, "evidence")?,
        commit: text(f, "commit")?,
        touches: text(f, "touches")?,
        budget: text(f, "budget")?,
    })
}

/// The id of the item the request names, by its id or by its place in the list.
pub(super) fn item(f: &Map<String, Value>, plan: &Plan) -> Result<String, PlansError> {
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
    project: &Path,
    f: &Map<String, Value>,
    line: Line,
    now: &str,
) -> Result<Line, PlansError> {
    let Some(was) = f.get("was") else {
        return Ok(line);
    };
    let site = site(project)?;
    let known = |name: &str| cast::known(&site, name);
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
    project: &Path,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
) -> Result<Edit, PlansError> {
    let line = still_there(project, f, agent_line(f, plan)?, now)?;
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

fn refusal(why: Refused) -> PlansError {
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
    project: &Path,
    f: &Map<String, Value>,
    plan: &Plan,
    now: &str,
    op: &str,
) -> Result<Edit, PlansError> {
    Ok(match op {
        "agent" => agent_edit_of(project, f, plan, now)?,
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

/// What the request asks for on the plan as it is now, and the part it changes as that reads now.
fn asked(
    project: &Path,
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
                    parts: parts(f)?,
                    place: place(f)?,
                },
                None,
            )
        }
        "change" => {
            let id = item(f, plan)?;
            let part = written(&id);
            (
                Edit::Change {
                    id,
                    title: text(f, "title")?,
                    parts: parts(f)?,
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
            let commands = texts(f, "commands")?;
            (
                Edit::Gates { commands },
                plan_edit::section_text(now, "Gates"),
            )
        }
        "section" => {
            let heading = needed(f, "heading")?;
            let part = plan_edit::section_text(now, &heading);
            (
                Edit::Section {
                    heading,
                    text: text(f, "text")?.ok_or(PlansError::Invalid)?,
                },
                part,
            )
        }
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
        op => (who_edit(project, f, plan, now, op)?, None),
    })
}

/// How the plan's shift would work: each choice with where it comes from, the plan itself (its own
/// rules beside it, or the lines a plan written earlier says it in), the project's rules or the
/// default every shift starts with.
fn shift_json(project: &Path, key: &str, text: &str) -> Value {
    let site = crate::project::site::Site::open(project, None).ok();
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
fn unchanged(read_at: Option<String>, part: Option<String>) -> Result<(), PlansError> {
    let now = part.as_deref().map_or_default(revision);
    match read_at {
        Some(read_at) if read_at != now => Err(PlansError::Changed(part.unwrap_or_default())),
        _ => Ok(()),
    }
}

/// The id of the one item an edit is about.
fn item_of(edit: Edit) -> Option<String> {
    match edit {
        Edit::Add { id, .. }
        | Edit::Change { id, .. }
        | Edit::Move { id, .. }
        | Edit::Touches { id, .. }
        | Edit::Repositories { id, .. }
        | Edit::Competition { id, .. }
        | Edit::NoCompetition { id }
        | Edit::Agent {
            line: Line::Candidate { item: id, .. } | Line::Judge { item: id, .. },
            ..
        }
        | Edit::Agent {
            line: Line::Role { item: Some(id), .. } | Line::Entry { item: Some(id), .. },
            ..
        } => Some(id),
        _ => None,
    }
}

/// Refuses words nobody can read that are not in the plan already: they are only ever kept.
fn only_words_there(v: &Value, now: &str) -> Result<(), PlansError> {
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
            "commit",
            "touches",
            "budget",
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
    for _ in 0..TRIES {
        // An item still without an id gets one the way Start gives it, so it can be named.
        let plan = plans::assign_ids(project, key)?;
        let now = read(project, key)?;
        let (edit, part) = asked(project, f, &plan, &now.text)?;
        unchanged(text(f, "revision")?, part)?;
        only_words_there(body, &now.text)?;
        let next = plan_edit::apply(&now.text, &edit).map_err(refusal)?;
        let item = item_of(edit);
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

/// What a plan's text lacks, as the contract's `PlanLack` shapes each.
#[must_use]
pub fn lacks_json(text: &str) -> Value {
    plan_edit::lacks(text)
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
        .collect()
}

/// Who works the plan's shift and who commits what Builders make, each line as written.
fn team_json(project: &Path, text: &str) -> Result<Value, PlansError> {
    let site = site(project)?;
    let known = |name: &str| cast::known(&site, name);
    let commits = Commits::said(text);
    let source = if commits.is_some() {
        "plan"
    } else {
        "built-in"
    };
    let mut out = team::as_written(text, &known, &name_ok);
    out["commits"] = json!({ "value": commits.unwrap_or_default().key(), "source": source });
    Ok(out)
}

/// What a plan's page shows beyond the plan's own fields.
pub struct Extras {
    /// The contract's sections, with what each is at.
    pub sections: Value,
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
    let sections: Value = plan_edit::section_names(&now.text)
        .into_iter()
        .map(|heading| {
            let part = plan_edit::section_text(&now.text, &heading).unwrap_or_default();
            json!({ "heading": heading, "text": part, "revision": revision(&part) })
        })
        .collect();
    Ok(Extras {
        sections,
        lacks: lacks_json(&now.text),
        shift: shift_json(project, key, &now.text),
        team: team_json(project, &now.text)?,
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
