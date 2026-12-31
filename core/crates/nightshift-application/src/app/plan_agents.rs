//! Who each agent of a waiting plan or of a shift would work as, for a person to read: the host,
//! the model, the character and the skills of every place the plan assigns, each with where it
//! comes from, and what stands in its way. The answer is the launch's own, from [`casting`].

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::project::site::Site;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::Chosen;
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::{Effective, Found, Origin, Problem};
use nightshift_domain::shift_choices;
use nightshift_domain::skill::SkillRef;
use nightshift_domain::team::Team;

use super::contract::{self, value};
use super::council::{NsPlans, PlanFiles};
use super::plans::PlansError;
use super::shifts::{self, Shift};
use crate::casting::{self, Seen};
use crate::verbs::start_shift::goes_on_with;

fn origin(from: Origin) -> &'static str {
    value(
        "ASSIGNMENT_ORIGINS",
        match from {
            Origin::Command => "command",
            Origin::Assignment => "assignment",
            Origin::Builder => "builder",
            Origin::Plan => "plan",
            Origin::Project => "project",
            Origin::Character => "character",
            Origin::Coordinator => "coordinator",
        },
    )
}

fn found(part: Option<&Found<String>>) -> Value {
    part.map_or(
        Value::Null,
        |f| json!({ "value": f.value, "from": origin(f.from) }),
    )
}

fn skill(s: &SkillRef) -> Value {
    json!({ "source": s.source, "key": s.key })
}

/// What stands in the way of the place's agent, character and skills. Whether its host has the model
/// is not in it: each host answers for itself, on its own request.
fn problem(p: &Problem, who: &Effective) -> Option<Value> {
    let (kind, from, named, what) = match p {
        Problem::UnknownCharacter { id, name, from } => (
            "unknownCharacter",
            from,
            "character",
            json!({ "id": id, "name": name }),
        ),
        Problem::RetiredCharacter { id, name, from } => (
            "retiredCharacter",
            from,
            "character",
            json!({ "id": id, "name": name }),
        ),
        Problem::Untold { name, from, .. } => {
            let id = match who.character.as_ref().map(|c| &c.value) {
                Some(Chosen::Character { id, .. }) => id.as_str(),
                _ => "",
            };
            (
                "untoldCharacter",
                from,
                "character",
                json!({ "id": id, "name": name }),
            )
        }
        Problem::MissingSkill { skill: s, from } => ("missingSkill", from, "skill", skill(s)),
        Problem::UnreadableSkill { skill: s, from, .. } => {
            ("unreadableSkill", from, "skill", skill(s))
        }
        Problem::HostUnavailable { host, why, from } => {
            return Some(json!({
                "kind": value("ASSIGNMENT_PROBLEMS", why.key()),
                "from": origin(*from),
                "host": host,
                "why": why.to_string(),
            }))
        }
        Problem::NoHost | Problem::ModelUnavailable { .. } => return None,
    };
    Some(json!({
        "kind": value("ASSIGNMENT_PROBLEMS", kind),
        "from": origin(*from),
        named: what,
    }))
}

/// The place as the contract names it, with its number and how many agents it stands for.
fn place(placed: &Placed) -> Map<String, Value> {
    let (kind, number, count) = match placed.place {
        Place::Coordinator => ("coordinator", None, 1),
        Place::AnyBuilder { entry, count } => ("anyBuilder", Some(entry), count),
        Place::Builder => ("builder", None, 1),
        Place::Reviewer(n) => ("reviewer", Some(n), 1),
        Place::Candidate(n) => ("candidate", Some(n), 1),
        Place::Judge(n) => ("judge", Some(n), 1),
        Place::Fallback(n) => ("fallback", Some(n), 1),
    };
    let mut out = Map::new();
    out.insert("place".into(), json!(value("PLAN_PLACES", kind)));
    out.insert("number".into(), json!(number));
    out.insert("count".into(), json!(count));
    out.insert("item".into(), json!(placed.item.as_ref().map(|i| i.number)));
    out
}

fn agent_json(seen: &Seen) -> Value {
    let who: &Effective = &seen.who;
    let mut out = place(&seen.place);
    out.insert("host".into(), found(who.host.as_ref()));
    out.insert("connection".into(), found(who.connection.as_ref()));
    out.insert("model".into(), found(who.model.as_ref()));
    out.insert("effort".into(), found(who.effort.as_ref()));
    let character = who.character.as_ref().map(|c| {
        let value = match &c.value {
            Chosen::NoCharacter => json!(contract::text("NO_CHARACTER")),
            Chosen::Character { id, name } => json!({ "id": id, "name": name }),
        };
        json!({ "value": value, "from": origin(c.from) })
    });
    out.insert("character".into(), json!(character));
    out.insert("renamedFrom".into(), json!(who.renamed_from));
    let skills: Vec<Value> = who
        .skills
        .iter()
        .map(|s| {
            let mut one = skill(&s.value);
            one["from"] = json!(origin(s.from));
            one
        })
        .collect();
    out.insert("skills".into(), json!(skills));
    let problems: Vec<Value> = who
        .problems
        .iter()
        .filter_map(|p| problem(p, who))
        .collect();
    out.insert("problems".into(), json!(problems));
    Value::Object(out)
}

fn misread_json(m: &Misread) -> Value {
    json!({
        "item": m.item.as_ref().map(|i| i.number),
        "line": m.line,
        "entry": m.entry,
        "words": m.words,
        "why": m.why.to_string(),
    })
}

/// The seat the plan `key` gives its Coordinator, from its own line or the project's rules; `None`
/// when neither names an agent.
///
/// # Errors
/// The plan or the person's characters cannot be read.
pub fn coordinator(project: &Path, key: &str) -> Result<Option<Seat>, String> {
    let text = NsPlans.read(project, key)?.text;
    let site = Site::open(project, None)
        .map_err(|e| format!("the layout table: {e:?}"))?
        .of_project();
    let (seen, _) = casting::all(&site, Some(key), &text, None)?;
    Ok(seen
        .iter()
        .find(|s| s.place.place == Place::Coordinator)
        .and_then(|s| casting::seat_of(&s.who)))
}

/// Every agent the open work of the plan `key` names, as each would work once the start is asked to
/// run on `asked`, and every line of it that cannot be read.
///
/// # Errors
/// No such plan, or the person's characters cannot be read.
pub fn of(project: &Path, key: &str, asked: Option<&Seat>) -> Result<Value, PlansError> {
    super::plans::plan_path(project, key)?;
    let text = NsPlans
        .read(project, key)
        .map_err(PlansError::Unreadable)?
        .text;
    let site = Site::open(project, None)
        .map_err(|e| PlansError::Unreadable(format!("the layout table: {e:?}")))?
        .of_project();
    agents_of(&site, Some(key), &text, asked)
}

/// As [`of`], for the shift `shift` as it runs, is paused or ended. Its Coordinator is the one the
/// shift goes on with the next time it starts, which its list may name anew while another works it.
///
/// # Errors
/// The shift has no list, or the person's characters cannot be read.
pub fn of_shift(project: &Path, shift: &Shift) -> Result<Value, PlansError> {
    let text = shifts::punch_text(project, shift).ok_or(PlansError::NotFound)?;
    let site = Site::open(project, Some(shift.live_name.clone()))
        .map_err(|e| PlansError::Unreadable(format!("the layout table: {e:?}")))?;
    let said = Team::of(&text).coordinator.and_then(|line| line.seat);
    let next = said.and_then(|said| {
        goes_on_with(
            Some(said),
            crate::shift::shift_records::coordinator_seat(&site),
        )
    });
    agents_of(&site, None, &text, next.as_ref())
}

fn agents_of(
    site: &Site,
    plan: Option<&str>,
    text: &str,
    asked: Option<&Seat>,
) -> Result<Value, PlansError> {
    let (seen, misread) = casting::all(site, plan, text, asked).map_err(PlansError::Unreadable)?;
    let of_shift = shift_choices::unread(text)
        .into_iter()
        .map(|(line, words)| {
            json!({
                "item": null,
                "line": line,
                "entry": null,
                "words": words,
                "why": "it names no choice this line has",
            })
        });
    Ok(json!({
        "agents": seen.iter().map(agent_json).collect::<Vec<_>>(),
        "misread": misread.iter().map(misread_json).chain(of_shift).collect::<Vec<_>>(),
    }))
}
