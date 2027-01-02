//! Starting a conversation again from one of its earlier messages, with what was said up to it.

use super::{domain, Applied, Chat, ChatError, Event, Purpose, Seat, Summary, Value};

impl Chat {
    /// Carry the conversation on from one of the person's earlier messages, with `text` in its
    /// place, as a conversation of its own; the one rewound stays as it is. Only what was said
    /// is carried: nothing on disk is put back, no tool call runs again, and the agent of the
    /// conversation rewound is left alone. Where the host forks, its own conversation is forked
    /// through the turn before that message; otherwise the new one is told what had been said
    /// up to it. Answers the new session and which of the two it was.
    ///
    /// # Errors
    /// No such session or message, a session bound to a shift, or a record that cannot be kept.
    pub fn rewind(
        &self,
        id: &str,
        seq: i64,
        text: &str,
    ) -> Result<(Summary, &'static str), ChatError> {
        if text.trim().is_empty() {
            return Err(ChatError::Invalid("a message needs some text".into()));
        }
        let (from, host_session, character, cwd) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                l.stored.summary.clone(),
                l.stored.host_session.clone(),
                l.stored.character.clone(),
                l.stored.cwd.clone(),
            )
        };
        if from.purpose == Purpose::Shift {
            // A second conversation on a shift would be a second agent on the same shift.
            return Err(ChatError::Invalid(
                "a conversation with a shift's agent is not rewound: the shift has one Coordinator, and its work is not undone by a conversation".into(),
            ));
        }
        let events = self.with_store(|store| store.events(id, 0))?;
        let parsed = |kept: &crate::system::app_store::KeptEvent| {
            serde_json::from_str::<Value>(&kept.json).unwrap_or(Value::Null)
        };
        let is_person = |v: &Value| v["kind"] == "message" && v["role"] == "user";
        if !events.iter().any(|k| k.seq == seq && is_person(&parsed(k))) {
            return Err(ChatError::Invalid(format!(
                "message {seq} is not one of the person's messages in this conversation"
            )));
        }
        let earlier: Vec<_> = events.iter().filter(|k| k.seq < seq).collect();
        let before: Vec<Value> = earlier.iter().copied().map(parsed).collect();
        let said_before = before.iter().filter(|v| is_person(v)).count();
        // The host's own fork is used only when the whole conversation ran on this host: a move
        // after that message too leaves its turns in a conversation the host no longer resumes.
        let moved = events.iter().map(parsed).any(|v| moves_host(&v));
        let fork = host_session
            .filter(|_| !moved && crate::host_registry::chat_forks(&from.host))
            .zip(last_host_turn(&before));
        let how = if fork.is_some() { "fork" } else { "history" };
        let seat = Seat {
            host: from.host.clone(),
            connection: from.connection.clone(),
            model: from.model.clone(),
            effort: from.effort.clone(),
        };
        let new = self.open(&seat, from.purpose, from.project_id.clone(), None)?;
        if from.purpose == Purpose::Audit {
            self.copy_review(id, &new.id)?;
        }
        // The new conversation shows, and is told, what came before the message.
        let carried = domain::transcript_before(&self.read_transcript(id)?, said_before);
        self.with_store(|store| {
            earlier
                .iter()
                .try_for_each(|kept| store.append_event(&new.id, kept))?;
            if carried.is_empty() {
                Ok(())
            } else {
                store.append_transcript(&new.id, &carried)
            }
        })?;
        let book = self.book()?;
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(&new.id)
                .ok_or_else(|| ChatError::Unknown(new.id.clone()))?;
            l.thread.seq = earlier.last().map_or(0, |k| k.seq);
            l.thread.turn = earlier.last().map_or(0, |k| k.turn);
            if from.purpose == Purpose::Continued {
                // It works where the session it goes on with did, which its project does not tell.
                l.stored.cwd = cwd;
            }
            l.stored.summary.ask_before = from.ask_before;
            l.stored.summary.skills = from.skills;
            l.stored.character = character;
            l.stored.summary.character = Applied::of(l.stored.character(&book));
            if let Some((session, turn)) = fork {
                l.stored.host_session = Some(session);
                l.stored.fork = Some(turn);
            }
            l.stored.clone()
        };
        self.save(&stored)?;
        self.record(
            &new.id,
            &Event::Rewound {
                from: id.to_owned(),
                how,
            },
        );
        // The new conversation exists whether or not its agent starts; a failure to start is in
        // its thread, where the person sees it.
        if let Err(e) = self.send(&new.id, text) {
            eprintln!(
                "ns ui: the conversation {} rewound from {id} did not start: {e:?}",
                new.id
            );
        }
        Ok((self.session(&new.id)?, how))
    }

    /// What an agent taking over a shift session is told: the short handoff made from the shift's
    /// own files. `None` when the shift can no longer be found, and the agent then starts with the
    /// session's instructions alone.
    pub(super) fn shift_handoff(folder: &str, shift_id: &str) -> Option<String> {
        let project = std::path::Path::new(folder);
        let name = crate::app::shifts::action_name(project, shift_id).ok()?;
        let site = crate::project::site::Site::open(project, Some(name)).ok()?;
        Some(crate::shift::handoff::brief(&site))
    }
}

/// Whether `event` moved the conversation to another host, or to another connection of its own.
fn moves_host(event: &Value) -> bool {
    event["kind"] == "switch" && matches!(event["what"].as_str(), Some("host" | "connection"))
}

/// The host's own name for the last turn in `events`, which a fork is made through.
fn last_host_turn(events: &[Value]) -> Option<String> {
    let turn = events.iter().rfind(|v| v["kind"] == "host-turn")?;
    turn["id"].as_str().map(str::to_owned)
}
