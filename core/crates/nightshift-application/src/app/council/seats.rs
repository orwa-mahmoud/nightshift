//! What a participant reaches from its own conversation: its seat, its plan, and the work the council is for.

use nightshift_domain::character::{self as characters, Work, WorkKind};
use nightshift_domain::council::{self as domain, Entry, Replace};

use super::plan_files::{PlanText, Written};
use super::{from_chat, Bound, Council, CouncilError, Councils};

impl Councils {
    /// The character `id`, as a participant is given it now.
    pub(super) fn bound(&self, id: &str) -> Result<Bound, CouncilError> {
        let book = self.chat.book().map_err(from_chat)?;
        let c = book.usable(id).map_err(CouncilError::Invalid)?;
        Ok(Bound {
            id: c.id.clone(),
            name: c.name.clone(),
            at: crate::system::clock::utc_millis(),
        })
    }

    /// Every participant given the character `id`, as it was when it was given: newest first.
    #[must_use]
    pub fn bound_to(&self, id: &str) -> Vec<Work> {
        let holds = |c: &Council| {
            c.members
                .iter()
                .any(|m| m.character.as_ref().is_some_and(|b| b.id == id))
        };
        let work = self
            .those(holds)
            .iter()
            .flat_map(|(c, _)| {
                let title = self.title(c);
                c.members.iter().filter_map(move |m| {
                    let b = m.character.as_ref().filter(|b| b.id == id)?;
                    Some(Work {
                        kind: WorkKind::Participant,
                        id: m.p.id.clone(),
                        council: Some(c.id.clone()),
                        title: format!("{title} · {}", m.p.label),
                        host: m.seat.host.clone(),
                        model: m.seat.model.clone(),
                        name_then: b.name.clone(),
                        at: b.at.clone(),
                    })
                })
            })
            .collect();
        characters::newest_first(work)
    }

    /// The council and participant a conversation belongs to.
    pub(super) fn seat_of(&self, session: &str) -> Option<(String, String, bool)> {
        let all = self.lock();
        all.values().find_map(|l| {
            let c = &l.council;
            let m = c
                .members
                .iter()
                .find(|m| m.session == session && !m.p.left)?;
            let edits = domain::editors(&c.participants(), &c.settings.editing)
                .iter()
                .any(|p| p.id == m.p.id);
            Some((c.id.clone(), m.p.id.clone(), edits))
        })
    }

    /// Edit the plan for `participant`: from the revision it names, under the lock every writer
    /// uses. A revision the plan has moved on from is refused with the plan as it now stands.
    ///
    /// # Errors
    /// What the agent should do: read the plan again, or fix an edit whose text is not found.
    pub fn edit_plan(
        &self,
        id: &str,
        participant: &str,
        revision: &str,
        edits: &[Replace],
    ) -> Result<String, String> {
        let (project, key) = self
            .lock()
            .get(id)
            .map(|l| (l.council.project.clone(), l.council.plan_name().to_owned()))
            .ok_or_else(|| format!("no council {id}"))?;
        let stale = |now: &PlanText| {
            format!(
            "The plan has moved on to revision {}; your edit was made on revision {revision} and was not written. Read it again and make your change on revision {}. The plan now:\n\n{}",
            now.revision, now.revision, now.text
        )
        };
        let base = self.plans.read(&project, &key)?;
        if base.revision != revision {
            self.record(
                id,
                Entry::Edited {
                    participant: participant.to_owned(),
                    from: revision.to_owned(),
                    to: None,
                },
            );
            return Err(stale(&base));
        }
        let next = domain::apply_edits(&base.text, edits)?;
        match self.plans.write(&project, &key, revision, &next)? {
            Written::Saved(to) => {
                self.record(
                    id,
                    Entry::Edited {
                        participant: participant.to_owned(),
                        from: revision.to_owned(),
                        to: Some(to.clone()),
                    },
                );
                let idle = self
                    .with_council(id, |l| {
                        l.to_verify.push((participant.to_owned(), to.clone()));
                        Ok(!l.busy)
                    })
                    .unwrap_or(false);
                // With no round going on, the read-back happens now; otherwise when the round ends.
                if idle {
                    if let Some(me) = self.me.upgrade() {
                        let cid = id.to_owned();
                        std::thread::spawn(move || me.verify_pending(&cid));
                    }
                }
                Ok(to)
            }
            Written::Stale(now) => {
                self.record(
                    id,
                    Entry::Edited {
                        participant: participant.to_owned(),
                        from: revision.to_owned(),
                        to: None,
                    },
                );
                Err(stale(&now))
            }
        }
    }
}
