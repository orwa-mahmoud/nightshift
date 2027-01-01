//! A conversation of the app that goes on with a session an agent held elsewhere.

use super::{domain, Chat, ChatError, Event, Purpose, Seat, Summary, Value};
use crate::system::app_store::KeptEvent;
use crate::system::clock;

/// A session of an agent, to go on with as a conversation of the app.
pub(in crate::app) struct Carried {
    pub seat: Seat,
    /// The agent's own id of it.
    pub session: String,
    /// The folder it worked in, where its agent finds it again.
    pub folder: String,
    pub project: Option<String>,
    pub title: Option<String>,
    /// The last that was said in it, each with when.
    pub said: Vec<(String, Event)>,
}

impl Chat {
    /// The conversation of the app whose agent holds its own session `session` of `host`.
    pub(in crate::app) fn holding(&self, host: &str, session: &str) -> Option<String> {
        self.lock()
            .values()
            .find(|live| {
                live.stored.summary.host == host
                    && live.stored.host_session.as_deref() == Some(session)
            })
            .map(|live| live.stored.summary.id.clone())
    }

    /// A conversation that goes on with `carried`. It shows the last that was said there, and an agent
    /// that has the session no longer is told that.
    ///
    /// # Errors
    /// The agent offers no chat, or the conversation cannot be kept.
    pub(in crate::app) fn go_on_with(&self, carried: Carried) -> Result<Summary, ChatError> {
        Self::check_seat(&carried.seat).map_err(ChatError::Invalid)?;
        let host = carried.seat.host.clone();
        let new = self.open(&carried.seat, Purpose::Continued, carried.project, None)?;
        let now = clock::utc_millis();
        let mut events: Vec<(String, Event)> = carried
            .said
            .into_iter()
            .map(|(at, event)| (if at.is_empty() { now.clone() } else { at }, event))
            .collect();
        // What was still running there runs no more.
        events.push((
            now,
            Event::TurnEnd {
                is_error: false,
                text: String::new(),
            },
        ));
        let transcript: String = events
            .iter()
            .map(|(at, event)| domain::transcript_lines(event, at, &host))
            .collect();
        let mut turn = 0;
        let kept: Vec<KeptEvent> = events
            .iter()
            .zip(1..)
            .map(|((at, event), seq)| {
                turn += i64::from(matches!(
                    event,
                    Event::Message {
                        assistant: false,
                        ..
                    }
                ));
                let told: Value = Self::event_json(event);
                KeptEvent {
                    seq,
                    turn,
                    at: at.clone(),
                    json: told.to_string(),
                }
            })
            .collect();
        self.with_store(|store| {
            kept.iter()
                .try_for_each(|event| store.append_event(&new.id, event))?;
            store.append_transcript(&new.id, &transcript)
        })?;
        let stored = {
            let mut all = self.lock();
            let live = all
                .get_mut(&new.id)
                .ok_or_else(|| ChatError::Unknown(new.id.clone()))?;
            live.thread.seq = kept.last().map_or(0, |event| event.seq);
            live.thread.turn = turn;
            live.stored.host_session = Some(carried.session);
            live.stored.cwd = carried.folder;
            live.stored.clone()
        };
        self.save(&stored)?;
        if let Some(title) = carried.title {
            self.entitle(&new.id, &title)?;
        }
        self.session(&new.id)
    }
}
