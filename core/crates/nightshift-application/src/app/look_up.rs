//! What a conversation's agent answers from: the projects' own records, read here rather than
//! through the open screen, each with the app's link to it, and the way to a place they name.

use std::path::Path;
use std::sync::{Arc, Weak};

use serde_json::{json, Map, Value};

use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::decision::State as Standing;
use nightshift_domain::draft::{Kind as DraftKind, State as DraftState};
use nightshift_domain::find::Kind;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::run_records::RunState;
use nightshift_domain::scheduled::parse_stamp;

use super::chat::{Chat, SessionDoor, SessionTools};
use super::contract::{text, value};
use super::council::Councils;
use super::find;
use super::mcp::Door;
use super::projects::{self, State, Summary};
use super::runs::{self, Role, Run};
use super::{drafts, findings, plans, records};

/// How many records one answer lists; the rest are counted.
const LISTED: usize = 40;
/// How many places one search answers.
const FOUND: usize = 12;
/// How much of one record's text an answer carries, in characters.
const READ_CHARS: usize = 24_000;

/// The look-up tools, offered to every conversation.
pub struct LookUp {
    chat: Weak<Chat>,
    councils: Weak<Councils>,
}

fn tool(name: &str, description: &str, properties: &Value, required: &[&str]) -> Value {
    json!({
        "name": value("LOOK_UP_TOOLS", name),
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    })
}

/// The text argument `key`, trimmed; `None` when it is left out or empty.
fn given<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

/// A title as one plain line, without its Markdown marks.
fn plain(title: &str) -> String {
    title
        .replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn state_word(state: RunState) -> &'static str {
    match state {
        RunState::Armed => "running",
        RunState::Ended => "ended",
        RunState::Stopped => "stopped",
        RunState::NotArmed => "not started",
    }
}

/// The states a list of runs can be asked for, as its argument names them.
const RUN_STATES: [RunState; 4] = [
    RunState::Armed,
    RunState::Ended,
    RunState::Stopped,
    RunState::NotArmed,
];

/// When a run's log says something last happened, as it was written.
fn last_seen(run: &Run) -> Option<(i64, String)> {
    run.shift_log.as_ref()?.lines.iter().rev().find_map(|line| {
        let (stamp, _) = line.split_once(" \u{b7} ")?;
        // Older logs write the time in UTC.
        let at = parse_stamp(stamp).or_else(|| utc_epoch(stamp))?;
        Some((at, stamp.to_owned()))
    })
}

fn run_json(project: &Summary, run: &Run) -> Value {
    let link = find::run_path(&project.id, &run.id);
    let working = run
        .items
        .iter()
        .find(|i| i.state == ItemState::Open)
        .filter(|_| run.state == RunState::Armed)
        .map(|i| plain(&i.title));
    json!({
        "run": plain(&run.title), "project": project.name, "state": state_word(run.state),
        "itemsDone": run.count(ItemState::Ticked), "items": run.items.len(),
        "workingOn": working, "lastActivity": last_seen(run).map(|(_, stamp)| stamp),
        "lastActivityAt": last_seen(run).map(|(at, _)| utc_text(at)),
        "link": link,
    })
}

fn decision_link(project: &str, id: &str) -> String {
    let page = find::project_path(project);
    find::highlighted(
        &format!("{page}{}", find::DECISIONS_TAB),
        Kind::Decision,
        id,
    )
}

fn decision_json(project: &Summary, d: &Decision) -> Value {
    json!({
        "decision": plain(&d.title), "project": project.name, "state": d.state.word(),
        "run": d.run, "item": plain(&d.item), "parked": d.created,
        "answer": (!d.answer.is_empty()).then_some(&d.answer),
        "link": decision_link(&project.id, &d.id),
    })
}

/// `all` in an answer: the first of them, how many there are, and that the rest can be asked for.
fn listed(name: &str, all: Vec<Value>) -> Value {
    let total = all.len();
    let shown: Vec<Value> = all.into_iter().take(LISTED).collect();
    let mut out = json!({ "total": total });
    if shown.len() < total {
        out["shown"] = json!(shown.len());
        out["note"] =
            json!("Only the newest are here; narrow by project, state or words for the rest.");
    }
    out[name] = json!(shown);
    out
}

fn unreadable(project: &Summary, what: &str, e: impl std::fmt::Debug) -> String {
    format!(
        "the {what} of the project {} cannot be read: {e:?}",
        project.name
    )
}

/// The shifts of a project, newest first: its helpers' runs belong to them.
fn shifts(project: &Summary) -> Result<Vec<Run>, String> {
    let mut all =
        runs::all(Path::new(&project.path)).map_err(|e| unreadable(project, "runs", e))?;
    all.retain(|r| r.role == Role::Shift && !r.is_empty_and_unstarted());
    all.sort_by_key(|r| std::cmp::Reverse(last_seen(r).map(|(at, _)| at)));
    Ok(all)
}

fn decisions_of(project: &Summary) -> Result<Vec<Decision>, String> {
    let mut all = plans::all_decisions(Path::new(&project.path))
        .map_err(|e| unreadable(project, "decisions", e))?;
    all.retain(|d| !d.notice);
    all.sort_by_key(|d| std::cmp::Reverse(parse_stamp(&d.created)));
    Ok(all)
}

/// Whether every word of `asked` is in `said`.
fn says(asked: Option<&str>, said: &str) -> bool {
    let said = said.to_lowercase();
    asked.is_none_or(|w| {
        w.to_lowercase()
            .split_whitespace()
            .all(|w| said.contains(w))
    })
}

/// What is going on in every ready project, as the projects page shows it.
///
/// # Errors
/// The project list or a project's records cannot be read.
pub fn every_project() -> Result<Value, String> {
    let mut ready = projects::list()?.1;
    ready.retain(|p| p.state == State::Ready);
    overview(&ready)
}

fn overview(projects: &[Summary]) -> Result<Value, String> {
    let mut running = Vec::new();
    let mut each = Vec::new();
    for p in projects {
        let shifts = shifts(p)?;
        let (live, rest): (Vec<&Run>, Vec<&Run>) =
            shifts.iter().partition(|r| r.state == RunState::Armed);
        let live: Vec<Value> = live.iter().map(|r| run_json(p, r)).collect();
        let open = decisions_of(p)?
            .iter()
            .filter(|d| d.state == Standing::Open)
            .count();
        let page = find::project_path(&p.id);
        let waiting: Vec<Value> = plans::plans(Path::new(&p.path))
            .map_err(|e| unreadable(p, "plans", e))?
            .iter()
            .map(|plan| json!({ "plan": plain(&plan.name), "link": plan_link(&p.id, &plan.key) }))
            .collect();
        let staged = drafts::waiting(Path::new(&p.path)).map_err(|e| unreadable(p, "drafts", e))?;
        let count = |kind: DraftKind| {
            staged
                .drafts
                .iter()
                .filter(|d| d.draft.state == DraftState::Open && d.draft.kind == kind)
                .count()
        };
        each.push(json!({
            "projectId": p.id, "project": p.name, "link": page, "running": &live,
            "openDecisions": { "total": open, "link": format!("{page}{}", find::DECISIONS_TAB) },
            "draftsWaiting": {
                "drafts": count(DraftKind::Draft), "ideas": count(DraftKind::Idea),
                "orders": staged.orders.len(), "link": format!("{page}{}", find::DRAFTS_TAB),
            },
            "openFindings": {
                "total": findings::open(Path::new(&p.path)).map_err(|e| unreadable(p, "snag logs", e))?.len(),
                "link": format!("{page}{}", find::FINDINGS_TAB),
            },
            "plansWaiting": waiting, "lastRun": rest.first().map(|r| run_json(p, r)),
        }));
        running.extend(live);
    }
    Ok(json!({ "running": running, "projects": each }))
}

fn plan_link(project: &str, key: &str) -> String {
    format!(
        "{}{}{}",
        find::project_path(project),
        find::PLANS_SEGMENT,
        find::segment(key)
    )
}

fn runs_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = match given(args, "state") {
        None => None,
        Some(word) => Some(
            RUN_STATES
                .into_iter()
                .find(|s| state_word(*s) == word)
                .ok_or_else(|| format!("{word} is no state of a run"))?,
        ),
    };
    let mut out = Vec::new();
    for p in projects {
        out.extend(
            shifts(p)?
                .iter()
                .filter(|r| state.is_none_or(|s| r.state == s))
                .filter(|r| says(given(args, "words"), &r.title))
                .map(|r| (last_seen(r).map(|(at, _)| at), run_json(p, r))),
        );
    }
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(listed("runs", out.into_iter().map(|(_, r)| r).collect()))
}

fn decisions_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = given(args, "state").unwrap_or("open");
    let mut out = Vec::new();
    for p in projects {
        out.extend(
            decisions_of(p)?
                .iter()
                .filter(|d| match state {
                    "open" => d.state == Standing::Open,
                    "answered" => d.state != Standing::Open,
                    _ => true,
                })
                .filter(|d| {
                    says(
                        given(args, "words"),
                        &format!("{} {} {} {}", d.title, d.text, d.item, d.run),
                    )
                })
                .map(|d| (parse_stamp(&d.created), decision_json(p, d))),
        );
    }
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(listed(
        "decisions",
        out.into_iter().map(|(_, d)| d).collect(),
    ))
}

fn draft_json(project: &Summary, d: &drafts::Listed) -> Value {
    let page = format!("{}{}", find::project_path(&project.id), find::DRAFTS_TAB);
    let d = &d.draft;
    json!({
        "draft": plain(&d.title), "kind": d.kind.word(), "project": project.name,
        "state": d.state.word(), "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags, "waitsFor": d.after, "id": d.id,
        "link": find::highlighted(&page, Kind::Draft, &d.id),
    })
}

/// The drafts and ideas of `projects`, the most urgent first in each.
fn drafts_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = given(args, "state").unwrap_or("open");
    let mut out = Vec::new();
    for p in projects {
        let waiting =
            drafts::waiting(Path::new(&p.path)).map_err(|e| unreadable(p, "drafts", e))?;
        out.extend(
            waiting
                .drafts
                .iter()
                .filter(|d| state == "all" || d.draft.state.word() == state)
                .filter(|d| {
                    let d = &d.draft;
                    says(
                        given(args, "words"),
                        &format!("{} {} {} {}", d.title, d.body, d.priority, d.tags.join(" ")),
                    )
                })
                .map(|d| draft_json(p, d)),
        );
    }
    Ok(listed("drafts", out))
}

/// What a link of the app names: its project, then a run or a plan of it, and what it highlights.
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

/// The first of a record's text, with a word on it when there is more.
fn clipped(markdown: &str) -> String {
    let mut out: String = markdown.chars().take(READ_CHARS).collect();
    if out.len() < markdown.len() {
        out.push_str("\n\n[The record goes on; the person reads all of it at its link.]");
    }
    out
}

fn read_run(
    project: &Summary,
    id: &str,
    highlight: Option<&(String, String)>,
) -> Result<Value, String> {
    let folder = Path::new(&project.path);
    let gone = |e| unreadable(project, "run", e);
    let (run, helpers) = runs::one(folder, id).map_err(gone)?;
    let receipt_of = |item: &str| {
        run.items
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
        let (_, markdown) = runs::receipt(folder, id, &receipt).map_err(gone)?;
        return Ok(json!({ "receipt": clipped(&markdown) }));
    }
    let (checks, review) = runs::insight(folder, &run, &helpers).map_err(gone)?;
    let page = find::run_path(&project.id, &run.id);
    let mut out = run_json(project, &run);
    out["list"] = run
        .items
        .iter()
        .map(|i| {
            json!({
                "number": i.number, "item": plain(&i.title), "state": i.state.as_str(),
                "receipt": i.receipt_id.as_ref().map(|r| find::highlighted(&page, Kind::Receipt, r)),
            })
        })
        .collect();
    out["checks"] = checks
        .iter()
        .map(|c| json!({ "command": c.command, "result": c.result.key() }))
        .collect();
    out["toLookAt"] = review
        .findings
        .iter()
        .map(|f| json!({ "kind": f.kind.key(), "title": plain(&f.title), "note": f.note }))
        .collect();
    Ok(out)
}

fn read_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let link = given(args, "link").ok_or("link is the link of a result, as it was given")?;
    let named = named(link).ok_or_else(|| format!("{link} is no link to a project's record"))?;
    let project = projects
        .iter()
        .find(|p| p.id == named.project)
        .ok_or_else(|| format!("{link} is in no project this conversation reads"))?;
    let folder = Path::new(&project.path);
    match (&named.page, &named.highlight) {
        (Some((kind, id)), highlight) if find::RUNS_SEGMENT.trim_matches('/') == *kind => {
            read_run(project, id, highlight.as_ref())
        }
        (Some((kind, key)), _) if find::PLANS_SEGMENT.trim_matches('/') == *kind => {
            let path = plans::plan_path(folder, key).map_err(|e| unreadable(project, "plan", e))?;
            let markdown = records::text(&folder.join(path))
                .map_err(|e| unreadable(project, "plan", e))?
                .ok_or_else(|| format!("{link} names a plan that is no longer waiting"))?;
            Ok(json!({ "plan": clipped(&markdown) }))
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
        (None, Some((kind, id))) if kind == Kind::Draft.key() => {
            let found = drafts::one(folder, id).map_err(|e| unreadable(project, "draft", e))?;
            let mut out = draft_json(project, &found);
            out["text"] = json!(clipped(&found.draft.body));
            Ok(out)
        }
        (None, _) => overview(std::slice::from_ref(project)),
        _ => Err(format!("{link} is a page the person reads in the app")),
    }
}

impl LookUp {
    /// The look-up tools over `chat`'s projects, offered to every conversation of it for as long
    /// as the answer lives.
    #[must_use]
    pub fn new(chat: &Arc<Chat>, councils: &Arc<Councils>) -> Arc<Self> {
        let me = Arc::new(Self {
            chat: Arc::downgrade(chat),
            councils: Arc::downgrade(councils),
        });
        let offered: Weak<dyn SessionTools> = Arc::downgrade(&me) as Weak<dyn SessionTools>;
        chat.offer_tools(offered);
        me
    }

    /// The projects `session` may read: its own, or all of them for the assistant; only the one
    /// `args` names, when they name one.
    fn projects(&self, session: &str, args: &Map<String, Value>) -> Result<Vec<Summary>, String> {
        let bound = self
            .chat
            .upgrade()
            .and_then(|chat| chat.session(session).ok())
            .and_then(|s| s.project_id);
        let all: Vec<Summary> = projects::list()?
            .1
            .into_iter()
            .filter(|p| p.state == State::Ready)
            .filter(|p| bound.as_ref().is_none_or(|id| *id == p.id))
            .collect();
        let Some(wanted) = given(args, "project") else {
            return Ok(all);
        };
        let names: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
        let found: Vec<Summary> = all
            .into_iter()
            .filter(|p| p.name.eq_ignore_ascii_case(wanted) || p.id == wanted)
            .collect();
        if found.is_empty() {
            return Err(format!(
                "no project is named {wanted}; the projects are {}",
                names.join(", ")
            ));
        }
        Ok(found)
    }

    fn find(&self, session: &str, args: &Map<String, Value>) -> Result<Value, String> {
        let request = given(args, "request").ok_or("request is the words to look for")?;
        let (Some(chat), Some(councils)) = (self.chat.upgrade(), self.councils.upgrade()) else {
            return Err("the app is closing".to_owned());
        };
        let within: Vec<String> = self
            .projects(session, args)?
            .into_iter()
            .map(|p| p.id)
            .collect();
        let bound = chat.session(session).ok().and_then(|s| s.project_id);
        let all: Vec<_> = find::find(&chat, &councils, request)?
            .into_iter()
            .filter(|d| match &d.project_id {
                Some(id) => within.contains(id),
                None => bound.is_none() && given(args, "project").is_none(),
            })
            .collect();
        let shown: Vec<Value> = all
            .iter()
            .take(FOUND)
            .map(|d| {
                json!({ "kind": d.kind.key(), "title": plain(&d.title), "when": d.to_json()["at"], "link": d.path })
            })
            .collect();
        Ok(json!({ "total": all.len(), "best": shown }))
    }

    /// Takes the open screen to a link, as the person asked.
    fn take_there(&self, session: &str, args: &Map<String, Value>) -> Result<Value, String> {
        let link = given(args, "link").ok_or("link is the link of a result, as it was given")?;
        let chat = self.chat.upgrade().ok_or("the app is closing")?;
        let door = SessionDoor::of(&chat, session);
        let receipt = door.call(json!({
            "key": text("GO_ACTION"),
            "args": { "path": link },
            "idempotencyKey": nightshift_infra::ids::uuid()
                .map_err(|e| format!("the move could not be named: {e}"))?,
        }))?;
        if receipt["status"] == json!(value("RECEIPT_STATUSES", "executed")) {
            return Ok(json!({ "opened": link }));
        }
        Err(format!(
            "the screen did not go there: {}",
            receipt["detail"].as_str().unwrap_or("it was refused")
        ))
    }
}

impl SessionTools for LookUp {
    fn tools(&self, _session: &str) -> Vec<Value> {
        let project = json!({ "type": "string", "description": "A project's name; left out, every project." });
        let words =
            json!({ "type": "string", "description": "Words it must hold; left out, any." });
        vec![
            tool("overview", "What is going on now in every project: the shifts running and what each works on, how many decisions wait for the person, the drafts, ideas and plans waiting and the last shift. Start here for what is running, what is new or what needs the person.", &json!({ "project": project }), &[]),
            tool("runs", "Shifts, newest first: their state, how many items are done, what is being worked on and when something last happened.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": RUN_STATES.map(state_word), "description": "Left out, every state." },
            }), &[]),
            tool("decisions", "Decisions the shifts left for the person, newest first, with the run and item each came from.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": ["open", "answered", "all"], "description": "Left out, the open ones." },
            }), &[]),
            tool("drafts", "Work kept for a later shift: drafts ready to become a plan's items and ideas not worked out yet, the most urgent first, with what each waits for.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": ["open", "planned", "dropped", "all"], "description": "Left out, the ones still waiting." },
            }), &[]),
            tool("find", "The runs, items, receipts, evidence, decisions, drafts, plans and conversations a request names, best first. Words such as failed, running, yesterday or receipt narrow it.", &json!({
                "project": project, "request": { "type": "string", "description": "What to look for, in a few words." },
            }), &["request"]),
            tool("read", "One record whole, by its link: a run with its items, checks and what to look at, a receipt, a decision, a draft or a plan.", &json!({
                "link": { "type": "string", "description": "The link of a result." },
            }), &["link"]),
            tool("takeThere", "Takes the person's open window to a link. Only when they ask to go, or say yes to the offer.", &json!({
                "link": { "type": "string", "description": "The link of a result." },
            }), &["link"]),
        ]
    }

    fn call(
        &self,
        session: &str,
        name: &str,
        args: &Map<String, Value>,
    ) -> Option<Result<Value, String>> {
        let is = |key: &str| name == value("LOOK_UP_TOOLS", key);
        Some(if is("overview") {
            self.projects(session, args).and_then(|p| overview(&p))
        } else if is("runs") {
            self.projects(session, args)
                .and_then(|p| runs_tool(&p, args))
        } else if is("decisions") {
            self.projects(session, args)
                .and_then(|p| decisions_tool(&p, args))
        } else if is("drafts") {
            self.projects(session, args)
                .and_then(|p| drafts_tool(&p, args))
        } else if is("find") {
            self.find(session, args)
        } else if is("read") {
            self.projects(session, &Map::new())
                .and_then(|p| read_tool(&p, args))
        } else if is("takeThere") {
            self.take_there(session, args)
        } else {
            return None;
        })
    }
}
