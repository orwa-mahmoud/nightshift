//! What a conversation's agent answers from: the projects' own records, read here rather than
//! through the open screen, each with the app's link to it, and the way to a place they name.

mod answers;
mod lists;
mod reading;

use std::path::Path;
use std::sync::{Arc, Weak};

use nightshift_domain::plan_records::Decision;
use nightshift_domain::{fits, told_commands};
use nightshift_infra::clock::recorded_at;
use nightshift_infra::process::Processes;
use serde_json::{json, Map, Value};

use super::chat::{Chat, SessionDoor, SessionTools};
use super::contract::{text, value};
use super::council::Councils;
use super::mcp::Door;
use super::projects::Summary;
use super::shifts::{Role, Shift};
use super::{find, named_projects, overview, plans, shifts};
use answers::{last_seen, state_word};
use lists::{
    decisions_tool, drafts_tool, findings_tool, shifts_tool, DECISION_STATES, DRAFT_STATES, STATES,
};
use reading::read_tool;

pub(super) use answers::{finding_link, plain, shift_json, unreadable};

/// How many records one answer lists; the rest are counted.
const LISTED: usize = 40;
/// How many places one search answers.
const FOUND: usize = 12;

/// The notes of a project that may tell how it is built and tested.
const NOTES: [&str; 4] = ["README.md", "CONTRIBUTING.md", "AGENTS.md", "CLAUDE.md"];

/// A file of a project's own folder as text; `None` when it has none.
fn project_file(folder: &Path, name: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(folder.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "{name} of {} cannot be read: {e}",
            folder.display()
        )),
    }
}

/// Whether `said` is what `project` is called: by its name alone, or as an answer that names several
/// calls it.
fn is_called(project: &Summary, said: &str) -> bool {
    let alone = nightshift_domain::project::name(&project.path);
    project.name.eq_ignore_ascii_case(said) || alone.eq_ignore_ascii_case(said)
}

/// The commands a project names: in its notes, in `package.json` and in its Makefile.
fn commands_tool(found: &[Summary]) -> Result<Value, String> {
    let project = match found {
        [project] => project,
        [] => return Err("no such project".to_owned()),
        several => {
            let names: Vec<&str> = several.iter().map(|p| p.name.as_str()).collect();
            return Err(format!(
                "{} projects have that name; say which one: {}",
                names.len(),
                names.join(", ")
            ));
        }
    };
    let folder = Path::new(&project.path);
    let mut notes = Map::new();
    for name in NOTES {
        let lines =
            project_file(folder, name)?.map_or_default(|text| told_commands::in_note(&text));
        if !lines.is_empty() {
            notes.insert(name.to_owned(), json!(lines));
        }
    }
    let scripts = project_file(folder, "package.json")?
        .map(|text| serde_json::from_str::<Value>(&text))
        .transpose()
        .map_err(|e| format!("package.json of {} cannot be read: {e}", project.name))?
        .map_or(Value::Null, |package| package["scripts"].clone());
    let targets =
        project_file(folder, "Makefile")?.map_or_default(|text| told_commands::in_makefile(&text));
    Ok(
        json!({ "project": project.name, "notes": notes, "packageScripts": scripts, "makeTargets": targets }),
    )
}

/// The look-up tools, offered to every conversation.
pub struct LookUp {
    chat: Weak<Chat>,
    councils: Weak<Councils>,
}

fn tool(name: &str, description: &str, properties: &Value, required: &[&str]) -> Value {
    let tool = json!({
        "name": value("LOOK_UP_TOOLS", name),
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    });
    // Taking the person somewhere changes what they see; every other one only reads.
    if name == "takeThere" {
        tool
    } else {
        super::mcp::reads_only(tool)
    }
}

/// The text argument `key`, trimmed; `None` when it is left out or empty.
fn given<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

/// The shifts of a project, newest first: its agents' records belong to them.
pub(super) fn shifts(project: &Summary, processes: &Processes) -> Result<Vec<Shift>, String> {
    shifts::all_asking(Path::new(&project.path), processes)
        .map(newest_first)
        .map_err(|e| unreadable(project, "shifts", e))
}

/// The shifts among `all` that hold something, newest first, without their agents.
pub(super) fn newest_first(mut all: Vec<Shift>) -> Vec<Shift> {
    all.retain(|r| r.role == Role::Shift && !r.is_empty_and_unstarted());
    all.sort_by_key(|r| std::cmp::Reverse(last_seen(r).map(|(at, _)| at)));
    all
}

pub(super) fn decisions_of(project: &Summary) -> Result<Vec<Decision>, String> {
    let mut all = plans::all_decisions(Path::new(&project.path))
        .map_err(|e| unreadable(project, "decisions", e))?;
    all.retain(|d| !d.notice);
    all.sort_by_key(|d| std::cmp::Reverse(recorded_at(&d.created)));
    Ok(all)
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
        let mut all = named_projects::ready()?;
        all.retain(|p| bound.as_ref().is_none_or(|id| *id == p.id));
        let Some(wanted) = given(args, "project") else {
            return Ok(all);
        };
        let names: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
        let found: Vec<Summary> = all
            .into_iter()
            .filter(|p| p.id == wanted || is_called(p, wanted))
            .collect();
        if found.is_empty() {
            return Err(fits::PROJECT.refusal(wanted, names));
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
            // What is called next is planned against the page as it is now.
            return Ok(json!({ "opened": link, "revision": receipt["state"]["revision"] }));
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
        let priority = json!({ "type": "string", "description": "Only this priority, by name or key; none for the ones with no priority." });
        let tag = json!({ "type": "string", "description": "Only this tag, by name or key; none for the ones with no tag." });
        vec![
            tool("overview", "What is going on in every project: the counts first, then what needs the person most and why, then each project with its running shifts, decisions, findings, messages, drafts by priority, plans and health. Start here for what is running, what is new or what needs the person. Say the counts, then the few things at the top of needsThePersonMost with their reason.", &json!({ "project": project }), &[]),
            tool("shifts", "Shifts, newest first: their state, how many items are done, what is being worked on and when something last happened.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": STATES.map(state_word), "description": "Left out, every state." },
            }), &[]),
            tool("decisions", "Decisions the shifts left for the person, the most urgent first, then the newest, with the shift and item each came from.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": DECISION_STATES, "description": "Left out, the open ones." },
                "priority": priority, "tag": tag,
            }), &[]),
            tool("drafts", "Work kept for a later shift: drafts ready to become a plan's items and ideas not worked out yet, the most urgent first, with what each waits for.", &json!({
                "project": project, "words": words,
                "state": { "type": "string", "enum": DRAFT_STATES, "description": "Left out, the ones still waiting." },
                "priority": priority, "tag": tag,
            }), &[]),
            tool("findings", "What shifts found and left open, with the shift, the item and what was seen.", &json!({
                "project": project, "words": words,
            }), &[]),
            tool("find", "The shifts, items, receipts, evidence, decisions, findings, drafts, plans and conversations a request names, best first. Words such as failed, running, yesterday or receipt narrow it.", &json!({
                "project": project, "request": { "type": "string", "description": "What to look for, in a few words." },
            }), &["request"]),
            tool("read", "One record whole, by its link: a shift with its items, its checks, what it uses of the computer and what to look at, a receipt, a decision, a finding, a draft, a plan, or a project with what it and each of its shifts use of the computer.", &json!({
                "link": { "type": "string", "description": "The link of a result." },
            }), &["link"]),
            tool("projectCommands", "The commands a project's own notes and scripts name, such as how it is tested or built. Read it before asking the person for such a command.", &json!({
                "project": { "type": "string", "description": "The project's name." },
            }), &["project"]),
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
            self.projects(session, args).map(|p| overview::answer(&p))
        } else if is("shifts") {
            self.projects(session, args)
                .and_then(|p| shifts_tool(&p, args))
        } else if is("decisions") {
            self.projects(session, args)
                .and_then(|p| decisions_tool(&p, args))
        } else if is("drafts") {
            self.projects(session, args)
                .and_then(|p| drafts_tool(&p, args))
        } else if is("findings") {
            self.projects(session, args)
                .map(|p| findings_tool(&p, args))
        } else if is("find") {
            self.find(session, args)
        } else if is("read") {
            self.projects(session, &Map::new())
                .and_then(|p| read_tool(&p, args))
        } else if is("projectCommands") {
            given(args, "project")
                .ok_or_else(|| "project is the project's name".to_owned())
                .and_then(|_| self.projects(session, args))
                .and_then(|p| commands_tool(&p))
        } else if is("takeThere") {
            self.take_there(session, args)
        } else {
            return None;
        })
    }
}
