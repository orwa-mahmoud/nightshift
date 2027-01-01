//! Claude Code: a transcript for each session in a folder for each project, a folder of the same name
//! for what the session printed and its subagents, and more under its id beside them.

use std::io;
use std::path::PathBuf;

use nightshift_domain::agent_sessions::{id_at_start, is_id};
use nightshift_domain::chat::Event;
use nightshift_domain::ports::agent_sessions::{
    AgentSessions, Found, Places, Session, Words, Worker,
};
use nightshift_domain::said;
use serde_json::Value;

use super::{asked, beginning, end, entries, json, text, Gathered};

const TRANSCRIPT: &str = ".jsonl";
/// The folders beside the projects that keep something of a session under its id.
const BESIDE: [&str; 6] = [
    "file-history",
    "session-env",
    "uploads",
    "tasks",
    "todos",
    "debug",
];

pub struct Claude;

impl AgentSessions for Claude {
    fn agent(&self) -> &'static str {
        "claude"
    }

    fn find(&self, places: &Places) -> io::Result<Option<Found>> {
        let mut gathered = Gathered::default();
        let (mut installed, mut there, mut unknown) = (false, 0, 0);
        for settings in &places.settings {
            installed |= settings.is_dir();
            let Some(projects) = entries(&settings.join("projects"))? else {
                continue;
            };
            there += 1;
            for project in projects.iter().filter(|entry| entry.is_folder) {
                for entry in entries(&project.path)?.into_iter().flatten() {
                    let Some(id) = id_at_start(&entry.name) else {
                        unknown += usize::from(entry.name.ends_with(TRANSCRIPT));
                        continue;
                    };
                    let session = gathered.session(id);
                    if entry.name.strip_suffix(TRANSCRIPT).is_some_and(is_id) {
                        // One that moved between projects left a copy behind, and goes on in the other.
                        let newest = session
                            .record
                            .take()
                            .into_iter()
                            .chain([entry.path.clone()])
                            .max_by_key(|at| at.metadata().and_then(|of| of.modified()).ok());
                        session.record = newest;
                    }
                    session.paths.push(entry.path);
                }
            }
            for beside in BESIDE {
                gathered.add_beside(&settings.join(beside))?;
            }
        }
        // The note that an application let a session go outlives the session.
        let is_kept = |session: &Session| {
            session.record.is_some() || session.paths.iter().any(|path| path.is_dir())
        };
        Ok(installed.then(|| Found {
            sessions: gathered.sessions().into_iter().filter(is_kept).collect(),
            stores: Vec::new(),
            places: there,
            unknown,
            missed: Vec::new(),
        }))
    }

    fn transcript(&self, session: &Session) -> Option<PathBuf> {
        session.record.clone()
    }

    fn said(&self, line: &Value, _at: u64) -> Vec<Event> {
        said::claude(line)
    }

    fn opens_again(&self, _session: &Session) -> bool {
        true
    }

    fn words(&self, session: &Session) -> io::Result<Words> {
        let mut words = Words {
            title: session
                .paths
                .iter()
                .find_map(|path| text(&json(&path.join("custom-title.json"))?, "/customTitle")),
            ..Words::default()
        };
        let Some(record) = &session.record else {
            return Ok(words);
        };
        if words.title.is_none() {
            let titles = ["/customTitle", "/aiTitle"];
            words.title =
                end(record)?.find_map(|line| titles.iter().find_map(|at| text(&line, at)));
        }
        for line in beginning(record)? {
            if words.folder.is_none() {
                words.folder = text(&line, "/relocatedCwd").or_else(|| text(&line, "/cwd"));
            }
            if words.title.is_none() && line["type"] == "user" && line["isMeta"] != true {
                words.title = asked(&line["message"]["content"]);
            }
            if words.title.is_some() && words.folder.is_some() {
                break;
            }
        }
        Ok(words)
    }

    fn workers(&self, places: &Places) -> Option<Vec<Worker>> {
        let noted = places
            .settings
            .iter()
            .filter_map(|settings| entries(&settings.join("sessions")).ok()?)
            .flatten()
            .filter_map(|entry| {
                let noted = json(&entry.path)?;
                Some(Worker {
                    session: text(&noted, "/sessionId")?,
                    pid: noted["pid"].as_u64()?.to_string(),
                    start: text(&noted, "/procStart").unwrap_or_default(),
                })
            })
            .collect();
        Some(noted)
    }
}
