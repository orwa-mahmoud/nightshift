//! A person's message on its way to the agent: the turn it takes, what the agent is told before it, and what is kept of it.

use std::path::PathBuf;

use crate::rules::owner_request;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::character::{self, Acting, Applied};
use nightshift_domain::chat::{self as domain, Event, Purpose, State};
use nightshift_domain::owner_request::Since;
use nightshift_domain::told_review;
use serde_json::Value;

use super::{Chat, ChatError};

impl Chat {
    /// Settle who acts in the conversation from the message about to go: when it is not the
    /// character the conversation last recorded, under the same name, the change is recorded
    /// with the host and model it happens on. Answers what the agent is told before the
    /// message: the character's brief when it changed, or when `afresh` the agent starts the
    /// conversation without its own memory of it; the release from the last character when it
    /// changed to none; nothing otherwise. The seat and the agent's rights are not touched.
    pub(super) fn act(&self, id: &str, afresh: bool) -> Result<Option<String>, ChatError> {
        let book = self.book()?;
        let (found, host, model) = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let found = l.stored.character(&book);
            l.stored.summary.character = Applied::of(found);
            (
                found.map(|(c, _)| c.clone()),
                l.stored.summary.host.clone(),
                l.stored.summary.model.clone(),
            )
        };
        let now = Acting {
            character: found.as_ref().map(|c| c.id.clone()),
            name: found.as_ref().map(|c| c.name.clone()),
            host,
            model,
        };
        let last = self
            .with_store(|store| store.last_event_of(id, character::EVENT_KIND))?
            .map(|json| {
                serde_json::from_str::<Value>(&json)
                    .ok()
                    .and_then(|v| Acting::from_json(&v))
                    .ok_or_else(|| {
                        ChatError::Store(format!(
                            "a character event of the conversation {id} cannot be read: {json}"
                        ))
                    })
            })
            .transpose()?;
        // A conversation that never recorded one has acted as no character.
        let changed = last
            .as_ref()
            .map_or(now.character.is_some(), |was| !was.same_character(&now));
        if changed {
            self.record(id, &Event::Character(now));
            return match &found {
                None => Ok(Some(character::NO_CHARACTER.to_owned())),
                Some(c) => self.brief_of(c).map(Some),
            };
        }
        found
            .filter(|_| afresh)
            .as_ref()
            .map(|c| self.brief_of(c))
            .transpose()
    }

    /// The texts a reviewer is given, for an agent that does not have them yet; `None` for any other
    /// conversation.
    pub(super) fn under_review(&self, id: &str) -> Result<Option<String>, ChatError> {
        if self.session(id)?.purpose != Purpose::Audit {
            return Ok(None);
        }
        let sheet = self.sheet_file(id);
        crate::system::fs::read_to_string(&sheet)
            .map(|texts| Some(told_review::material(&texts)))
            .map_err(|e| {
                ChatError::Store(format!(
                    "the texts under review in {} could not be read: {e}",
                    sheet.display()
                ))
            })
    }

    /// `outgoing` as the agent is handed it: `brief` first, when there is one.
    pub(super) fn briefed(outgoing: &Outgoing, brief: Option<&str>) -> Outgoing {
        let mut handed = outgoing.clone();
        if let Some(b) = brief {
            handed.text = if outgoing.text.trim().is_empty() {
                b.to_owned()
            } else {
                format!("{b}\n\n{}", outgoing.text)
            };
        }
        handed
    }

    /// Send the person's message, starting or resuming the session's agent when it is not running.
    ///
    /// # Errors
    /// No such session, an empty message, or the agent cannot start.
    pub fn send(&self, id: &str, text: &str) -> Result<(), ChatError> {
        self.send_with(id, text, &[])
    }

    /// [`Chat::send`], with the attachments the message carries. Each is checked and weighed
    /// against the agent first: a message with one that cannot go is refused whole, before
    /// anything of it reaches the conversation.
    ///
    /// # Errors
    /// As [`Chat::send`]; and an attachment that is gone or that the agent cannot take.
    pub fn send_with(&self, id: &str, text: &str, attachments: &[String]) -> Result<(), ChatError> {
        Self::has_content(text, attachments)?;
        let outgoing = self.outgoing(id, text, attachments)?;
        self.retitle(id, text)?;
        self.hand_over(id, &outgoing, true)
    }

    /// Hand `outgoing` to the conversation's agent as its next turn, starting or resuming it when
    /// it is not running. `by_person` marks a message of the person's, which enters the
    /// conversation; the app's own word to the agent does not.
    pub(super) fn hand_over(
        &self,
        id: &str,
        outgoing: &Outgoing,
        by_person: bool,
    ) -> Result<(), ChatError> {
        self.take_turn(id)?;
        let handed = self.begin_turn(id, outgoing, by_person);
        if handed.is_err() {
            self.let_turn_go(id);
        }
        handed
    }

    /// [`Chat::hand_over`], once this app holds the conversation's turn.
    fn begin_turn(&self, id: &str, outgoing: &Outgoing, by_person: bool) -> Result<(), ChatError> {
        let (running, has_conversation, bound) = {
            let s = self.lock();
            let live = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                live.agent.is_some(),
                live.stored.host_session.is_some(),
                live.stored
                    .summary
                    .shift_id
                    .clone()
                    .map(|shift| (live.stored.cwd.clone(), shift)),
            )
        };
        let needs_handoff = !running && !has_conversation;
        let handoff = match (running, bound) {
            (true, _) => None,
            // A session bound to a shift starts over from that shift's records. What was said in
            // the conversation stays on the person's screen and goes to no other agent.
            (false, Some((folder, shift))) => Self::shift_handoff(&folder, &shift),
            (false, None) => domain::handoff(
                &self.read_transcript(id)?,
                crate::app::settings::handoff_chars(&self.person_settings()?),
            ),
        };
        let untold = {
            let mut s = self.lock();
            let live = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            if needs_handoff {
                live.handoff = handoff;
            } else if !running {
                live.resending = Some((outgoing.clone(), handoff));
            }
            std::mem::take(&mut live.untold)
        };
        // An agent that starts over is told the rest of the conversation, the stopped turn included.
        let stopped = if running || needs_handoff {
            None
        } else {
            self.stopped_turn(id)?
        };
        // The host may not have kept the message the texts went with, when its turn was stopped.
        let under_review = if needs_handoff || stopped.is_some() {
            self.under_review(id)?
        } else {
            None
        };
        let brief = [
            under_review,
            self.act(id, needs_handoff)?,
            self.tell_skills(id, needs_handoff)?,
            stopped,
        ]
        .into_iter()
        .flatten()
        .chain(untold)
        .reduce(|first, next| format!("{first}\n\n{next}"));
        if by_person {
            self.record_message(id, outgoing);
        } else if let Some(live) = self.lock().get_mut(id) {
            live.thread.begin();
        }
        // The lock is let go before a launch, which takes it again.
        let running = self.lock().get(id).and_then(|l| l.agent.clone());
        let agent = match running {
            Some(a) => a,
            None => self.launch(id)?,
        };
        self.set_state(id, State::Working);
        agent.send(&Self::briefed(outgoing, brief.as_deref()));
        Ok(())
    }

    /// Hear a yes of the app's own chat, when signing is on and the send was the person's.
    pub(super) fn hear_sign(&self, id: &str, text: &str, by_person: bool) {
        if !crate::project::person::signing_on() || !by_person {
            return;
        }
        let folder = self
            .lock()
            .get(id)
            .filter(|l| l.unattended.is_none() && l.stored.summary.project_id.is_some())
            .map(|l| PathBuf::from(&l.stored.cwd));
        let site = folder
            .and_then(|f| crate::project::workspace::workspace_root(&f).ok())
            .and_then(|w| crate::project::site::Site::open(&w, None).ok())
            .filter(|site| site.path("sign-asks").is_some());
        if let Some(site) = site {
            let talk = owner_request::chat(id);
            let Some(at) = crate::attestation::shown_at(&site, &talk) else {
                return;
            };
            let wrote = self.agent_wrote(id, Since { at, record: 0 });
            crate::attestation::on_app_message(&site, &talk, text, true, wrote.as_deref());
        }
    }

    /// Keep what the person wrote as the proof of a change of an armed shift it may ask for.
    fn keep_request(&self, id: &str, text: &str) {
        let folder = self
            .lock()
            .get(id)
            .filter(|l| l.unattended.is_none() && l.stored.summary.project_id.is_some())
            .map(|l| PathBuf::from(&l.stored.cwd));
        let site = folder
            .and_then(|f| crate::project::workspace::workspace_root(&f).ok())
            .and_then(|w| crate::project::site::Site::open(&w, None).ok())
            .filter(|site| site.path("owner-requests").is_some());
        if let Some(site) = site {
            let wrote = |since: Since| self.agent_wrote(id, since);
            let last = self.with_store(|store| store.last_event(id));
            let reached = last.map_or(0, |(seq, _)| seq.unsigned_abs());
            let talk = owner_request::chat(id);
            if let Err(e) = owner_request::keep(&site, &talk, text, false, reached, wrote) {
                eprintln!("ns ui: the message of the conversation {id} was not kept, so it proves no change of a shift's rules or deadline: {e}");
            }
        }
    }

    /// All the agent wrote in the conversation from `since` on, what it is writing now included; `None` when that cannot be read.
    fn agent_wrote(&self, id: &str, since: Since) -> Option<String> {
        let now = self.lock().get(id)?.thread.partial.clone();
        let reached = i64::try_from(since.record).ok()?;
        let events = self.with_store(|store| store.events(id, reached)).ok()?;
        let mut wrote: Vec<String> = events
            .iter()
            .filter(|e| crate::system::clock::parse_moment(&e.at).is_ok_and(|at| at >= since.at))
            .filter_map(|e| serde_json::from_str::<Value>(&e.json).ok())
            .filter(|e| e["kind"] == "message" && e["role"] == "assistant")
            .filter_map(|e| e["text"].as_str().map(str::to_owned))
            .collect();
        wrote.push(now);
        Some(wrote.join("\n"))
    }

    /// The person's message enters the conversation: its words, then what it carries.
    pub(super) fn record_message(&self, id: &str, outgoing: &Outgoing) {
        self.keep_request(id, &outgoing.text);
        self.record(
            id,
            &Event::Message {
                assistant: false,
                text: outgoing.text.clone(),
            },
        );
        if !outgoing.attachments.is_empty() {
            let mut kept = outgoing.attachments.clone();
            // The conversation keeps how each piece went, never the image itself.
            for g in &mut kept {
                g.data = None;
            }
            self.record(id, &Event::Attached(kept));
        }
    }

    /// What an agent is told of the conversation's latest turn when it was stopped before its reply
    /// was whole: hosts keep no unfinished reply, and some not even the message it answered.
    /// `None` for a turn that ended, and for a reply the host handed over, and so kept, itself.
    fn stopped_turn(&self, id: &str) -> Result<Option<String>, ChatError> {
        let turn = self
            .lock()
            .get(id)
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))?
            .thread
            .turn;
        let events: Vec<Value> = self
            .with_store(|store| store.events(id, 0))?
            .iter()
            .filter(|e| e.turn == turn)
            .filter_map(|e| serde_json::from_str(&e.json).ok())
            .collect();
        let text = |e: &Value| e["text"].as_str().unwrap_or_default().to_owned();
        let said = |role: &str| {
            events
                .iter()
                .find(|e| e["kind"] == "message" && e["role"] == role)
                .map(text)
        };
        let Some(cut) = events.iter().find(|e| e["kind"] == "interrupted").map(text) else {
            return Ok(None);
        };
        if cut.trim().is_empty() && said("assistant").is_some() {
            return Ok(None);
        }
        Ok(said("user").map(|asked| domain::stopped_turn(&asked, &cut)))
    }
}
