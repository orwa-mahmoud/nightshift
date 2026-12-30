//! How a council asks: the prompt each participant gets, its turns and rounds, the exchange
//! between participants, consulting the ones the person names, and verifying what they said.

use super::{
    domain, tools, Action, Arc, BTreeMap, ChatError, Consult, CouncilError, Councils, Entry,
    Participant, Target,
};
use std::sync::mpsc::Receiver;

impl Councils {
    /// The message one participant is sent: who it is, when it has not been told, what happened
    /// since its last turn as its context setting says, and what it is asked. With it, its
    /// conversation and how many of the council's entries it then knows.
    fn prompt(
        &self,
        id: &str,
        participant: &str,
        hide: Option<usize>,
        asked: &str,
    ) -> Option<(String, String, usize)> {
        let all = self.lock();
        let c = &all.get(id)?.council;
        let everyone = c.participants();
        let settings = c.settings.clone();
        let entries = c.entries();
        let edits = domain::editors(&everyone, &settings.editing)
            .iter()
            .any(|p| p.id == participant);
        let labels: BTreeMap<String, String> = c
            .members
            .iter()
            .map(|m| (m.p.id.clone(), m.p.label.clone()))
            .collect();
        let label = |pid: &str| labels.get(pid).cloned().unwrap_or_else(|| pid.to_owned());
        let m = c
            .members
            .iter()
            .find(|m| m.p.id == participant && !m.p.left && !m.spent)?;
        let mut out = String::new();
        if !m.introduced {
            let others: Vec<&Participant> = everyone
                .iter()
                .filter(|p| p.id != participant && !p.left)
                .collect();
            out.push_str(&domain::role(&m.p, &others, edits, &settings, &tools()));
            out.push_str("\n\n");
        }
        let mode = m.p.context.unwrap_or(settings.context);
        let since = domain::context_for(&entries, participant, m.p.seen, mode, hide, &label);
        if !since.trim().is_empty() {
            out.push_str("What happened in the council since your last turn:\n");
            out.push_str(&since);
            out.push('\n');
        }
        out.push_str(asked);
        Some((m.session.clone(), out, entries.len()))
    }

    /// One participant's turn: its message sent, its reply read, its usage weighed. `None` when
    /// it takes no turn (it left, its budget is spent, the round was stopped) or gave no reply,
    /// which the council's record then says.
    pub(super) fn turn(
        &self,
        id: &str,
        participant: &str,
        hide: Option<usize>,
        asked: &str,
    ) -> Option<String> {
        if !self.take_turn(id, participant) {
            return None;
        }
        let Some((session, text, knows)) = self.prompt(id, participant, hide, asked) else {
            self.end_turn(id, participant);
            return None;
        };
        self.keep(id);
        let (reply, why) = self.heard(id, participant, &session, &text);
        if reply.is_some() {
            self.told(id, participant, knows);
        } else {
            self.unanswered(id, participant, why);
        }
        let crossed = self.weighed(id, participant, self.chat.used_tokens(&session));
        if let Some((tokens, budget)) = crossed {
            self.record(
                id,
                Entry::Usage {
                    participant: participant.to_owned(),
                    tokens,
                    budget,
                },
            );
        } else {
            self.keep(id);
        }
        reply
    }

    /// What `participant` replies to `text`, or `None` with why it could not be asked, when that
    /// is something a person reads.
    fn heard(
        &self,
        id: &str,
        participant: &str,
        session: &str,
        text: &str,
    ) -> (Option<String>, Option<String>) {
        let Some(heard) = self.free(id, participant, session) else {
            return (None, None);
        };
        if let Err(e) = self.chat.send(session, text) {
            eprintln!("ns ui: council {id}: {participant} could not be asked: {e:?}");
            let why = match e {
                ChatError::Invalid(said) => Some(said),
                _ => None,
            };
            return (None, why);
        }
        // A stop or a leave that came while the agent was starting had nothing to end yet.
        if self.called_off(id, participant) {
            self.end_session(session);
        }
        let reply = match heard.recv() {
            Ok("done") => self.chat.last_reply(session).ok(),
            Ok(outcome) => {
                eprintln!("ns ui: council {id}: {participant}'s turn ended {outcome}");
                None
            }
            Err(e) => {
                eprintln!("ns ui: council {id}: {participant}'s turn was not heard: {e}");
                None
            }
        };
        (reply.filter(|r| !r.trim().is_empty()), None)
    }

    /// Wait until the turns the person has with `participant` alone, in its conversation `session`,
    /// are over, and listen for the end of the next one; `None` once nobody waits for its answer.
    fn free(&self, id: &str, participant: &str, session: &str) -> Option<Receiver<&'static str>> {
        loop {
            let heard = self.chat.watch(session);
            if !self.chat.in_turn(session) {
                return Some(heard);
            }
            if heard.recv().is_err() || self.called_off(id, participant) {
                return None;
            }
        }
    }

    /// Whether nobody waits for `participant`'s answer any more: its round was stopped, it left, or
    /// the council is gone.
    fn called_off(&self, id: &str, participant: &str) -> bool {
        self.lock().get(id).is_none_or(|l| {
            let members = &l.council.members;
            l.stopping || members.iter().any(|m| m.p.id == participant && m.p.left)
        })
    }

    /// Ends `participant`'s turn with the tokens it has `used`: the figure that crossed a limit
    /// for the first time, and whether that limit is its budget.
    fn weighed(&self, id: &str, participant: &str, used: Option<u64>) -> Option<(u64, bool)> {
        self.with_council(id, |l| {
            l.answering.remove(participant);
            self.freed.notify_all();
            let settings = l.council.settings.clone();
            let m = l
                .council
                .members
                .iter_mut()
                .find(|m| m.p.id == participant)
                .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
            m.used = used.or(m.used);
            let check = m
                .used
                .and_then(|t| domain::usage_check(t, &settings, m.warned).map(|budget| (t, budget)))
                .filter(|(_, budget)| !(*budget && m.spent));
            if let Some((_, budget)) = check {
                if budget {
                    m.spent = true;
                } else {
                    m.warned = true;
                }
            }
            Ok(check)
        })
        .ok()
        .flatten()
    }

    /// `participant` answered, so it has read who it is and the first `knows` entries. One that gave
    /// no answer may never have read its message, and its next one tells it the same again.
    fn told(&self, id: &str, participant: &str, knows: usize) {
        if let Some(l) = self.lock().get_mut(id) {
            let members = &mut l.council.members;
            if let Some(m) = members.iter_mut().find(|m| m.p.id == participant) {
                (m.introduced, m.p.seen) = (true, knows);
            }
        }
    }

    /// Keep that `participant` was asked and gave no answer, unless it left or its round was
    /// stopped, which the record says once.
    fn unanswered(&self, id: &str, participant: &str, why: Option<String>) {
        let missed = self.with_council(id, |l| {
            let mut members = l.council.members.iter();
            Ok(!l.stopping && members.any(|m| m.p.id == participant && !m.p.left))
        });
        if matches!(missed, Ok(true)) {
            self.record(
                id,
                Entry::Unanswered {
                    participant: participant.to_owned(),
                    why,
                },
            );
        }
    }

    /// Wait until `participant` takes no other turn, then mark it answering: one participant
    /// answers one message at a time, whichever round or proposal asks it. `false` when the
    /// council is gone or its round was stopped.
    pub(super) fn take_turn(&self, id: &str, participant: &str) -> bool {
        let mut all = self.lock();
        loop {
            match all.get_mut(id) {
                None => return false,
                Some(l) if l.stopping => return false,
                Some(l) if !l.answering.contains(participant) => {
                    l.answering.insert(participant.to_owned());
                    return true;
                }
                Some(_) => {
                    all = self
                        .freed
                        .wait(all)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }
    }

    pub(super) fn end_turn(&self, id: &str, participant: &str) {
        if let Some(l) = self.lock().get_mut(id) {
            l.answering.remove(participant);
        }
        self.freed.notify_all();
    }

    /// Ask each participant in `batch` at once, and keep each answer as it arrives.
    pub(super) fn ask_batch(
        &self,
        id: &str,
        question: usize,
        batch: &[String],
        hide: Option<usize>,
        asked: &dyn Fn(&str) -> String,
        independent: bool,
    ) -> Vec<(String, String)> {
        let Some(me) = self.me.upgrade() else {
            return Vec::new();
        };
        let handles: Vec<_> = batch
            .iter()
            .map(|p| {
                let (me, cid, pid, text) = (Arc::clone(&me), id.to_owned(), p.clone(), asked(p));
                std::thread::spawn(move || {
                    let answer = me.turn(&cid, &pid, hide, &text)?;
                    me.record(
                        &cid,
                        Entry::Answered {
                            question,
                            participant: pid.clone(),
                            independent,
                            changed: if independent {
                                None
                            } else {
                                domain::position(&answer)
                            },
                            text: answer.clone(),
                        },
                    );
                    Some((pid, answer))
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| {
                h.join().unwrap_or_else(|_| {
                    eprintln!("ns ui: council {id}: a participant's turn panicked");
                    None
                })
            })
            .collect()
    }

    /// One round: the first answers, alone when the settings say so and in the batches the pace
    /// makes, then the exchange the autonomy allows, then the read-backs of any edit.
    pub(super) fn round(
        &self,
        id: &str,
        question: usize,
        action: Action,
        text: &str,
        asked: &[String],
    ) {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            return;
        };
        let settings = council.settings.clone();
        let everyone = council.participants();
        let picked: Vec<&Participant> = asked
            .iter()
            .filter_map(|a| everyone.iter().find(|p| p.id == *a))
            .collect();
        let independent = settings.independent_first;
        let hide = independent.then_some(question);
        let editors = domain::editors(&everyone, &settings.editing);
        let edit = tools().edit;
        let first = |to: &str| {
            let edits = editors.iter().any(|p| p.id == to);
            domain::ask(action, text, independent, edits.then_some(&edit))
        };
        let mut answered = 0;
        for batch in domain::batches(&picked, settings.pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            answered += self.ask_batch(id, question, &ids, hide, &first, true).len();
        }
        // One answer alone leaves nothing to exchange.
        let exchanges =
            answered > 1 && matches!(action, Action::Ask | Action::Challenge | Action::Compare);
        loop {
            if !exchanges || settings.autonomy == domain::Autonomy::Manual || self.stopping(id) {
                break;
            }
            let changed = self
                .exchange(id, question, &picked, settings.pace, None, &|_, _| {})
                .iter()
                .any(|(_, answer)| domain::position(answer) == Some(true));
            if settings.autonomy != domain::Autonomy::Autonomous || !changed {
                break;
            }
        }
        self.verify_pending(id);
        if let Some(l) = self.lock().get_mut(id) {
            l.busy = false;
            l.stopping = false;
        }
        self.keep(id);
    }

    /// One exchange: each of `picked` is shown the others' latest answers to `question` and asked
    /// to keep or change its position, in the batches `pace` makes, ending with `closing` too. Each
    /// answer is handed to `heard` as its batch ends; answers every answer given.
    pub(super) fn exchange(
        &self,
        id: &str,
        question: usize,
        picked: &[&Participant],
        pace: domain::Pace,
        closing: Option<&str>,
        heard: &dyn Fn(&str, &str),
    ) -> Vec<(String, String)> {
        let latest = self.latest_answers(id, question);
        let others = |pid: &str| -> String {
            let theirs: Vec<(String, String)> = latest
                .iter()
                .filter(|(p, _)| p != pid)
                .map(|(p, t)| (self.label_of(id, p), t.clone()))
                .collect();
            domain::exchange(&theirs, closing)
        };
        let mut all = Vec::new();
        for batch in domain::batches(picked, pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            for (pid, answer) in self.ask_batch(id, question, &ids, Some(question), &others, false)
            {
                heard(&pid, &answer);
                all.push((pid, answer));
            }
        }
        all
    }

    /// The participants `names` reach, by id, in the order they are named; a group's in the
    /// council's turn order.
    ///
    /// # Errors
    /// No such council, or a name that is nobody in it.
    pub fn reach(&self, id: &str, names: &[String]) -> Result<Vec<String>, CouncilError> {
        self.with_council(id, |l| {
            let everyone = l.council.participants();
            let mut out: Vec<String> = Vec::new();
            for name in names {
                let target = Target::Named(vec![name.clone()]);
                let found = domain::reached(&everyone, &target, &l.council.settings)
                    .map_err(CouncilError::Invalid)?;
                for p in found {
                    if !out.contains(&p.id) {
                        out.push(p.id.clone());
                    }
                }
            }
            Ok(out)
        })
    }

    /// Ask the participants `consult.to` names, by id, what `consult.text` says, as its pace and
    /// independence say, with one exchange after the first answers when it asks for one. Each
    /// answer is kept in the council and handed to `consult.heard` as it comes; `ended` once
    /// nothing more will come. Runs beside the council's own rounds, so several proposals are in
    /// flight at once; a participant still answers one message at a time. Answers the question's
    /// number.
    ///
    /// # Errors
    /// No such council, or a participant that is not in it.
    pub fn consult(&self, id: &str, consult: Consult) -> Result<usize, CouncilError> {
        let question = self.with_council(id, |l| {
            let everyone = l.council.participants();
            if let Some(unknown) = consult
                .to
                .iter()
                .find(|t| !everyone.iter().any(|p| p.id == **t && !p.left))
            {
                return Err(CouncilError::Invalid(format!(
                    "no participant {unknown} is in the council"
                )));
            }
            if !l.busy {
                l.stopping = false;
            }
            l.council.questions += 1;
            let question = l.council.questions;
            l.council.entries.push((
                Entry::Asked {
                    question,
                    by: consult.by.clone(),
                    action: consult.action,
                    to: consult.to.clone(),
                    text: consult.text.clone(),
                },
                crate::system::clock::utc_millis(),
            ));
            Ok(question)
        })?;
        self.keep(id);
        let me = self
            .me
            .upgrade()
            .ok_or_else(|| CouncilError::Store("the councils are closing".into()))?;
        let cid = id.to_owned();
        std::thread::spawn(move || me.consulted(&cid, question, &consult));
        Ok(question)
    }

    pub(super) fn consulted(&self, id: &str, question: usize, consult: &Consult) {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            consult.heard.ended();
            return;
        };
        let everyone = council.participants();
        let picked: Vec<&Participant> = consult
            .to
            .iter()
            .filter_map(|a| everyone.iter().find(|p| p.id == *a))
            .collect();
        let hide = consult.independent.then_some(question);
        let heard = |pid: &str, answer: &str| consult.heard.answer(pid, answer);
        for batch in domain::batches(&picked, consult.pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            for (pid, answer) in self.ask_batch(
                id,
                question,
                &ids,
                hide,
                &|_| consult.text.clone(),
                consult.independent,
            ) {
                heard(&pid, &answer);
            }
        }
        let closing = consult.exchange.as_deref();
        if closing.is_some() && picked.len() > 1 && !self.stopping(id) {
            self.exchange(id, question, &picked, consult.pace, closing, &heard);
        }
        self.keep(id);
        consult.heard.ended();
    }

    /// Each participant's latest answer to `question`, in the council's order.
    pub(super) fn latest_answers(&self, id: &str, question: usize) -> Vec<(String, String)> {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            return Vec::new();
        };
        council
            .members
            .iter()
            .filter_map(|m| {
                council.entries.iter().rev().find_map(|(e, _)| match e {
                    Entry::Answered {
                        question: q,
                        participant,
                        text,
                        ..
                    } if *q == question && *participant == m.p.id => {
                        Some((m.p.id.clone(), text.clone()))
                    }
                    _ => None,
                })
            })
            .collect()
    }

    /// Read back every edit made during the round, as the verification setting says.
    pub(super) fn verify_pending(&self, id: &str) {
        let pending = self
            .with_council(id, |l| Ok(std::mem::take(&mut l.to_verify)))
            .unwrap_or_default();
        for (editor, revision) in pending {
            let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
                return;
            };
            let agreed = council
                .entries
                .iter()
                .rev()
                .find_map(|(e, _)| match e {
                    Entry::Decided { text, .. } | Entry::Asked { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let everyone = council.participants();
            let who: Vec<String> = domain::verifiers(
                &everyone,
                &editor,
                &council.settings.verifying,
                &council.settings.turns,
            )
            .iter()
            .map(|p| p.id.clone())
            .collect();
            let asked = domain::verify(&agreed);
            for v in who {
                if let Some(report) = self.turn(id, &v, None, &asked) {
                    self.record(
                        id,
                        Entry::Verified {
                            participant: v,
                            revision: revision.clone(),
                            text: report,
                        },
                    );
                }
            }
        }
    }
}
