//! What a person reads of a conversation: the list, one of them whole, its transcript and its last reply.

use std::collections::BTreeMap;

use nightshift_domain::chat::{self as domain, QUESTION_TOOL};
use serde_json::{json, Value};

use super::{Chat, ChatError, Summary};

impl Chat {
    /// Every session, newest first.
    #[must_use]
    pub fn list(&self) -> Vec<Summary> {
        let mut all: Vec<Summary> = self
            .lock()
            .values()
            .map(|l| l.stored.summary.clone())
            .collect();
        all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        all
    }

    /// The sessions as [`Self::list`] orders them, each with when it last changed where its events
    /// say so.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn listed(&self) -> Result<Vec<Value>, ChatError> {
        let last = self.with_store(|store| store.last_times())?;
        Ok(self
            .list()
            .iter()
            .map(|summary| {
                let mut told = summary.to_json();
                if let Some(at) = last.get(&summary.id) {
                    told["updatedAt"] = json!(at);
                }
                told
            })
            .collect())
    }

    /// The session.
    ///
    /// # Errors
    /// No such session.
    pub fn session(&self, id: &str) -> Result<Summary, ChatError> {
        self.lock()
            .get(id)
            .map(|l| l.stored.summary.clone())
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))
    }

    /// The session with its turns so far and whatever its agent waits on.
    ///
    /// # Errors
    /// No such session, or its transcript cannot be read.
    pub fn detail(&self, id: &str) -> Result<Value, ChatError> {
        let (summary, pending, thread) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let pending: Vec<Value> = l.pending.iter().map(|(rid, p)| {
                let questions = domain::questions_in(&p.input).filter(|_| p.tool == QUESTION_TOOL).map(|qs| json!(qs.iter().map(|q| json!({ "question": q.question, "options": q.options, "other": q.other })).collect::<Vec<_>>()));
                json!({ "requestId": rid, "tool": p.tool, "input": p.input, "questions": questions, "reason": p.reason.as_ref().map(domain::AskReason::to_json) })
            }).collect();
            (l.stored.summary.clone(), pending, l.thread.clone())
        };
        let entries: Vec<Value> = domain::parse_transcript(&self.read_transcript(id)?)
            .iter()
            .map(domain::Entry::to_json)
            .collect();
        // The events kept so far, then where the turn in hand stands: the page carries on from
        // `lastSeq`, and `partial` is the reply whose pieces it may have missed.
        let events: Vec<Value> = self
            .with_store(|store| store.events(id, 0))?
            .into_iter()
            .filter(|kept| kept.seq <= thread.seq)
            .map(|kept| {
                json!({
                    "seq": kept.seq,
                    "turn": kept.turn,
                    "at": kept.at,
                    "event": serde_json::from_str::<Value>(&kept.json).unwrap_or(Value::Null),
                })
            })
            .collect();
        Ok(json!({
            "session": summary.to_json(),
            "entries": entries,
            "pending": pending,
            "events": events,
            "lastSeq": thread.seq,
            "turn": thread.turn,
            "partial": thread.partial,
            "thinking": thread.thinking,
            "queue": self.line_view(id, &self.with_store(|store| store.line(id))?),
        }))
    }

    /// The session's Markdown transcript.
    ///
    /// # Errors
    /// No such session, or the transcript cannot be read.
    pub fn transcript(&self, id: &str) -> Result<String, ChatError> {
        self.session(id)?;
        self.read_transcript(id)
    }

    /// The agent's reply in the latest turn that has ended: its last whole message, or what the
    /// turn ended with when it gave none. A turn begun since has no reply yet.
    ///
    /// # Errors
    /// No such session, or the store cannot be read.
    pub fn last_reply(&self, id: &str) -> Result<String, ChatError> {
        self.session(id)?;
        let events: Vec<(i64, Value)> = self
            .with_store(|store| store.events(id, 0))?
            .iter()
            .filter_map(|e| Some((e.turn, serde_json::from_str(&e.json).ok()?)))
            .collect();
        let Some((turn, end)) = events.iter().rfind(|(_, e)| e["kind"] == "turn-end") else {
            return Ok(String::new());
        };
        let message = events
            .iter()
            .filter(|(of, _)| of == turn)
            .map(|(_, e)| e)
            .rfind(|e| e["kind"] == "message" && e["role"] == "assistant")
            .or(Some(end))
            .and_then(|e| e["text"].as_str())
            .unwrap_or_default();
        Ok(message.to_owned())
    }

    /// Every whole message of the agent, the latest first.
    ///
    /// # Errors
    /// No such session, or the store cannot be read.
    pub fn replies(&self, id: &str) -> Result<Vec<String>, ChatError> {
        self.session(id)?;
        let events = self.with_store(|store| store.events(id, 0))?;
        Ok(events
            .iter()
            .rev()
            .filter_map(|e| serde_json::from_str::<Value>(&e.json).ok())
            .filter(|e| e["kind"] == "message" && e["role"] == "assistant")
            .filter_map(|e| e["text"].as_str().map(str::to_owned))
            .collect())
    }

    /// The tokens the conversation has used, as far as its host has reported: every request
    /// counted when it reports that, else the room it takes now. `None` before any report.
    #[must_use]
    pub fn used_tokens(&self, id: &str) -> Option<u64> {
        let s = self.lock();
        let report = &s.get(id)?.thread.context;
        report
            .parts
            .iter()
            .find(|(name, _)| *name == "session-total")
            .map(|(_, tokens)| *tokens)
            .or(report.used)
    }

    /// How many conversations run an agent now, by host.
    #[must_use]
    pub fn running(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for l in self.lock().values().filter(|l| l.agent.is_some()) {
            *out.entry(l.stored.summary.host.clone()).or_insert(0) += 1;
        }
        out
    }
}
