//! What was said in one session: read from its end, back part by part and on as it grows, never the
//! whole of it at once. Nothing of it is kept.

use std::io::{self, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::chat::Event;
use nightshift_domain::codex_rollout::is_packed;
use nightshift_domain::ports::agent_sessions::{AgentSessions, Session, Words};
use serde_json::{json, Value};

use super::{find, places, work, Projects, ShowError};
use crate::app::chat::{Carried, Chat, ChatError, Summary};
use crate::app::contract::value;
use crate::app::control_room::{AtWork, ControlRoom};
use crate::app::projects;
use crate::host::{accounts, host_adapter};
use crate::record::growing_file::{self, Placed};
use crate::system::agent_records;
use crate::system::fs::OnDisk as _;

/// A part has no more than this many things said, and is read from no more than this much of the
/// record, unless nothing was found in it.
const EVENTS: usize = 200;
const READ: u64 = 8 * 1024 * 1024;
/// The most that is told of one text a tool was given or gave back, in characters.
const TEXT: usize = 20_000;

/// Which part is asked for.
#[derive(Debug, Clone, Copy)]
pub enum Which<'a> {
    Last,
    /// The one that ends at this place.
    Before(&'a str),
    /// What came since this place.
    After(&'a str),
}

/// What was said, the first first.
#[derive(Debug, Default)]
struct Part {
    events: Vec<(String, Event)>,
    /// Where the part before this one ends; `None` when there is none.
    before: Option<String>,
    /// Where what comes next begins; `None` for a record that does not grow.
    end: Option<String>,
    /// It does not go on from the place asked for.
    afresh: bool,
}

/// Why a session cannot be opened again as a chat.
#[derive(Debug)]
pub enum OpenError {
    /// The agent keeps no such session now.
    NotFound,
    /// A program works it.
    Running,
    /// The folder it worked in is not there any more.
    FolderGone,
    /// The agent cannot take it up again.
    NotOffered,
    Failed(String),
    Chat(ChatError),
}

fn place(text: &str) -> io::Result<u64> {
    text.parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "no place in a record"))
}

/// What was read of a record from its end.
struct Gathered {
    /// The byte where the first line of it begins.
    first: u64,
    /// The byte where its last whole line ends.
    last: u64,
    /// The events of each line with their time, the last line first.
    lines: Vec<Vec<(String, Event)>>,
}

impl Gathered {
    const fn none(end: u64) -> Self {
        Self {
            first: end,
            last: end,
            lines: Vec::new(),
        }
    }
}

/// The events of `lines`, which come last one first from `end`, down to `floor` or to one part's worth.
fn gathered(
    agent: &dyn AgentSessions,
    lines: &mut dyn Iterator<Item = Placed>,
    floor: u64,
    end: u64,
) -> Gathered {
    let mut read = Gathered::none(end);
    let mut count = 0;
    for line in lines.take_while(|line| line.at >= floor) {
        let Ok(said) = serde_json::from_str::<Value>(&line.text) else {
            // The agent is still writing the last line: it is read once it is whole.
            if read.first == end {
                read.last = line.at;
            }
            read.first = line.at;
            continue;
        };
        read.first = line.at;
        let at = ["timestamp", "created_at"]
            .iter()
            .find_map(|key| said[key].as_str())
            .unwrap_or_default();
        let events = agent.said(&said, line.at);
        count += events.len();
        let timed = events.into_iter().map(|e| (at.to_owned(), e));
        read.lines.push(timed.collect());
        if count >= EVENTS || count > 0 && end - read.first >= READ {
            break;
        }
    }
    read
}

/// The part of the record at `file` between `floor` and `end`, of which the last is read first.
fn read(agent: &dyn AgentSessions, file: &Path, which: Which) -> io::Result<Part> {
    // An agent unpacks a record before it adds to it.
    let grows = !is_packed(&agent_records::kept(file));
    if !grows && matches!(which, Which::After(_)) {
        return Ok(Part::default());
    }
    let mut record = agent_records::open(file)?;
    let size = record.seek(SeekFrom::End(0))?;
    let (floor, end) = match which {
        Which::Last => (0, size),
        Which::Before(at) => (0, place(at)?.min(size)),
        // A record that became shorter was written anew.
        Which::After(at) => (Some(place(at)?).filter(|at| *at <= size).unwrap_or(0), size),
    };
    let goes_on = matches!(which, Which::After(at) if place(at)? == floor);
    let read = if floor < end {
        growing_file::back_from(record, Some(end), |lines| {
            gathered(agent, lines, floor, end)
        })?
    } else {
        Gathered::none(end)
    };
    Ok(Part {
        events: read.lines.into_iter().rev().flatten().collect(),
        before: (read.first > 0).then(|| read.first.to_string()),
        end: grows.then(|| read.last.to_string()),
        afresh: !goes_on || read.first > floor,
    })
}

/// The settings folder of `agent` that `session` is kept in.
fn settings_of(agent: &str, session: &Session) -> Option<PathBuf> {
    let kept = session.record.as_ref().or(session.paths.first())?;
    accounts::settings_folders(agent)
        .into_iter()
        .filter(|folder| kept.starts_with(folder))
        .max_by_key(|folder| folder.components().count())
}

/// The part `which` of `session`; `None` when it cannot be read.
fn part(agent: &dyn AgentSessions, session: &Session, which: Which) -> Option<io::Result<Part>> {
    if let Some(file) = agent.transcript(session) {
        return Some(read(agent, &file, which));
    }
    let before = match which {
        Which::Last => None,
        Which::Before(at) => Some(at),
        // What only the agent reads is a session that has ended.
        Which::After(_) => return Some(Ok(Part::default())),
    };
    let settings = settings_of(agent.agent(), session)?;
    let told = host_adapter::for_host(agent.agent())?.said(&session.id, &settings, before)?;
    Some(told.map(|told| Part {
        events: told.events,
        before: told.before,
        end: None,
        afresh: true,
    }))
}

/// Cuts every long text in `told`: a tool may be given a whole file, or give one back.
fn cut(told: &mut Value) {
    match told {
        Value::String(text) => {
            if let Some((at, _)) = text.char_indices().nth(TEXT) {
                text.truncate(at);
                text.push('…');
            }
        }
        Value::Array(parts) => parts.iter_mut().for_each(cut),
        Value::Object(fields) => fields.values_mut().for_each(cut),
        _ => {}
    }
}

fn event_json(event: &Event) -> Value {
    let mut told = event.to_json(|state| state.key().to_owned());
    if matches!(event, Event::ToolCall { .. } | Event::ToolResult { .. }) {
        cut(&mut told);
    }
    told
}

/// The session read last, so that following it looks for its files once.
static OPEN: Mutex<Option<(String, Session)>> = Mutex::new(None);

/// The session `id` of `agent`. The one read last is believed while only its new steps are asked for.
fn session(agent: &dyn AgentSessions, id: &str, is_followed: bool) -> Result<Session, ShowError> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = open
        .as_ref()
        .filter(|(of, session)| is_followed && of == agent.agent() && session.id == id);
    if let Some((_, session)) = known {
        return Ok(session.clone());
    }
    let session = find(agent, id)?.0;
    *open = Some((agent.agent().to_owned(), session.clone()));
    Ok(session)
}

fn words(agent: &dyn AgentSessions, session: &Session) -> Words {
    let own = agent.words(session).unwrap_or_else(|why| {
        eprintln!(
            "ns: what the session {} says of itself could not be read: {why}",
            session.id
        );
        Words::default()
    });
    session.told.clone().or(own)
}

/// Whether a process works `session`; `None` where that cannot be told.
fn runs(agent: &dyn AgentSessions, session: &Session) -> Option<bool> {
    let places = places(agent.agent());
    let at_work = work::AtWork::of(agent, &places, std::slice::from_ref(session));
    at_work
        .runs(&session.id)
        .filter(|_| !session.paths.is_empty())
}

/// Where the session stands, and with that where the person can write to it.
fn standing(
    agent: &dyn AgentSessions,
    session: &Session,
    folder: Option<&str>,
    chat: &Chat,
    room: &ControlRoom,
) -> Value {
    let kind = |key: &str| value("SESSION_STANDINGS", key);
    if let Some(id) = chat.holding(agent.agent(), &session.id) {
        return json!({ "kind": kind("chat"), "sessionId": id });
    }
    match room.at_work(agent.agent(), &session.id) {
        Some(AtWork {
            shift: Some(shift), ..
        }) => json!({ "kind": kind("shift"), "shift": shift }),
        Some(work) => json!({
            "kind": kind("elsewhere"),
            "program": work.program,
            "isApplication": work.is_application,
        }),
        None => match runs(agent, session) {
            Some(true) => {
                json!({ "kind": kind("elsewhere"), "program": null, "isApplication": false })
            }
            Some(false) => json!({
                "kind": kind("ended"),
                "opens": agent.opens_again(session),
                "folderGone": folder.is_none_or(|folder| !Path::new(folder).holds_folder()),
            }),
            None => json!({ "kind": kind("unknown") }),
        },
    }
}

fn agent_of(key: &str) -> Result<&'static dyn AgentSessions, ShowError> {
    crate::system::agent_sessions::all()
        .iter()
        .find(|one| one.agent() == key)
        .map(AsRef::as_ref)
        .ok_or(ShowError::NotFound)
}

/// The part `which` of what was said in the session `id` of `agent`, with where the session stands.
///
/// # Errors
/// There is no such session, or its agent's folders cannot be read.
pub fn said(
    agent: &str,
    id: &str,
    which: Which,
    chat: &Chat,
    room: &ControlRoom,
) -> Result<Value, ShowError> {
    let agent = agent_of(agent)?;
    let session = session(agent, id, matches!(which, Which::After(_)))?;
    let words = words(agent, &session);
    let part = part(agent, &session, which).and_then(|read| {
        read.map_err(|why| {
            eprintln!(
                "ns: what was said in the session {id} of {} could not be read: {why}",
                agent.agent()
            );
        })
        .ok()
    });
    let mut projects = Projects::listed().map_err(ShowError::Failed)?;
    let folder = words.folder.as_deref();
    Ok(json!({
        "title": words.title,
        "folder": folder,
        "project": folder.map(|folder| projects.of(folder)),
        "standing": standing(agent, &session, folder, chat, room),
        "part": part.map(|part| json!({
            "events": part.events.iter().map(|(at, event)| json!({ "at": at, "event": event_json(event) })).collect::<Vec<_>>(),
            "before": part.before,
            "end": part.end,
            "afresh": part.afresh,
        })),
    }))
}

/// The connection of `agent` whose account keeps its settings in `settings`; `None` for the usual one.
fn connection_of(agent: &str, settings: Option<PathBuf>) -> Option<String> {
    let settings = settings?;
    accounts::added(agent)
        .into_iter()
        .find(|(_, folder)| *folder == settings)
        .map(|(id, _)| id)
}

/// Open the session `id` of `agent`, which has ended, as a chat of the app that goes on with it.
/// One that is a chat already is that chat.
///
/// # Errors
/// There is no such session, it runs, its folder is gone, or its agent does not take it up again.
pub fn open(agent: &str, id: &str, chat: &Chat, room: &ControlRoom) -> Result<Summary, OpenError> {
    let refused = |why| match why {
        ShowError::NotFound => OpenError::NotFound,
        ShowError::Failed(why) => OpenError::Failed(why),
    };
    let agent = agent_of(agent).map_err(refused)?;
    if let Some(held) = chat.holding(agent.agent(), id) {
        return chat.session(&held).map_err(OpenError::Chat);
    }
    let session = session(agent, id, false).map_err(refused)?;
    if room.at_work(agent.agent(), id).is_some() || runs(agent, &session) != Some(false) {
        return Err(OpenError::Running);
    }
    if !agent.opens_again(&session) {
        return Err(OpenError::NotOffered);
    }
    let words = words(agent, &session);
    let folder = words
        .folder
        .filter(|folder| Path::new(folder).holds_folder())
        .ok_or(OpenError::FolderGone)?;
    let last = part(agent, &session, Which::Last)
        .transpose()
        .map_err(|why| OpenError::Failed(why.to_string()))?
        .unwrap_or_default();
    let listed = projects::list().map_err(OpenError::Failed)?.1;
    chat.go_on_with(Carried {
        seat: Seat {
            host: agent.agent().to_owned(),
            connection: connection_of(agent.agent(), settings_of(agent.agent(), &session)),
            ..Seat::default()
        },
        session: session.id.clone(),
        project: projects::holder(&listed, &folder).map(|project| project.id.clone()),
        title: words.title,
        folder,
        said: last.events,
    })
    .map_err(OpenError::Chat)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};
    use serde_json::json;

    use super::{agent_of, read, Part, Which};

    const TIME: &str = "2026-12-20T09:00:00Z";

    /// The time of each thing said, in the order of the part.
    fn times(part: &Part) -> Vec<&str> {
        part.events.iter().map(|(at, _)| at.as_str()).collect()
    }

    #[test]
    fn a_packed_codex_session_is_read_back_from_its_end_to_its_beginning() {
        let codex = agent_of("codex").expect("Codex has an adapter");
        let said: Vec<String> = (0..300).map(|n| format!("{TIME}{n}")).collect();
        let lines: Vec<String> = said
            .iter()
            .map(|at| {
                let line = json!({ "timestamp": at, "type": "response_item", "payload": {
                    "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Swept" }],
                } });
                format!("{line}\n")
            })
            .collect();
        let folder = std::env::temp_dir().join(format!("ns-packed-said-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("rollout-2026-12-20T09-00-00-1111.jsonl.zst");
        let packed = compress_to_vec(lines.concat().as_bytes(), CompressionLevel::Fastest);
        fs::write(&file, &packed).expect("the record is written");

        let last = read(codex, &file, Which::Last).expect("it reads");
        assert_eq!(last.end, None, "nothing is added to a packed record");
        let before = last.before.as_deref().expect("there is more before");
        let first = read(codex, &file, Which::Before(before)).expect("it reads");
        assert_eq!(first.before, None);
        assert_eq!([times(&first), times(&last)].concat(), said);

        fs::write(&file, &packed[..packed.len() / 2]).expect("the record is cut");
        assert!(read(codex, &file, Which::Last).is_err());
        fs::remove_dir_all(&folder).expect("the folder goes");
    }
}
