//! What a conversation's agent answers from: the projects' own records, read here rather than
//! through the open screen, each with the app's link to it, and the way to a place they name.

use std::path::Path;
use std::sync::{Arc, Weak};

use serde_json::{json, Map, Value};

use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::carry::Kind as Carry;
use nightshift_domain::decision::State as Standing;
use nightshift_domain::find::Kind;
use nightshift_domain::fits;
use nightshift_domain::item_closing::Closing;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::scheduled::parse_stamp;
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::told_commands;

use nightshift_infra::clock::recorded_at;
use nightshift_infra::labels::{self, Labels, PRIORITIES, TAGS};
use nightshift_infra::process::Processes;

use super::chat::{Chat, SessionDoor, SessionTools};
use super::computer_use::{self, ComputerUse, ProjectUse};
use super::contract::{text, value};
use super::council::Councils;
use super::find;
use super::mcp::Door;
use super::named_projects;
use super::projects::Summary;
use super::shifts::{self, Carried, Role, Shift};
use super::{drafts, findings, overview, plans, records};

/// How many records one answer lists; the rest are counted.
const LISTED: usize = 40;
/// How many places one search answers.
const FOUND: usize = 12;
/// How much of one record's text an answer carries, in characters.
const READ_CHARS: usize = 24_000;

/// What asks for the records that carry no priority or no tag.
const NONE_SET: &str = "none";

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
pub(super) fn plain(title: &str) -> String {
    title
        .replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn state_word(state: ShiftState) -> &'static str {
    match state {
        ShiftState::Armed => "running",
        ShiftState::Ended => "ended",
        ShiftState::Stopped => "stopped",
        ShiftState::NotArmed => "not started",
    }
}

/// The states a list of shifts can be asked for, as its argument names them.
const STATES: [ShiftState; 4] = [
    ShiftState::Armed,
    ShiftState::Ended,
    ShiftState::Stopped,
    ShiftState::NotArmed,
];

/// The states a list of decisions can be asked for; the first when none is asked for.
const DECISION_STATES: [&str; 3] = ["open", "answered", "all"];
/// The states a list of drafts can be asked for; the first when none is asked for.
const DRAFT_STATES: [&str; 4] = ["open", "planned", "dropped", "all"];

/// The state of `states` the arguments ask for: the first when they name none.
fn state_of<'a>(args: &Map<String, Value>, states: &[&'a str]) -> Result<&'a str, String> {
    let Some(word) = given(args, "state") else {
        return Ok(states[0]);
    };
    states
        .iter()
        .find(|s| **s == word)
        .copied()
        .ok_or_else(|| fits::STATE.refusal(word, states))
}

/// When a shift's log says something last happened, as it was written.
fn last_seen(shift: &Shift) -> Option<(i64, String)> {
    shift
        .shift_log
        .as_ref()?
        .lines
        .iter()
        .rev()
        .find_map(|line| {
            let (stamp, _) = line.split_once(" \u{b7} ")?;
            // Older logs write the time in UTC.
            let at = parse_stamp(stamp).or_else(|| utc_epoch(stamp))?;
            Some((at, stamp.to_owned()))
        })
}

pub(super) fn shift_json(project: &Summary, shift: &Shift) -> Value {
    let link = find::shift_path(&project.id, &shift.id);
    let working = shift
        .items
        .iter()
        .find(|i| shift.in_hand.contains(&i.id))
        .filter(|_| shift.gone.is_none())
        .map(|i| plain(&i.title));
    json!({
        "shift": plain(&shift.title), "project": project.name, "state": state_word(shift.standing()),
        // Another clone of the project started it, and only that one goes on with it.
        "startedInAnotherClone": shift.elsewhere.is_some(),
        // Armed, and whoever worked it is gone.
        "nobodyAtWork": shift.gone.is_some(),
        "itemsDone": shift.count(ItemState::Ticked), "items": shift.items.len(),
        // Of a finished shift, the items whose evidence was asked for and is not there.
        "evidenceMissing": (!shift.evidence_missing.is_empty()).then_some(&shift.evidence_missing),
        "workingOn": working, "lastActivity": last_seen(shift).map(|(_, stamp)| stamp),
        "lastActivityAt": last_seen(shift).map(|(at, _)| utc_text(at)),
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

/// One record a filed shift left open: how it stood then, and the link to it in the project now.
fn carried_json(project: &Summary, shift: &Shift, carried: &Carried) -> Value {
    let item = shift
        .items
        .iter()
        .find(|i| carried.item_id.as_ref() == Some(&i.id));
    let (tab, kind) = match carried.kind {
        Carry::Item => (find::DRAFTS_TAB, Kind::Draft),
        Carry::Decision => (find::DECISIONS_TAB, Kind::Decision),
        Carry::Snag => (find::FINDINGS_TAB, Kind::Finding),
    };
    let list = format!("{}{tab}", find::project_path(&project.id));
    let link = match &carried.record_id {
        Some(id) => find::highlighted(&list, kind, id),
        None => list,
    };
    json!({
        "was": carried.kind.word(), "title": plain(&carried.reference.title), "item": item.map(|i| i.number),
        "stoodWhenArchived": carried.reference.status, "link": link,
    })
}

fn decision_json(project: &Summary, d: &Decision) -> Value {
    json!({
        "decision": plain(&d.title), "project": project.name, "state": d.state.word(),
        "shift": d.shift, "item": plain(d.item_title.as_deref().unwrap_or(&d.item)), "parked": d.created,
        "answer": (!d.answer.is_empty()).then_some(&d.answer),
        "priority": (!d.priority.is_empty()).then_some(&d.priority), "tags": d.tags, "id": d.id, "projectId": project.id,
        "filedWithItsShift": d.archived, "link": decision_link(&project.id, &d.id),
    })
}

/// `all` in an answer: the first of them, how many there are, and that the rest can be asked for.
fn listed(name: &str, all: Vec<Value>, missing: &[Value]) -> Value {
    let total = all.len();
    let shown: Vec<Value> = all.into_iter().take(LISTED).collect();
    let mut out = json!({ "total": total });
    if shown.len() < total {
        out["shown"] = json!(shown.len());
        out["note"] =
            json!("Only the first are here; narrow by project, state, priority, tag or words for the rest.");
    }
    out[name] = json!(shown);
    if !missing.is_empty() {
        out["couldNotBeRead"] = json!(missing);
    }
    out
}

pub(super) fn unreadable(project: &Summary, what: &str, e: impl std::fmt::Debug) -> String {
    format!(
        "the {what} of the project {} cannot be read: {e:?}",
        project.name
    )
}

/// What each project gives `work`, and the projects that could not be read, each by name: one that
/// is damaged leaves the others answering.
fn across<T>(
    projects: &[Summary],
    work: impl Fn(&Summary) -> Result<Vec<T>, String>,
) -> (Vec<T>, Vec<Value>) {
    let (mut out, mut missing) = (Vec::new(), Vec::new());
    for p in projects {
        match work(p) {
            Ok(found) => out.extend(found),
            Err(why) => missing.push(json!({ "project": p.name, "why": why })),
        }
    }
    (out, missing)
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

/// Whether every word of `asked` is in `said`.
fn says(asked: Option<&str>, said: &str) -> bool {
    let said = said.to_lowercase();
    asked.is_none_or(|w| {
        w.to_lowercase()
            .split_whitespace()
            .all(|w| said.contains(w))
    })
}

fn shifts_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = match given(args, "state") {
        None => None,
        Some(word) => Some(
            STATES
                .into_iter()
                .find(|s| state_word(*s) == word)
                .ok_or_else(|| fits::STATE.refusal(word, STATES.map(state_word)))?,
        ),
    };
    let processes = Processes::listed_once();
    let (mut out, missing) = across(projects, |p| {
        Ok(shifts(p, &processes)?
            .iter()
            .filter(|r| state.is_none_or(|s| r.standing() == s))
            .filter(|r| says(given(args, "words"), &r.title))
            .map(|r| (last_seen(r).map(|(at, _)| at), shift_json(p, r)))
            .collect())
    });
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(listed(
        "shifts",
        out.into_iter().map(|(_, r)| r).collect(),
        &missing,
    ))
}

/// Whether a record carries the priority and the tag an answer is narrowed to, each by its key or
/// its name in the project's catalogs; `none` asks for the ones that carry none.
fn carries(
    (priorities, tags): &(Labels, Labels),
    args: &Map<String, Value>,
    priority: &str,
    tagged: &[String],
) -> bool {
    let wants = |labels: &Labels, asked: Option<&str>, has: &dyn Fn(&str) -> bool| {
        asked.is_none_or(|word| {
            if word.eq_ignore_ascii_case(NONE_SET) {
                has("")
            } else {
                has(labels.key_of(word).unwrap_or(word))
            }
        })
    };
    wants(priorities, given(args, "priority"), &|key| priority == key)
        && wants(tags, given(args, "tag"), &|key| {
            if key.is_empty() {
                tagged.is_empty()
            } else {
                tagged.iter().any(|t| t == key)
            }
        })
}

/// Refuses an empty answer whose priority or tag names no label of `projects`: nothing carries it
/// because there is no such label, which is not the same as none being left.
fn known_labels(projects: &[Summary], args: &Map<String, Value>) -> Result<(), String> {
    for (name, asked) in [
        (PRIORITIES, given(args, "priority")),
        (TAGS, given(args, "tag")),
    ] {
        let Some(word) = asked.filter(|word| !word.eq_ignore_ascii_case(NONE_SET)) else {
            continue;
        };
        // A project whose labels cannot be read is named in the answer already.
        let held: Vec<Labels> = projects
            .iter()
            .filter_map(|p| labels_of(p).ok())
            .map(|(priorities, tags)| if name == PRIORITIES { priorities } else { tags })
            .collect();
        if held.iter().any(|labels| labels.key_of(word).is_some()) {
            continue;
        }
        let mut offered: Vec<&str> = Vec::new();
        for key in held.iter().flat_map(Labels::offered) {
            if !offered.contains(&key) {
                offered.push(key);
            }
        }
        if !offered.is_empty() {
            return Err(labels::none_named(name, word, offered));
        }
    }
    Ok(())
}

fn labels_of(project: &Summary) -> Result<(Labels, Labels), String> {
    drafts::labels(Path::new(&project.path)).map_err(|e| unreadable(project, "labels", e))
}

fn decisions_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = state_of(args, &DECISION_STATES)?;
    let (mut out, missing) = across(projects, |p| {
        let labels = labels_of(p)?;
        Ok(decisions_of(p)?
            .iter()
            .filter(|d| match state {
                "open" => d.state == Standing::Open,
                "answered" => d.state != Standing::Open,
                _ => true,
            })
            .filter(|d| carries(&labels, args, &d.priority, &d.tags))
            .filter(|d| {
                says(
                    given(args, "words"),
                    &format!("{} {} {} {}", d.title, d.text, d.item, d.shift),
                )
            })
            .map(|d| {
                let open = d.state == Standing::Open;
                (
                    (!open, labels.0.rank(&d.priority)),
                    std::cmp::Reverse(recorded_at(&d.created)),
                    decision_json(p, d),
                )
            })
            .collect())
    });
    if out.is_empty() {
        known_labels(projects, args)?;
    }
    out.sort_by_key(|(rank, at, _)| (*rank, *at));
    Ok(listed(
        "decisions",
        out.into_iter().map(|(_, _, d)| d).collect(),
        &missing,
    ))
}

fn draft_json(project: &Summary, d: &drafts::Listed) -> Value {
    let page = format!("{}{}", find::project_path(&project.id), find::DRAFTS_TAB);
    let d = &d.draft;
    json!({
        "draft": plain(&d.title), "kind": d.kind.word(), "project": project.name,
        "state": d.state.word(), "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags, "waitsFor": d.after, "id": d.id, "projectId": project.id,
        "link": find::highlighted(&page, Kind::Draft, &d.id),
    })
}

/// The drafts and ideas of `projects`, the most urgent first in each.
fn drafts_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
    let state = state_of(args, &DRAFT_STATES)?;
    let (out, missing) = across(projects, |p| {
        let labels = labels_of(p)?;
        let waiting =
            drafts::waiting(Path::new(&p.path)).map_err(|e| unreadable(p, "drafts", e))?;
        Ok(waiting
            .drafts
            .iter()
            .filter(|d| state == "all" || d.draft.state.word() == state)
            .filter(|d| carries(&labels, args, &d.draft.priority, &d.draft.tags))
            .filter(|d| {
                let d = &d.draft;
                says(given(args, "words"), &format!("{} {}", d.title, d.body))
            })
            .map(|d| draft_json(p, d))
            .collect())
    });
    if out.is_empty() {
        known_labels(projects, args)?;
    }
    Ok(listed("drafts", out, &missing))
}

/// The findings the snag logs of `projects` leave open, the newest shift's first in each.
fn findings_tool(projects: &[Summary], args: &Map<String, Value>) -> Value {
    let processes = Processes::listed_once();
    let (out, missing) = across(projects, |p| {
        let open = findings::open_asking(Path::new(&p.path), &processes)
            .map_err(|e| unreadable(p, "snag logs", e))?;
        Ok(open
            .iter()
            .filter(|f| {
                let f = &f.found;
                let item = f.item.as_ref().map_or("", |(_, title)| title.as_str());
                says(
                    given(args, "words"),
                    &format!(
                        "{} {} {} {item}",
                        f.finding.title, f.finding.evidence, f.shift
                    ),
                )
            })
            .map(|f| finding_json(p, f))
            .collect())
    });
    listed("findings", out, &missing)
}

pub(super) fn finding_link(project: &str, id: &str) -> String {
    let page = format!("{}{}", find::project_path(project), find::FINDINGS_TAB);
    find::highlighted(&page, Kind::Finding, id)
}

fn finding_json(project: &Summary, f: &findings::Listed) -> Value {
    let found = &f.found;
    json!({
        "finding": plain(&found.finding.title), "seen": plain(&found.finding.evidence),
        "project": project.name, "projectId": project.id, "found": found.finding.day, "id": found.finding.id,
        "shift": found.shift, "item": found.item.as_ref().map(|(_, title)| plain(title)),
        "link": finding_link(&project.id, &found.finding.id),
    })
}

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

/// The first of a record's text, with a word on it when there is more.
fn clipped(markdown: &str) -> String {
    let mut out: String = markdown.chars().take(READ_CHARS).collect();
    if out.len() < markdown.len() {
        out.push_str("\n\n[The record goes on; the person reads all of it at its link.]");
    }
    out
}

/// What a shift uses of the computer, in words: a conversation asks for the figures, not the chart.
fn computer_use_json(used: &ComputerUse) -> Value {
    json!({
        "recording": used.recording,
        "now": used.now.as_ref().map(nightshift_infra::computer_use::words),
        "highest": used.highest.map(|figures| figures.to_string()),
        "insideSession": used.inside_session(),
    })
}

/// The same for a whole project, with the newest of its shifts.
fn project_use_json(project: &Summary, used: &ProjectUse) -> Value {
    let shifts: Vec<Value> = used
        .shifts
        .iter()
        .take(LISTED)
        .map(|shift| {
            json!({
                "shift": plain(&shift.title),
                "now": shift.now.as_ref().map(nightshift_infra::computer_use::words),
                "highest": shift.highest.map(|figures| figures.to_string()),
                "link": find::shift_path(&project.id, &shift.id),
            })
        })
        .collect();
    json!({
        "recording": used.recording,
        "now": used.now.map(|now| now.to_string()),
        "disk": used.disk.to_string(),
        "shifts": shifts,
        "shiftsInAll": used.shifts.len(),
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
    let (checks, review) = shifts::insight(folder, &shift, &agents).map_err(gone)?;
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

fn read_tool(projects: &[Summary], args: &Map<String, Value>) -> Result<Value, String> {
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
            let markdown = records::text(&folder.join(path))
                .map_err(|e| unreadable(project, "plan", e))?
                .ok_or_else(|| format!("{link} names a plan that is no longer waiting"))?;
            Ok(
                json!({ "plan": clipped(&markdown), "planKey": key, "projectId": project.id, "lacks": super::plan_edits::lacks_json(&markdown) }),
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
