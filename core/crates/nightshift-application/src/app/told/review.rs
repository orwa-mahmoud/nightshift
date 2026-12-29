//! A second model reads what agents are told and says what overlaps, contradicts or is outdated. It
//! works in a conversation of its own and changes nothing: each edit it proposes is made here, when
//! the person accepts it.

use std::path::{Path, PathBuf};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::chat::{Purpose, State};
use nightshift_domain::digest::sha256_hex;
use nightshift_domain::told::{Heard, Kind};
use nightshift_domain::told_review::{self as review, Edit, Passage, Text};
use serde_json::{json, Value};

use super::{files, length, read, settings, text_of, Listing, Talk, Told, ToldError};
use crate::app::chat::Chat;
use crate::app::contract::value;
use crate::host::hosts;
use crate::host_registry;
use crate::system::fs;
use crate::system::write;

/// The file the reviewer reads, and the one that keeps the texts as they were given.
const SHEET: &str = "texts.md";
const RECORD: &str = "review.json";

/// Whose list is reviewed.
#[derive(Debug, Clone)]
pub enum Of {
    Session(String),
    Shift {
        project: PathBuf,
        project_id: String,
        shift: String,
    },
}

/// What a review is to look at: the texts one agent has, or those of every agent in its project.
#[derive(Debug, Clone)]
pub struct Scope {
    pub of: Of,
    pub every_agent: bool,
}

/// One text under review with what the app needs to change it.
struct Reviewed {
    text: Text,
    host: String,
    kind: Kind,
}

impl Reviewed {
    fn to_json(&self) -> Value {
        json!({
            "path": self.text.path, "kind": self.text.kind, "agents": self.text.agents,
            "text": self.text.text, "canChange": self.text.can_change, "host": self.host,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let said = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let kind = said("kind")?;
        Some(Self {
            host: said("host")?,
            kind: Kind::of(&kind)?,
            text: Text {
                path: said("path")?,
                kind,
                agents: v
                    .get("agents")?
                    .as_array()?
                    .iter()
                    .filter_map(|a| a.as_str().map(str::to_owned))
                    .collect(),
                text: said("text")?,
                can_change: v.get("canChange")?.as_bool()?,
            },
        })
    }
}

/// A review as it is kept beside its conversation.
struct Record {
    texts: Vec<Reviewed>,
    /// The keys of the edits the person accepted.
    accepted: Vec<String>,
}

/// What an edit is known by: the place and the words it replaces, and its own.
fn key_of(texts: &[Text], edit: &Edit) -> String {
    let text = &texts[edit.at.text];
    sha256_hex(
        json!([text.path, edit.at.from, text.words(edit.at), edit.new])
            .to_string()
            .as_bytes(),
    )
}

/// What became of an edit, as the contract's `REVIEW_EDIT_STATES` names it.
fn standing(text: &Text, edit: &Edit, is_accepted: bool) -> &'static str {
    if is_accepted {
        return value("REVIEW_EDIT_STATES", "accepted");
    }
    let fits = text_of(Path::new(&text.path)).is_ok_and(|now| {
        review::replaced(&now, &text.words(edit.at), &edit.new, edit.at.from).is_some()
    });
    value("REVIEW_EDIT_STATES", if fits { "open" } else { "moved" })
}

impl Told {
    fn listing(&self, of: &Of) -> Result<Listing, ToldError> {
        match of {
            Of::Session(id) => self.listing_of_session(id),
            Of::Shift { project, shift, .. } => self.listing_of_shift(project, shift),
        }
    }

    /// The texts `scope` covers, each file once with every agent that is given it.
    fn texts(&self, scope: &Scope) -> Result<Vec<Reviewed>, ToldError> {
        let first = self.listing(&scope.of)?;
        let folder = first.folder.clone();
        let mut lists = vec![(first.host.clone(), first.entries)];
        if scope.every_agent {
            for host in hosts::names() {
                if first.host.as_deref() == Some(host) || !files::is_known(host) {
                    continue;
                }
                let talk = Talk {
                    host,
                    at: settings(None)?,
                    folder: folder.clone(),
                    record: None,
                };
                let entries = talk.entries(&Heard::default(), Vec::new());
                self.remember_all(host, &entries);
                lists.push((Some(host.to_owned()), entries));
            }
        }
        let mut seen: Vec<PathBuf> = Vec::new();
        let mut out: Vec<Reviewed> = Vec::new();
        for (host, entries) in lists {
            let Some(host) = host else { continue };
            let agent = host_registry::title(&host);
            for entry in entries {
                // The skills of plugins and of the agent itself are theirs to keep in order.
                let is_reviewed = match entry.kind {
                    Kind::Instructions | Kind::Memory => true,
                    Kind::Skill => entry.lock.is_none(),
                    Kind::Nightshift => false,
                };
                let Some(path) = entry.path.filter(|_| is_reviewed) else {
                    continue;
                };
                let file = fs::resolved_or_same(&path);
                if let Some(had) = seen.iter().position(|p| *p == file) {
                    let agents = &mut out[had].text.agents;
                    if !agents.contains(&agent) {
                        agents.push(agent.clone());
                    }
                    continue;
                }
                let Ok(text) = text_of(&path) else { continue };
                if text.trim().is_empty() {
                    continue;
                }
                seen.push(file);
                out.push(Reviewed {
                    text: Text {
                        path: path.display().to_string(),
                        kind: entry.kind.key().to_owned(),
                        agents: vec![agent.clone()],
                        text,
                        can_change: entry.lock.is_none(),
                    },
                    host: host.clone(),
                    kind: entry.kind,
                });
            }
        }
        Ok(out)
    }

    /// How much a review of `scope` gives its reader on `host`, as the contract's `ReviewSize`.
    ///
    /// # Errors
    /// No such conversation or shift, or its records cannot be read.
    pub fn review_size(&self, scope: &Scope, host: &str) -> Result<Value, ToldError> {
        let texts: Vec<Text> = self.texts(scope)?.into_iter().map(|t| t.text).collect();
        Ok(json!({
            "texts": texts.len(), "tokens": files::tokens(host, length(&review::sheet(&texts))),
        }))
    }

    /// Start a review of `scope` by the agent of `seat`: its conversation, called `title`. What it
    /// finds is said in the language with the code `language`.
    ///
    /// # Errors
    /// No such conversation or shift, nothing to review, or the reviewer cannot start.
    pub fn review(
        &self,
        scope: &Scope,
        seat: &Seat,
        title: &str,
        language: &str,
    ) -> Result<String, ToldError> {
        let reviewed = self.texts(scope)?;
        if reviewed.is_empty() {
            return Err(ToldError::Invalid("there is no text to review".to_owned()));
        }
        let project = match &scope.of {
            Of::Session(id) => self.chat.session(id)?.project_id,
            Of::Shift { project_id, .. } => Some(project_id.clone()),
        };
        let session = self.chat.start_audit(seat, project, title)?;
        let folder = self.chat.attachments_folder(&session.id);
        let texts: Vec<Text> = reviewed.iter().map(|r| r.text.clone()).collect();
        fs::create_dir_all(&folder).map_err(|e| not_kept(&folder, &e))?;
        let sheet = folder.join(SHEET);
        write::replace_private(&sheet, &review::sheet(&texts)).map_err(|e| not_kept(&sheet, &e))?;
        self.keep_review(
            &session.id,
            &Record {
                texts: reviewed,
                accepted: Vec::new(),
            },
        )?;
        let looks_in = Chat::reviewed_folder(&session);
        self.chat.send(
            &session.id,
            &review::request(
                &sheet.display().to_string(),
                texts.len(),
                looks_in.map(|f| f.display().to_string()).as_deref(),
                language,
            ),
        )?;
        Ok(session.id)
    }

    fn keep_review(&self, id: &str, record: &Record) -> Result<(), ToldError> {
        let path = self.chat.attachments_folder(id).join(RECORD);
        let texts: Vec<Value> = record.texts.iter().map(Reviewed::to_json).collect();
        let kept = json!({ "texts": texts, "accepted": record.accepted });
        write::replace_private(&path, &kept.to_string()).map_err(|e| not_kept(&path, &e))
    }

    fn kept_review(&self, id: &str) -> Result<Record, ToldError> {
        if self.chat.session(id)?.purpose != Purpose::Audit {
            return Err(ToldError::NotFound);
        }
        let path = self.chat.attachments_folder(id).join(RECORD);
        let damaged = || ToldError::Unreadable(format!("{} is not a review", path.display()));
        let kept: Value = serde_json::from_str(&read(&path)?).map_err(|_| damaged())?;
        let list = |key: &str| kept.get(key).and_then(Value::as_array).ok_or_else(damaged);
        let texts = list("texts")?
            .iter()
            .map(Reviewed::from_json)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(damaged)?;
        let accepted = list("accepted")?
            .iter()
            .filter_map(|k| k.as_str().map(str::to_owned))
            .collect();
        Ok(Record { texts, accepted })
    }

    /// The findings of the conversation `id`: those of its latest reply that gives any.
    fn found(&self, id: &str, texts: &[Text]) -> Result<Option<Vec<review::Finding>>, ToldError> {
        Ok(self
            .chat
            .replies(id)?
            .iter()
            .find_map(|reply| review::findings(reply, texts)))
    }

    /// The review of the conversation `id`, as the contract's `ReviewResponse`.
    ///
    /// # Errors
    /// No such review, or its records cannot be read.
    pub fn review_of(&self, id: &str) -> Result<Value, ToldError> {
        let record = self.kept_review(id)?;
        let is_reading = matches!(
            self.chat.session(id)?.state,
            State::Working | State::Starting
        );
        let texts: Vec<Text> = record.texts.iter().map(|r| r.text.clone()).collect();
        let found = self.found(id, &texts)?;
        let place = |at: Passage| {
            let text = &texts[at.text];
            json!({ "path": text.path, "from": at.from, "to": at.to, "words": text.words(at) })
        };
        let findings: Vec<Value> = found
            .iter()
            .flatten()
            .map(|finding| {
                let edits: Vec<Value> = finding
                    .edits
                    .iter()
                    .map(|edit| {
                        let text = &texts[edit.at.text];
                        let key = key_of(&texts, edit);
                        let is_accepted = record.accepted.contains(&key);
                        let mut said = place(edit.at);
                        said["state"] = json!(standing(text, edit, is_accepted));
                        said["key"] = json!(key);
                        said["new"] = json!(edit.new);
                        said["deletesFile"] = json!(text.is_emptied_by(edit));
                        said
                    })
                    .collect();
                let places: Vec<Value> = finding.places.iter().map(|at| place(*at)).collect();
                json!({ "about": finding.about.key(), "says": finding.says, "places": places, "edits": edits })
            })
            .collect();
        let state = match (is_reading, found.is_some()) {
            (true, _) => "reading",
            (false, true) => "done",
            (false, false) => "nothing",
        };
        let state = value("REVIEW_STATES", state);
        Ok(json!({ "state": state, "texts": texts.len(), "findings": findings }))
    }

    /// Make the edit `key` of the review `id`, on the file as it is now.
    ///
    /// # Errors
    /// No such review or edit, the lines it replaces are not there any more, or the file cannot be
    /// written.
    pub fn accept(&self, id: &str, key: &str) -> Result<Value, ToldError> {
        let mut record = self.kept_review(id)?;
        let texts: Vec<Text> = record.texts.iter().map(|r| r.text.clone()).collect();
        let edit = self
            .found(id, &texts)?
            .into_iter()
            .flatten()
            .flat_map(|finding| finding.edits)
            .find(|edit| key_of(&texts, edit) == key)
            .ok_or(ToldError::NotFound)?;
        let text = &texts[edit.at.text];
        if !record.accepted.iter().any(|had| had == key) {
            let of = &record.texts[edit.at.text];
            // The app may have been started again since the lists named the file.
            self.remember(Path::new(&text.path), &of.host, of.kind, None);
            let now = read(Path::new(&text.path))?;
            if text.is_emptied_by(&edit) {
                if now != text.text {
                    return Err(ToldError::Changed);
                }
                self.delete(&text.path)?;
            } else {
                let new = review::replaced(&now, &text.words(edit.at), &edit.new, edit.at.from)
                    .ok_or(ToldError::Changed)?;
                self.save(&text.path, &new, &now)?;
            }
            record.accepted.push(key.to_owned());
            self.keep_review(id, &record)?;
        }
        self.review_of(id)
    }
}

fn not_kept(path: &Path, e: &std::io::Error) -> ToldError {
    ToldError::Unreadable(format!("writing {} failed: {e}", path.display()))
}
