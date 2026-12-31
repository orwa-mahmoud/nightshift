//! A project's waiting plans, its decisions, the role defaults and the contract template.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::plans::{self, Managed, PlansError};
use nightshift_application::app::{plan_agents, plan_edits};
use nightshift_application::app::{projects, shifts, who_works};
use nightshift_application::crew::cast;
use nightshift_application::host_registry;
use nightshift_application::rules::rule_change::StatedBy;
use nightshift_application::rules::settings_view::{By, Choosing, Place, Row};
use nightshift_application::system::record_index::{Query, Sort};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment_places::{self, Assigned, Written};
use nightshift_domain::budget::{self, Budget, Limit};
use nightshift_domain::competition::{Pace, Plan as Competition};
use nightshift_domain::evidence;
use nightshift_domain::plan_edit;
use nightshift_domain::plan_records::{self, Decision, Plan};
use nightshift_domain::repositories;
use nightshift_domain::review_limits::Limits;
use nightshift_domain::reviewers::Agreement;
use nightshift_domain::rule_effect::{Names, Need};
use nightshift_domain::rule_schema::Field;
use nightshift_domain::worker_choice::name_ok;

use super::{internal, item_state, no_copy, Call};
use crate::Answer;

pub(super) fn failed(what: &str, e: PlansError) -> Answer {
    let (code, key) = match e {
        PlansError::NotFound => ("notFound", "notFound"),
        PlansError::Invalid => ("badRequest", "invalidRequest"),
        PlansError::NoCopy(why) => return no_copy(&why),
        PlansError::Refused(why) => {
            return Answer::error(status("conflict"), error("nsRefused"), why.as_deref())
        }
        PlansError::Answered(now) => {
            // The window that lost is shown the answer that took effect.
            return Answer::json(
                status("conflict"),
                &json!({ "error": error("decisionAnswered"), "decision": decision_json(&now) }),
            );
        }
        PlansError::Changed(now) => {
            // Whoever wrote over an older reading is shown what it says now.
            return Answer::json(
                status("conflict"),
                &json!({ "error": error("planChanged"), "now": now }),
            );
        }
        PlansError::NotSaved(why) => {
            eprintln!("ns ui: {what}: the plan was not written: {why}");
            return Answer::error(status("conflict"), error("planNotSaved"), None);
        }
        PlansError::Unreadable(why) => return internal(what, &why),
    };
    Answer::error(status(code), error(key), None)
}

pub(super) fn project(id: &str) -> Result<PathBuf, Answer> {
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

pub(super) fn seat_json(s: &Seat) -> Value {
    let mut out = json!({ "host": s.host });
    if let Some(c) = &s.connection {
        out["connection"] = json!(c);
    }
    if let Some(m) = &s.model {
        out["model"] = json!(m);
    }
    if let Some(e) = &s.effort {
        out["effort"] = json!(e);
    }
    out
}

/// One line of a plan of the project, as [`assignment_places::written_json`] shapes it.
type Reads<'a> = dyn Fn(&str, bool) -> Value + 'a;

fn roles_json(said: &Written, reads: &Reads) -> Value {
    let none = value("REVIEW_CHOICES", "none");
    json!({
        "builder": reads(&said.builder, false),
        "review": if said.is_unreviewed() {
            json!(none)
        } else {
            said.review.iter().map(|words| reads(words, false)).collect()
        },
        "reviewing": match Agreement::parse(&said.reviewing) {
            _ if said.reviewing.is_empty() => Value::Null,
            Ok(way) => json!(way.key()),
            Err(why) => json!({ "unread": { "words": said.reviewing, "why": why.to_string() } }),
        },
        "reviewRounds": match Limits::parse(&said.review_rounds) {
            _ if said.review_rounds.is_empty() => Value::Null,
            Ok(limits) => limits_json(limits),
            Err(why) => json!({ "unread": { "words": said.review_rounds, "why": why.to_string() } }),
        },
        "reviewMessage": Some(&said.review_message).filter(|words| !words.is_empty()),
        "fallback": said.fallback.iter().map(|words| reads(words, true)).collect::<Vec<_>>(),
    })
}

/// The most rounds of review.
pub(super) fn limits_json(limits: Limits) -> Value {
    json!({ "soft": limits.soft, "hard": limits.hard })
}

/// One limit of a budget.
fn budget_limit_json(limit: Limit) -> Value {
    json!({ "seconds": limit.seconds, "tokens": limit.tokens })
}

/// An item's budget as numbers, unread words, or null when it has none.
fn item_limits_json(budget: Option<&str>) -> Value {
    let Some(said) = budget.filter(|said| !said.is_empty()) else {
        return Value::Null;
    };
    match budget::parse(said) {
        Ok(Budget { soft, hard }) => json!({
            "soft": budget_limit_json(soft),
            "hard": budget_limit_json(hard),
        }),
        Err(why) => json!({ "unread": { "words": said, "why": why.to_string() } }),
    }
}

/// The Evidence line by its parts; null when the item has none.
fn item_shows_json(evidence: Option<&str>) -> Value {
    evidence.map_or(Value::Null, |said| {
        let shows = evidence::shows(said);
        json!({ "kinds": shows.kinds, "words": shows.words })
    })
}

/// The parts of one item the form writes, as a plan's page and a shift's page both read them.
#[must_use]
pub(super) fn item_form_json(
    body: &[String],
    receipt: &str,
    priority: &Value,
    revision: &str,
) -> Value {
    let parts = plan_edit::parts(body);
    json!({
        "what": parts.what,
        "verify": parts.verify,
        "evidence": parts.evidence,
        "shows": item_shows_json(parts.evidence.as_deref()),
        "commit": parts.commit,
        "touches": parts.touches,
        "budget": parts.budget,
        "limits": item_limits_json(parts.budget.as_deref()),
        "receipt": (!receipt.is_empty()).then_some(receipt),
        "revision": revision,
        "priority": priority,
    })
}

fn assigned_json(a: &Assigned) -> Value {
    json!({
        value("AGENT_ROLES", "coordinator"): a.coordinator,
        value("AGENT_ROLES", "builder"): a.builders,
        value("AGENT_ROLES", "reviewer"): a.reviewers,
        value("AGENT_ROLES", "judge"): a.judges,
    })
}

fn competition_json(c: &Competition, reads: &Reads) -> Value {
    let said = |spec: &String| reads(spec, false);
    json!({
        "count": c.count,
        "pace": c.pace.word(),
        "groupSize": match c.pace { Pace::Groups(n) => Some(n), _ => None },
        "paceWords": c.pace.words(),
        "candidates": c.seats.iter().map(said).collect::<Vec<_>>(),
        "judge": {
            "person": c.judge.person,
            "coordinator": c.judge.coordinator,
            "agents": c.judge.models.iter().map(said).collect::<Vec<_>>(),
        },
        "strategy": c.judging.as_ref().ok().map(|s| s.key()),
        "unworkable": c.strategy().err().map(|why| json!({
            "kind": value("JUDGING_PROBLEMS", why.key()),
            "words": c.judging.as_ref().err().map(|unknown| &unknown.0),
        })),
    })
}

/// Whether a word names an agent of `site`, a custom worker included.
fn known_in(site: Option<nightshift_application::project::site::Site>) -> impl Fn(&str) -> bool {
    move |name| site.as_ref().is_some_and(|site| cast::known(site, name))
}

/// The site of the waiting plan `key`, whose own rules name its helpers.
fn plan_site(project: &Path, key: &str) -> Option<nightshift_application::project::site::Site> {
    let site = nightshift_application::project::site::Site::open(project, None).ok()?;
    let waiting = nightshift_application::planning::plans::named(&site, key).ok()?;
    Some(site.for_waiting(&waiting.key, &waiting.dir))
}

/// The team of a list that cannot be read: nobody is named.
fn no_team() -> Value {
    json!({ "coordinator": null, "onlyDirects": false, "builders": null, "commits": { "value": "builders", "source": "built-in" } })
}

/// Who a punch list plans to work: its Coordinator and Builders, the roles it gives every item, and
/// those each item names itself.
pub(super) fn planned_json(project: &Path, shift: &str, punch: &str) -> Value {
    let site =
        nightshift_application::project::site::Site::open(project, Some(shift.to_owned())).ok();
    let team = site.as_ref().map(|site| plan_edits::team_json(site, punch));
    let known = known_in(site);
    let reads = |words: &str, needs_agent: bool| {
        assignment_places::written_json(words, &known, &name_ok, needs_agent)
    };
    let list = plan_records::plan("", punch, None);
    let mut out = team.unwrap_or_else(no_team);
    let more = json!({
        "roles": roles_json(&Written::by_plan(&list), &reads),
        "items": list.items.iter().map(|i| {
            let mut own = roles_json(&Written::by_item(i), &reads);
            own["id"] = json!(i.id);
            own["competition"] = json!(i.competition.as_ref().map(|c| competition_json(c, &reads)));
            own
        }).collect::<Vec<_>>(),
    });
    if let (Value::Object(o), Value::Object(m)) = (&mut out, more) {
        o.extend(m);
    }
    out
}

fn plan_json(project: &std::path::Path, p: &Plan) -> Value {
    let known = known_in(plan_site(project, &p.key));
    let reads = |words: &str, needs_agent: bool| {
        assignment_places::written_json(words, &known, &name_ok, needs_agent)
    };
    let repositories = plans::repositories(project);
    let priorities = super::drafts::priorities(project);
    // The key of the label an item names; its own words when the catalog holds no such label.
    let priority =
        |said: &str| (!said.is_empty()).then(|| priorities.key_of(said).unwrap_or(said).to_owned());
    let extras = plan_edits::extras(project, &p.key)
        .map_err(|e| eprintln!("ns ui: the plan {} could not be read whole: {e:?}", p.key))
        .ok();
    let text = extras.as_ref().map_or("", |e| e.text.as_str());
    let written = |id: &Option<String>| {
        let part = id.as_ref().and_then(|id| plan_edit::item_written(text, id));
        plan_edits::revision(&part.unwrap_or_default())
    };
    let (all, by_item) = assignment_places::assigned(p);
    let assigned = |number: usize| {
        let of_item = by_item.iter().find(|(n, _)| *n == number);
        assigned_json(&of_item.map_or_default(|(_, a)| *a))
    };
    let ids: Vec<Option<String>> = p.items.iter().map(|i| i.id.clone()).collect();
    let paths = plans::item_paths(project, &p.key, &ids).unwrap_or_default();
    json!({
        "key": p.key,
        "assigned": assigned_json(&all),
        "repositories": &repositories,
        "path": plans::plan_path(project, &p.key).ok(),
        "opening": extras.as_ref().map_or_else(|| json!({ "heading": "", "text": "", "revision": "" }), |e| e.words.opening.clone()),
        "sections": extras.as_ref().map_or_else(|| json!([]), |e| e.words.sections.clone()),
        "lacks": extras.as_ref().map_or_else(|| json!([]), |e| e.lacks.clone()),
        "itemFields": extras.as_ref().map_or_else(Vec::new, |e| e.item_fields.clone()),
        "shift": extras.as_ref().map(|e| e.shift.clone()),
        "team": extras.as_ref().map_or_else(no_team, |e| e.team.clone()),
        "profile": plans::held_profile(project, &p.key).unwrap_or(Value::Null),
        "profileChanged": plans::profile_changed(project, &p.key),
        "name": p.name,
        "created": p.created,
        "updated": p.updated,
        "contract": nightshift_domain::own_parts::taken_apart(&p.contract).0,
        "gatesText": extras.as_ref().map_or_else(|| json!({ "heading": "", "text": "", "revision": "" }), |e| e.words.gates.clone()),
        "gates": nightshift_domain::morning_read::gate_commands(&p.contract),
        "roles": roles_json(&Written::by_plan(p), &reads),
        "items": p.items.iter().enumerate().map(|(at, i)| (at, i, roles_json(&Written::by_item(i), &reads))).map(|(at, i, roles)| {
            let mut item = json!({
            "id": i.id,
            "number": i.number,
            "path": paths.get(at),
            "title": i.title,
            "body": plan_edit::body_text(&i.body),
            "state": item_state(i.state),
            "builder": roles["builder"],
            "review": roles["review"],
            "reviewing": roles["reviewing"],
            "reviewRounds": roles["reviewRounds"],
            "reviewMessage": roles["reviewMessage"],
            "fallback": roles["fallback"],
            "competition": i.competition.as_ref().map(|c| competition_json(c, &reads)),
            "repositories": repositories::named(&i.body),
            "assigned": assigned(i.number),
            });
            if let (Value::Object(into), Value::Object(form)) = (
                &mut item,
                item_form_json(&i.body, &i.receipt, &json!(priority(&i.priority)), &written(&i.id)),
            ) {
                into.extend(form);
            }
            item
        }).collect::<Vec<_>>(),
        "record": p.record,
    })
}

fn decision_json(d: &Decision) -> Value {
    json!({
        "id": d.id, "title": d.title, "kind": d.kind, "status": d.status, "shift": d.shift, "item": d.item, "itemTitle": d.item_title,
        "by": d.by.person, "computer": d.by.computer, "created": d.created, "answered": d.answered, "answeredAt": d.answered_at,
        "answer": d.answer, "state": d.state.word(), "archived": d.archived, "notice": d.notice,
        "text": d.text, "path": d.path, "receipt": d.receipt,
        "ask": d.card.map(|c| json!({ "until": c.until, "onTimeout": c.on_timeout.word(), "state": c.state.word() })),
        "followUp": d.follow_up,
        "made": d.came.is_made(),
        "shiftFinished": d.shift_stands == nightshift_domain::plan_records::ShiftStands::Finished,
        "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags,
        "decidedBy": (!d.decided_by.is_empty()).then_some(&d.decided_by),
        "how": (!d.how.is_empty()).then_some(&d.how),
        "recordedBy": (!d.recorded_by.is_empty()).then_some(&d.recorded_by),
        "forPerson": (!d.for_person.is_empty()).then_some(&d.for_person),
        "confirmedBy": (!d.confirmed_by.is_empty()).then_some(&d.confirmed_by),
    })
}

/// The decisions a request's address asks for: `state` (several, comma-separated), `kind`
/// (`decision` or `notice`), `shift`, `item`, `by`, `parkedFrom`, `parkedTo`, `answeredFrom`,
/// `answeredTo` (days), `q` (words), `decidedBy` (`person` or `agent`), `sort` and `order`
/// (`asc` or `desc`). `None` for a value no decision can have, so a mistyped filter is refused
/// instead of answering with nothing.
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
    let decided_by = text("decidedBy");
    if !decided_by.is_empty()
        && decided_by != nightshift_domain::decision::PERSON
        && decided_by != nightshift_domain::decision::AGENT
    {
        return None;
    }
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
        shift: text("shift"),
        item: text("item"),
        by: text("by"),
        decided_by,
        parked_from: day("parkedFrom")?,
        parked_to: day("parkedTo")?,
        answered_from: day("answeredFrom")?,
        answered_to: day("answeredTo")?,
        words: text("q"),
        sort,
        descending,
    })
}

fn role_seat_json(s: &Seat) -> Value {
    let said = |part: &Option<String>| part.clone().unwrap_or_default();
    json!({
        "host": s.host,
        "connection": said(&s.connection),
        "model": said(&s.model),
        "effort": said(&s.effort),
    })
}

fn named_profile_json(profile: &plans::NamedProfile) -> Value {
    json!({
        "key": profile.key,
        "title": profile.title,
    })
}

fn start_options_json(o: &plans::StartOptions) -> Value {
    json!({
        "branch": o.branch,
        "branches": o.branches,
        "settings": o.settings,
        "coordinator": role_seat_json(&o.coordinator),
        "changed": o.changed,
        "asksProfile": o.asks_profile,
        "profile": o.profile.as_ref().map(named_profile_json),
        "profiles": o.profiles.iter().map(named_profile_json).collect::<Vec<_>>(),
    })
}

fn agent_defaults_json(defaults: &plans::AgentDefaults) -> Value {
    let one = role_seat_json;
    let seats = &defaults.seats;
    json!({
        "agents": {
            value("SEAT_ROLES", "coordinator"): one(&seats[0]),
            value("SEAT_ROLES", "builder"): one(&seats[1]),
            value("SEAT_ROLES", "reviewer"): one(&seats[2]),
        },
        "added": defaults.added,
    })
}

fn body(call: &Call) -> Result<Value, Answer> {
    serde_json::from_slice(call.body)
        .map_err(|_| Answer::error(status("badRequest"), error("invalidRequest"), None))
}

pub(super) fn ok(v: &Value) -> Answer {
    Answer::json(status("ok"), v)
}

/// The change a POST asks for; none for a GET.
fn change_asked(call: &Call) -> Result<Option<Value>, Answer> {
    match call.method {
        "GET" => Ok(None),
        "POST" => body(call).map(Some),
        _ => Err(Answer::not_found()),
    }
}

/// The shift the address names, by its id.
fn shift_asked(call: &Call) -> Option<String> {
    nightshift_domain::url_text::query_value(call.url, text("ASK_OWNER_SHIFT"))
}

/// A setting of the project, or of the one shift `shift` names: whose it is, and the change a POST
/// asks for.
fn setting_call(call: &Call, p: &Path) -> Result<(Option<String>, Option<Value>), Answer> {
    let shift = shift_asked(call)
        .map(|id| shifts::action_name(p, &id))
        .transpose()
        .map_err(|_| Answer::not_found())?;
    Ok((shift, change_asked(call)?))
}

/// Whether merged Builder worktrees are removed by themselves: read with GET, changed with POST.
fn worktrees(call: &Call, p: &Path) -> Answer {
    let (shift, change) = match setting_call(call, p) {
        Ok(asked) => asked,
        Err(a) => return a,
    };
    plans::worktrees(p, shift.as_deref(), change.as_ref()).map_or_else(
        |e| failed("reading whether merged worktrees are removed", e),
        |(on, by)| {
            let source = match by {
                StatedBy::Shift => "shift",
                StatedBy::Project => "rules",
                StatedBy::Nobody => "built-in",
            };
            ok(&json!({ "autoRemoveMerged": { "value": on, "source": source } }))
        },
    )
}

/// How the owner is asked about a parked decision: read with GET, changed with POST. `shift` names
/// one shift of the project; without it the project's own settings answer.
fn ask_owner(call: &Call, p: &Path) -> Answer {
    let (shift, change) = match setting_call(call, p) {
        Ok(asked) => asked,
        Err(a) => return a,
    };
    plans::ask_owner(p, shift.as_deref(), change.as_ref()).map_or_else(
        |e| failed("reading how the owner is asked", e),
        |settings| {
            let mut out = serde_json::Map::new();
            for s in settings {
                let value = s
                    .value
                    .parse::<u64>()
                    .map_or(Value::String(s.value.clone()), Value::from);
                out.insert(s.key, json!({ "value": value, "source": s.source }));
            }
            ok(&Value::Object(out))
        },
    )
}

/// One choice a setting counts together with.
fn need_json(need: &Need) -> Value {
    json!({ "name": need.name, "values": need.values, "except": need.except })
}

/// One field of a setting's rows or entries.
fn field_json(field: &Field) -> Value {
    json!({
        "name": field.name,
        "kind": field.kind.key(),
        "choices": field.choices,
        "minimum": field.minimum,
        "required": field.required,
        "description": field.description,
    })
}

/// One setting with its value at the place asked for.
fn setting_json(r: &Row) -> Value {
    json!({
        "name": r.leaf.name,
        "kind": r.leaf.kind.key(),
        "choices": r.leaf.choices,
        "open": r.leaf.open,
        "ordered": r.leaf.ordered,
        "path": r.leaf.path.map(Names::key),
        "pathFrom": r.path_from.as_ref().map(|p| p.display().to_string()),
        "fields": r.leaf.fields.iter().map(field_json).collect::<Vec<_>>(),
        "minimum": r.leaf.minimum,
        "nullable": r.leaf.nullable,
        "description": r.leaf.description,
        "value": r.value,
        "source": r.source.key(),
        "from": r.from,
        "project": r.project,
        "builtIn": r.built_in,
        "differs": r.differs(),
        "adds": r.adds,
        "changeable": r.changeable,
        "needs": r.needs.iter().map(need_json).collect::<Vec<_>>(),
        "counts": r.counts,
    })
}

/// Where the settings asked for are: the project's, the waiting plan's `?plan=` names, or the
/// shift's `?shift=` names, a filed one included.
fn place_asked(call: &Call, p: &Path) -> Result<Place, Answer> {
    let plan = nightshift_domain::url_text::query_value(call.url, text("SETTINGS_PLAN"));
    match (shift_asked(call), plan) {
        (Some(id), None) => shifts::settings_place(p, &id).map_err(|_| Answer::not_found()),
        (None, Some(plan)) => Ok(Place::Plan(plan)),
        (None, None) => Ok(Place::Project),
        (Some(_), Some(_)) => Err(Answer::error(
            status("badRequest"),
            error("invalidRequest"),
            Some("name a plan or a shift, not both"),
        )),
    }
}

/// What a shift may do there, and who says so, with the profile or the member settings the query
/// names in force.
fn permissions(call: &Call, p: &Path) -> Answer {
    let place = match place_asked(call, p) {
        Ok(place) => place,
        Err(a) => return a,
    };
    let asked = |key: &str| {
        nightshift_domain::url_text::query_value(call.url, text(key)).filter(|v| !v.is_empty())
    };
    let (profile, settings) = (asked("PERMISSIONS_PROFILE"), asked("PERMISSIONS_SETTINGS"));
    let choosing = Choosing {
        profile: profile.as_deref(),
        settings: settings.as_deref(),
    };
    plans::permissions(p, &place, choosing).map_or_else(
        |e| failed("reading what a shift may do", e),
        |found| {
            let each: Vec<Value> = found
                .each
                .iter()
                .map(|permission| {
                    json!({
                        "category": permission.category,
                        "allowed": permission.allowed,
                        "by": permission.by.key(),
                        "profile": match &permission.by {
                            By::Profile(title) => Some(title),
                            _ => None,
                        },
                    })
                })
                .collect();
            ok(&json!({ "profile": found.profile, "permissions": each }))
        },
    )
}

/// The settings that have an effect at the place asked for: read with GET, one changed with POST. The
/// answer also names the hosts whose workers keep every tool.
fn settings(call: &Call, p: &Path) -> Answer {
    let place = match place_asked(call, p) {
        Ok(place) => place,
        Err(a) => return a,
    };
    let change = match change_asked(call) {
        Ok(change) => change,
        Err(a) => return a,
    };
    let profile = nightshift_domain::url_text::query_value(call.url, text("PERMISSIONS_PROFILE"))
        .filter(|v| !v.is_empty());
    let choosing = Choosing {
        profile: if change.is_none() {
            profile.as_deref()
        } else {
            None
        },
        settings: None,
    };
    plans::settings_as(p, &place, change.as_ref(), choosing).map_or_else(
        |e| failed("reading or changing the settings", e),
        |view| {
            ok(&json!({
                "settings": view.rows.iter().map(setting_json).collect::<Vec<_>>(),
                "first": view.first,
                "ended": view.ended,
                "hostsWithoutToolSelection": host_registry::without_tool_selection(),
            }))
        },
    )
}

/// What `work` answers for the project `id`, or that there is no such project.
fn with(id: &str, work: &dyn Fn(PathBuf) -> Answer) -> Answer {
    match project(id) {
        Ok(p) => work(p),
        Err(a) => a,
    }
}

/// Give the decision `id` the answer the call carries.
fn decide_answer(call: &Call, project: &Path, id: &str) -> Answer {
    with_body(call, |b| {
        plans::answer(project, id, &b, call.by_person).map_or_else(
            |e| failed("answering a decision", e),
            |(d, warning)| {
                let mut body = json!({ "decision": decision_json(&d) });
                if let Some(w) = warning {
                    body["warning"] = json!(w);
                }
                ok(&body)
            },
        )
    })
}

fn answer_for(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("PLAN_PATHS", key), path);
    let (get, post) = (call.method == "GET", call.method == "POST");
    if let Some(h) = at("plans") {
        return Some(with(&h[0], &|p| plans_answer(call, &p)));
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
        return Some(with(&h[0], &|p| templates_answer(&p)));
    }
    if let (true, Some(h)) = (get, at("decisions")) {
        return Some(with(&h[0], &|p| decisions_answer(call, &p)));
    }
    if let (true, Some(h)) = (post, at("decision")) {
        return Some(with(&h[0], &|p| decide_answer(call, &p, &h[1])));
    }
    if let (true, Some(h)) = (post, at("decisionLabels")) {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| {
                plans::label(&p, &h[1], &b).map_or_else(
                    |e| failed("labelling a decision", e),
                    |d| ok(&json!({ "decision": decision_json(&d) })),
                )
            })
        }));
    }
    if let Some(h) = at("askOwner") {
        return Some(with(&h[0], &|p| ask_owner(call, &p)));
    }
    if let Some(h) = at("worktrees") {
        return Some(with(&h[0], &|p| worktrees(call, &p)));
    }
    if let Some(h) = at("settings") {
        return Some(with(&h[0], &|p| settings(call, &p)));
    }
    if let (true, Some(h)) = (get, at("permissions")) {
        return Some(with(&h[0], &|p| permissions(call, &p)));
    }
    if let Some(h) = at("agentDefaults") {
        return Some(with(&h[0], &|p| agent_defaults_answer(call, &p)));
    }
    work_route(call, path)
}

/// The answer of a route about who works a plan, or that changes what the plan says.
fn work_route(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("PLAN_PATHS", key), path);
    let (get, post) = (call.method == "GET", call.method == "POST");
    if let Some(h) = at("planWork") {
        return Some(with(&h[0], &|p| work_answer(call, &p, &h[0], &h[1])));
    }
    if let (true, Some(h)) = (get, at("planAgents")) {
        return Some(with(&h[0], &|p| {
            plan_agents::of(&p, &h[1], asked_seat(call.url).as_ref()).map_or_else(
                |e| failed("reading who a plan's agents work as", e),
                |who| ok(&who),
            )
        }));
    }
    if let Some(h) = at("planProfile") {
        return Some(with(&h[0], &|p| profile_answer(call, &p, &h[1])));
    }
    if let (true, Some(h)) = (post, at("planEdit")) {
        return Some(with(&h[0], &|p| edit_answer(call, &p, &h[0], &h[1])));
    }
    if let (true, Some(h)) = (post, at("assignment")) {
        return Some(with(&h[0], &|p| {
            with_body(call, |b| {
                who_works::assign(&p, &h[0], &h[1], &h[2], &b).map_or_else(
                    |e| failed("assigning an item", e),
                    |plan| ok(&json!({ "plan": plan_json(&p, &plan) })),
                )
            })
        }));
    }
    None
}

/// The profile a waiting plan holds, or that after a change to it.
fn profile_answer(call: &Call, p: &Path, key: &str) -> Answer {
    let said = |r: Result<Value, PlansError>| {
        r.map_or_else(
            |e| failed("reading or changing the plan's profile", e),
            |profile| ok(&json!({ "profile": profile })),
        )
    };
    if call.method == "GET" {
        return said(plans::held_profile(p, key));
    }
    if call.method == "POST" {
        return with_body(call, |b| said(plans::change_held_profile(p, key, &b)));
    }
    Answer::error(status("badRequest"), error("invalidRequest"), None)
}

/// Who could work on what in a plan, or that after a change to what is suggested.
fn work_answer(call: &Call, p: &Path, id: &str, key: &str) -> Answer {
    let said = |r: Result<Value, PlansError>| {
        r.map_or_else(
            |e| failed("reading who works on what", e),
            |work| ok(&json!({ "work": work })),
        )
    };
    if call.method == "GET" {
        return said(who_works::of(p, id, key));
    }
    with_body(call, |b| said(who_works::change(p, id, key, &b)))
}

/// The agent a start is asked to run on, as a request's address names it.
fn asked_seat(url: &str) -> Option<Seat> {
    let part = |key: &str| {
        nightshift_domain::url_text::query_value(url, value("PLAN_AGENTS_QUERY", key))
            .filter(|v| !v.is_empty())
    };
    Some(Seat {
        host: part("host")?,
        connection: part("connection"),
        model: part("model"),
        effort: part("effort"),
    })
}

/// The plan after one edit, with the item it wrote.
fn edit_answer(call: &Call, p: &Path, id: &str, key: &str) -> Answer {
    with_body(call, |b| {
        who_works::edit(p, id, key, &b).map_or_else(
            |e| failed("editing a plan", e),
            |done| ok(&json!({ "plan": plan_json(p, &done.plan), "itemId": done.item })),
        )
    })
}

/// The answer `work` gives the request's body, or the refusal of a body that is not one.
pub(super) fn with_body(call: &Call, work: impl FnOnce(Value) -> Answer) -> Answer {
    match body(call) {
        Ok(b) => work(b),
        Err(a) => a,
    }
}

/// The project's plans, or a plan started from the request's body.
fn plans_answer(call: &Call, p: &Path) -> Answer {
    match call.method {
        "GET" => plans::plans(p).map_or_else(
            |e| failed("reading plans", e),
            |all| ok(&json!({ "plans": all.iter().map(|plan| plan_json(p, plan)).collect::<Vec<_>>() })),
        ),
        "POST" => with_body(call, |b| {
            plans::create(p, &b).map_or_else(
                |e| failed("starting a plan", e),
                |plan| ok(&json!({ "plan": plan_json(p, &plan) })),
            )
        }),
        _ => Answer::not_found(),
    }
}

/// Rename, duplicate or delete a plan, or move one of its items.
pub fn manage_route(call: &Call) -> Option<Answer> {
    let holes = path_match(value("PLAN_PATHS", "manage"), crate::path_of(call.url))
        .filter(|_| call.method == "POST")?;
    let p = match project(&holes[0]) {
        Ok(p) => p,
        Err(a) => return Some(a),
    };
    Some(with_body(call, |b| {
        match plans::manage(&p, &holes[1], &b) {
            Ok(Managed::Under(now)) => ok(&json!({ "planKey": now, "drafts": [] })),
            Ok(Managed::Deleted(drafts)) => ok(&json!({ "planKey": null, "drafts": drafts })),
            Ok(Managed::Item(plan)) => ok(&json!({ "planKey": plan, "drafts": [] })),
            Err(e) => failed("changing a plan", e),
        }
    }))
}

/// What a new plan can start from: the plan contracts and plan item templates.
fn templates_answer(p: &Path) -> Answer {
    plans::templates(p).map_or_else(|e| failed("reading the plan templates", e), |all| ok(&all))
}

/// The project's decisions the request's query asks for.
fn decisions_answer(call: &Call, p: &Path) -> Answer {
    let Some(query) = decision_query(call.url) else {
        return failed("reading decisions", PlansError::Invalid);
    };
    plans::decisions(p, &query).map_or_else(
        |e| failed("reading decisions", e),
        |all| ok(&json!({ "decisions": all.iter().map(decision_json).collect::<Vec<_>>() })),
    )
}

/// The project's role defaults, or one set from the request's body.
fn agent_defaults_answer(call: &Call, p: &Path) -> Answer {
    match call.method {
        "GET" => plans::agent_defaults(p).map_or_else(
            |e| failed("reading the role defaults", e),
            |w| ok(&agent_defaults_json(&w)),
        ),
        "POST" => with_body(call, |b| {
            plans::set_agent_defaults(p, &b).map_or_else(
                |e| failed("setting a role default", e),
                |w| ok(&agent_defaults_json(&w)),
            )
        }),
        _ => Answer::not_found(),
    }
}

/// What Start reads before it runs a plan, and giving a staged plan's items their ids.
fn start_answer(call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("PLAN_PATHS", key), path);
    if let (true, Some(h)) = (call.method == "GET", at("startOptions")) {
        return Some(match project(&h[0]) {
            Ok(p) => plans::start_options(&p, &h[1]).map_or_else(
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
