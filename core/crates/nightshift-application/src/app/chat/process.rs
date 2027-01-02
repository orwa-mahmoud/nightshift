//! Running a conversation's agent: launching its process, its hooks, what happens when it exits, and its questions to the person and their answers.

use crate::host::hosts;
use crate::installed::installs;
use crate::rules::owner_request;

use std::sync::mpsc;

use crate::app::connectors;

use super::{
    domain, folder_for, number, text, value, values, Agent, Answer, Arc, Chat, ChatError, Event,
    Hooks, Launch, Path, PathBuf, Pending, Purpose, State, Summary, Value, ASSISTANT_FOLDER,
    QUESTION_TOOL, REVIEWER_FOLDER,
};

/// What an agent with no one to ask is told when it asks: the action is refused, and the work goes on.
const UNATTENDED_REFUSAL: &str = "No one is here to answer: this conversation works unattended, so the action is refused. Carry on without it, and record what was refused and why.";

/// Where the skills of `host`'s installed copy are, for a host whose conversations do not load them.
fn skills_to_read(host: &str) -> Option<String> {
    if hosts::field(host, "CHAT_SKILLS").as_deref() == Some("1") {
        return None;
    }
    let folder = installs::current(host)?.join("skills");
    Some(domain::skills_in(&folder.display().to_string()))
}

/// Where the agent of a conversation that takes files out of Git finds the page it follows. A copy
/// removed since is said on stderr, and the agent is told its task without the place.
fn places_to_read(summary: &Summary) -> Option<String> {
    if summary.purpose != Purpose::Untrack {
        return None;
    }
    crate::app::sharing::places_for(&summary.host)
        .map_err(|why| {
            eprintln!("ns ui: where Nightshift's page on Git is could not be told: {why:?}");
        })
        .ok()
}

impl Chat {
    /// What the agent of the conversation `summary` is told as it starts, before any message.
    pub(super) fn instructions_for(summary: &Summary, is_scheduled: bool) -> String {
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        let server = text("MCP_SERVER_NAME");
        if summary.purpose == Purpose::Audit {
            return domain::instructions(summary.purpose, name.as_deref(), server);
        }
        let purpose = if is_scheduled {
            domain::scheduled_instructions(name.as_deref(), server)
        } else {
            domain::instructions(summary.purpose, name.as_deref(), server)
        };
        [
            Some(purpose),
            places_to_read(summary),
            skills_to_read(&summary.host),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n")
    }

    /// The folder the agent of `summary` works in, kept as `cwd`, and those it reads besides: what the
    /// person attaches, and the files of a chosen skill where the skill is. A reviewer reads no file,
    /// and a review kept from a folder that held more goes on in the reviewers' own.
    fn folders_of(
        &self,
        summary: &Summary,
        cwd: String,
    ) -> Result<(String, Vec<PathBuf>), ChatError> {
        if summary.purpose == Purpose::Audit {
            return Ok((self.own_folder(REVIEWER_FOLDER)?, Vec::new()));
        }
        let read_dirs = std::iter::once(self.attachments_folder(&summary.id))
            .chain(self.chosen_folders(&summary.skills)?)
            .collect();
        Ok((cwd, read_dirs))
    }

    pub(super) fn launch(&self, id: &str) -> Result<Arc<dyn Agent>, ChatError> {
        let (summary, cwd, resume, token, handoff, fork, unattended) = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                l.stored.summary.clone(),
                l.stored.cwd.clone(),
                l.stored.host_session.clone(),
                l.token.clone(),
                l.handoff.clone(),
                // Asked for until the host has made it: resuming before that would carry on the
                // conversation that was rewound.
                l.stored.fork.clone(),
                l.unattended,
            )
        };
        let (cwd, read_dirs) = self.folders_of(&summary, cwd)?;
        let instructions = [
            Some(Self::instructions_for(&summary, unattended.is_some())),
            handoff,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");
        let fail = |e: String| {
            self.record(id, &Event::Error(e.clone()));
            self.set_state(id, State::Ended);
            ChatError::Invalid(e)
        };
        let (model, effort) = crate::host_registry::chat_choice(
            &summary.host,
            summary.model.as_deref(),
            summary.effort.as_deref(),
        )
        .map_err(fail)?;
        let mut env =
            crate::app::agents::environment_for(&summary.host, summary.connection.as_deref())
                .map_err(fail)?;
        // Nobody answers a scheduled conversation, so nothing said there is a person's request.
        if unattended.is_none() {
            env.push((owner_request::CHAT_ENV.to_owned(), id.to_owned()));
        }
        // The agent reads what the person attaches from the conversation's own folder.
        let attachments = self.attachments_folder(id);
        crate::system::fs::create_dir_all(&attachments).map_err(|e| {
            fail(format!(
                "the conversation's attachments folder {} could not be made: {e}",
                attachments.display()
            ))
        })?;
        let launch = Launch {
            command: crate::host::cli::of(&summary.host),
            own_folder: [ASSISTANT_FOLDER, REVIEWER_FOLDER]
                .iter()
                .any(|own| Path::new(&cwd) == self.folder.join(own)),
            cwd: PathBuf::from(&cwd),
            model,
            effort,
            resume,
            fork,
            mcp_url: format!(
                "{}{}",
                self.origin,
                value("CHAT_PATHS", "mcp")
                    .replace("{}", &nightshift_domain::url_text::percent_encoded(id))
            ),
            token,
            server: text("MCP_SERVER_NAME").to_owned(),
            permission_tool: text("PERMISSION_TOOL").to_owned(),
            catalog_tools: values("CATALOG_TOOLS")
                .into_iter()
                .chain(values("LOOK_UP_TOOLS"))
                .map(str::to_owned)
                .collect(),
            wait_ms: number("PERSON_WAIT_MS"),
            instructions,
            instructions_file: self.instructions_file(id),
            env,
            read_dirs,
            unattended,
        };
        // This launch becomes the current one before its agent can say anything.
        let launched = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.thread.launch += 1;
            l.thread.launch
        };
        let hooks = self.hooks(id, launched);
        let agent =
            connectors::launch(&summary.host, &self.spawner, launch, &hooks).map_err(fail)?;
        self.keep_agent(id, agent)
    }

    /// Give the conversation the `agent` just started for it; one deleted in the meantime has no
    /// use for it, so it is stopped.
    fn keep_agent(&self, id: &str, agent: Arc<dyn Agent>) -> Result<Arc<dyn Agent>, ChatError> {
        if let Some(l) = self.lock().get_mut(id) {
            l.agent = Some(Arc::clone(&agent));
            return Ok(agent);
        }
        agent.stop();
        Err(ChatError::Unknown(id.to_owned()))
    }

    pub(super) fn hooks(&self, id: &str, launched: u64) -> Arc<Hooks> {
        let me = || self.me.clone();
        let (on_event, on_host, on_gone, on_exit, on_ask) = (me(), me(), me(), me(), me());
        let (ia, ib, ig, ic, id_) = (
            id.to_owned(),
            id.to_owned(),
            id.to_owned(),
            id.to_owned(),
            id.to_owned(),
        );
        Arc::new(Hooks {
            event: Box::new(move |e| {
                if let Some(chat) = on_event.upgrade() {
                    chat.record_from(&ia, Some(launched), &e);
                }
            }),
            host_session: Box::new(move |host| {
                let Some(chat) = on_host.upgrade() else {
                    return;
                };
                let stored = {
                    let mut s = chat.lock();
                    let Some(l) = s.get_mut(&ib) else { return };
                    l.resending = None;
                    if l.stored.host_session.as_deref() == Some(host.as_str()) {
                        return;
                    }
                    l.stored.host_session = Some(host);
                    // The host's conversation is this one's own from now on.
                    l.stored.fork = None;
                    l.stored.clone()
                };
                if let Err(e) = chat.save(&stored) {
                    eprintln!("ns ui: saving the chat session {ib} failed: {e:?}");
                }
            }),
            gone: Box::new(move || {
                if let Some(chat) = on_gone.upgrade() {
                    chat.start_over(&ig, launched);
                }
            }),
            exit: Box::new(move |code, detail| {
                if let Some(chat) = on_exit.upgrade() {
                    chat.exited(&ic, launched, code, &detail);
                }
            }),
            ask: Box::new(move |tool, input, reason| {
                on_ask.upgrade().map_or_else(
                    || Answer::Deny("The app is closing.".into()),
                    |chat| chat.ask(&id_, &tool, input, reason),
                )
            }),
        })
    }

    /// The host no longer has this conversation: a new one is started, told what was said so far,
    /// and given the message the old one could not take.
    fn start_over(&self, id: &str, launched: u64) {
        let (agent, resending, stored) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            if l.thread.launch != launched {
                return;
            }
            l.thread.launch += 1;
            l.stored.host_session = None;
            l.stored.fork = None;
            let resending = l.resending.take().map(|(message, handoff)| {
                l.handoff = handoff;
                message
            });
            (l.agent.take(), resending, l.stored.clone())
        };
        if let Some(agent) = agent {
            // Its output is read on this thread, so waiting for its exit happens on another.
            std::thread::spawn(move || agent.stop());
        }
        let started = self.save(&stored).and_then(|()| {
            let Some(message) = resending else {
                return Ok(());
            };
            let brief = [
                self.under_review(id)?,
                self.act(id, true)?,
                self.tell_skills(id, true)?,
            ]
            .into_iter()
            .flatten()
            .reduce(|first, next| format!("{first}\n\n{next}"));
            let agent = self.launch(id)?;
            agent.send(&Self::briefed(&message, brief.as_deref()));
            Ok(())
        });
        if let Err(e) = started {
            eprintln!("ns ui: the conversation {id} could not be started over: {e:?}");
            // A launch that failed has said why in the conversation.
            if !matches!(e, ChatError::Invalid(_)) {
                self.record(
                    id,
                    &Event::Error("the conversation could not be started again".into()),
                );
            }
            self.let_turn_go(id);
            self.set_state(id, State::Ended);
        }
    }

    pub(super) fn exited(&self, id: &str, launched: u64, code: Option<i32>, detail: &str) {
        let (host, idle, cut_short, cwd) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            // An agent that was already replaced has nothing left to end.
            if l.thread.launch != launched {
                return;
            }
            // Whatever this agent still says after it exited belongs to no turn.
            l.thread.launch += 1;
            let cut_short = l
                .thread
                .in_turn
                .then(|| std::mem::take(&mut l.thread.partial));
            l.agent = None;
            for (_, p) in std::mem::take(&mut l.pending) {
                // The ask's waiter may already be gone; the agent that asked has stopped.
                drop(p.reply.send(Answer::Deny("The agent stopped.".into())));
            }
            let idle = l.stopping_idle;
            l.stopping_idle = false;
            (
                l.stored.summary.host.clone(),
                idle,
                cut_short,
                l.stored.cwd.clone(),
            )
        };
        if let Some(c) = code.filter(|c| *c != 0) {
            eprintln!("ns ui: the chat agent of {id} on {host} exited with {c}: {detail}");
        }
        // The agent died in a turn because the folder is not trusted yet.
        if cut_short.is_some() && hosts::trust_asked(&host, detail).is_some() {
            if let Some(cli) = Some(crate::host::cli::typed(&host)).filter(|cli| !cli.is_empty()) {
                self.record(
                    id,
                    &Event::TrustNeeded {
                        command: domain::trust_command(&cwd, &cli),
                        folder: cwd,
                    },
                );
                self.record(
                    id,
                    &Event::TurnEnd {
                        is_error: true,
                        text: String::new(),
                    },
                );
                self.set_state(id, State::Idle);
                return;
            }
        }
        if let Some(c) = code.filter(|c| *c != 0) {
            self.record(
                id,
                &Event::Error(format!("{host} stopped (exit {c}): {detail}")),
            );
        }
        // The reply as far as it got is kept, and the thread says where it broke off.
        if let Some(text) = cut_short {
            self.record(id, &Event::Interrupted { text });
        }
        self.set_state(id, if idle { State::Idle } else { State::Ended });
    }

    /// Put an ask to the person and wait for their answer.
    pub(super) fn ask(
        &self,
        id: &str,
        tool: &str,
        input: Value,
        reason: Option<domain::AskReason>,
    ) -> Answer {
        let Ok(request) = crate::record::ids::uuid() else {
            return Answer::Deny("The question could not be asked.".into());
        };
        let (tx, rx) = mpsc::channel();
        {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else {
                return Answer::Deny("The session is gone.".into());
            };
            if l.unattended.is_some() {
                drop(s);
                self.record(
                    id,
                    &Event::PermissionRequest {
                        request_id: request.clone(),
                        tool: tool.to_owned(),
                        input,
                    },
                );
                self.record(
                    id,
                    &Event::AskClosed {
                        request_id: request,
                    },
                );
                return Answer::Deny(UNATTENDED_REFUSAL.into());
            }
            l.pending.insert(
                request.clone(),
                Pending {
                    reply: tx,
                    tool: tool.to_owned(),
                    input: input.clone(),
                    reason,
                },
            );
        }
        let event = match domain::questions_in(&input).filter(|_| tool == QUESTION_TOOL) {
            Some(questions) => Event::Question {
                request_id: request,
                questions,
            },
            None => Event::PermissionRequest {
                request_id: request,
                tool: tool.to_owned(),
                input,
            },
        };
        self.record(id, &event);
        rx.recv()
            .unwrap_or_else(|_| Answer::Deny("The turn was stopped.".into()))
    }

    /// The person's answer to a permission or a question.
    ///
    /// # Errors
    /// No such session, or nothing by that id is waiting.
    pub fn answer(
        &self,
        id: &str,
        request: &str,
        allow: bool,
        answers: Option<Value>,
        message: Option<String>,
    ) -> Result<(), ChatError> {
        let waiting = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.pending.remove(request).ok_or_else(|| {
                ChatError::Invalid(format!(
                    "no question or permission {request} is waiting in session {id}"
                ))
            })?
        };
        let answer = if !allow {
            Answer::Deny(message.unwrap_or_else(|| "The person declined.".into()))
        } else if let Some(a) = answers {
            let mut input = waiting.input.as_object().cloned().unwrap_or_default();
            input.insert("answers".into(), a);
            Answer::Allow(Some(Value::Object(input)))
        } else {
            Answer::Allow(None)
        };
        // The agent may have stopped waiting; its exit already answered for it.
        drop(waiting.reply.send(answer));
        Ok(())
    }
}
