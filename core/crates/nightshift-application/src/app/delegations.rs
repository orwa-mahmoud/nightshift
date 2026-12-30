//! The person's delegations: what each representative may do for them, where and for how long,
//! granted, changed and revoked only by the person, and weighed again whenever a call would run.
//! Delegations and the receipts of calls made under them are kept in the app's store in the
//! person's own app folder, never in a project; a revoked delegation stays there, revoked.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use crate::system::app_store::{AppStore, Lazy, Records};
use nightshift_domain::chat::State;
use nightshift_domain::delegation::{self as domain, ActionKind, Answer, Delegation, Request};

use super::catalog::Delegated;
use super::chat::{Chat, ChatError};
use super::contract::list;
use super::find::no_project;
use super::projects::Ids;

/// Why a delegations request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DelegationError {
    /// No such delegation.
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// A record cannot be read or written.
    Store(String),
}

impl From<String> for DelegationError {
    fn from(why: String) -> Self {
        Self::Invalid(why)
    }
}

/// Every delegation of the person.
pub struct Delegations {
    chat: Arc<Chat>,
    store: Lazy,
}

fn record(d: &Delegation) -> Result<String, DelegationError> {
    serde_json::to_string(&d.to_json()).map_err(|e| DelegationError::Store(e.to_string()))
}

/// Whether the catalog action `key` starts or stops a shift.
fn moves_shift(key: &str) -> bool {
    list("SHIFT_ACTIONS").iter().any(|a| a == key)
}

/// Whether the catalog action `key` answers one of the owner's decisions.
fn answers_decision(key: &str) -> bool {
    list("DECISION_ACTIONS").iter().any(|a| a == key)
}

/// The delegation with every project it names by the id of one of the project's other folders under
/// the project's own.
fn current_projects(ids: &Ids, mut d: Delegation) -> Delegation {
    for project in &mut d.projects {
        if let Some(now) = ids.replaced(project) {
            *project = now;
        }
    }
    d
}

/// The delegation with every action an earlier app named by a key that has changed under its key now.
fn current_actions(mut d: Delegation) -> Delegation {
    for action in &mut d.actions {
        if let Some(now) = super::contract::replaced("REPLACED_ACTIONS", action) {
            now.clone_into(action);
        }
    }
    d
}

impl Delegations {
    /// The delegations kept in `app_folder`, which `chat`'s sessions' calls are decided by.
    #[must_use]
    pub fn new(chat: &Arc<Chat>, app_folder: PathBuf) -> Arc<Self> {
        let delegations = Arc::new(Self {
            chat: Arc::clone(chat),
            store: Lazy::new(app_folder),
        });
        let delegated: Arc<dyn Delegated> = delegations.clone();
        chat.bridge().delegate_to(Arc::downgrade(&delegated));
        delegations
    }

    fn with_store<T>(
        &self,
        work: impl FnOnce(&AppStore) -> Result<T, String>,
    ) -> Result<T, DelegationError> {
        self.store.with(work).map_err(DelegationError::Store)
    }

    /// Every delegation, revoked ones included, oldest first. One granted for a conversation that
    /// has ended is revoked by then.
    ///
    /// # Errors
    /// A delegation cannot be read.
    pub fn list(&self) -> Result<Vec<Delegation>, DelegationError> {
        let kept = self.with_store(|store| store.all(Records::Delegations))?;
        let ids = Ids::read();
        let mut all = kept
            .iter()
            .map(|(id, text)| {
                serde_json::from_str::<Value>(text)
                    .map_err(|e| format!("the delegation {id} is not JSON: {e}"))
                    .and_then(|v| Delegation::from_json(&v))
                    .map(|d| current_projects(&ids, current_actions(d)))
                    .map_err(DelegationError::Store)
            })
            .collect::<Result<Vec<_>, _>>()?;
        all.sort_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)));
        for d in &mut all {
            if d.revoked_at.is_none() && self.is_over(d) {
                *d = d.revoked(&crate::system::clock::utc_millis());
                self.keep(d)?;
            }
        }
        Ok(all)
    }

    /// Whether the conversation it was granted for has ended: stopped, or left when the app closed.
    fn is_over(&self, d: &Delegation) -> bool {
        d.conversation.as_ref().is_some_and(|id| {
            self.chat
                .session(id)
                .map_or(true, |s| s.state == State::Ended)
        })
    }

    fn find(&self, id: &str) -> Result<Delegation, DelegationError> {
        self.list()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| DelegationError::Unknown(id.to_owned()))
    }

    /// What `d` names must exist: a character that takes new work, the projects and the sessions.
    /// What `before` it was changed named already stays, though it is retired or gone by now.
    fn check(&self, d: &Delegation, before: Option<&Delegation>) -> Result<(), DelegationError> {
        let projects = before.map_or(&[][..], |b| b.projects.as_slice());
        let sessions = before.map_or(&[][..], |b| b.sessions.as_slice());
        if let Some(c) = d
            .representative
            .as_ref()
            .filter(|_| before.is_none_or(|b| b.representative != d.representative))
        {
            self.chat
                .book()
                .map_err(|e| DelegationError::Store(format!("{e:?}")))?
                .usable(c)
                .map_err(DelegationError::Invalid)?;
        }
        for p in d.projects.iter().filter(|p| !projects.contains(p)) {
            super::projects::by_id(p)
                .map_err(DelegationError::Store)?
                .ok_or_else(|| DelegationError::Invalid(no_project(p)))?;
        }
        let conversation = d
            .conversation
            .iter()
            .filter(|_| before.is_none_or(|b| b.conversation != d.conversation));
        for s in d
            .sessions
            .iter()
            .filter(|s| !sessions.contains(s))
            .chain(conversation)
        {
            self.chat.session(s).map_err(|e| match e {
                ChatError::Unknown(_) => {
                    DelegationError::Invalid(format!("there is no session {s}"))
                }
                other => DelegationError::Store(format!("{other:?}")),
            })?;
        }
        Ok(())
    }

    fn keep(&self, d: &Delegation) -> Result<(), DelegationError> {
        let text = record(d)?;
        self.with_store(|store| store.put(Records::Delegations, &d.id, &text))
    }

    /// Grant a delegation from `change`. Only the person's own click reaches this.
    ///
    /// # Errors
    /// No level, a field that cannot take its value, an end already past, or a character,
    /// project or session that is not there.
    pub fn grant(&self, change: &Value) -> Result<Delegation, DelegationError> {
        let taken: Vec<String> = self.list()?.into_iter().map(|d| d.id).collect();
        let mut id = crate::record::ids::random_id();
        while taken.contains(&id) {
            id = crate::record::ids::random_id();
        }
        let granted = Delegation::grant(
            &id,
            &crate::system::clock::utc_millis(),
            change,
            crate::system::clock::epoch_now(),
        )
        .map_err(DelegationError::Invalid)?;
        self.check(&granted, None)?;
        self.keep(&granted)?;
        // What already waits for the person goes ahead when this covers it.
        if let Err(e) = self.chat.bridge().reconsider() {
            eprintln!("ns ui: what a new delegation covers still waits for the person: {e}");
        }
        Ok(granted)
    }

    /// Change a delegation: each field `change` names is set, the rest stay. Only the person's
    /// own click reaches this.
    ///
    /// # Errors
    /// No such delegation, it is revoked, or a field cannot take its value or newly names what is
    /// not there.
    pub fn change(&self, id: &str, change: &Value) -> Result<Delegation, DelegationError> {
        let before = self.find(id)?;
        let changed = before
            .changed(change, crate::system::clock::epoch_now())
            .map_err(DelegationError::Invalid)?;
        self.check(&changed, Some(&before))?;
        self.keep(&changed)?;
        Ok(changed)
    }

    /// Revoke a delegation at once: it is kept, revoked, and grants nothing from now on, even to
    /// a call already waiting. Only the person's own click reaches this.
    ///
    /// # Errors
    /// No such delegation, or its record cannot be kept.
    pub fn revoke(&self, id: &str) -> Result<Delegation, DelegationError> {
        let revoked = self.find(id)?.revoked(&crate::system::clock::utc_millis());
        self.keep(&revoked)?;
        Ok(revoked)
    }

    /// What the delegations decide for `request` now, its action's kind as the screen reported
    /// it.
    ///
    /// # Errors
    /// The delegations cannot be read.
    pub fn authority(&self, request: &Request) -> Result<Answer, DelegationError> {
        self.decide(request, self.chat.bridge().kind_of(&request.action))
    }

    /// What the delegations decide for `request` now, for an action whose kind the caller knows.
    ///
    /// # Errors
    /// The delegations cannot be read.
    pub fn authority_of(
        &self,
        request: &Request,
        kind: ActionKind,
    ) -> Result<Answer, DelegationError> {
        self.decide(request, Some(kind))
    }

    fn decide(
        &self,
        request: &Request,
        kind: Option<ActionKind>,
    ) -> Result<Answer, DelegationError> {
        let decided = domain::decide(
            &self.list()?,
            request,
            kind,
            answers_decision(&request.action),
            crate::system::clock::epoch_now(),
        );
        let conversation = request
            .conversation
            .as_ref()
            .and_then(|id| self.chat.session(id).ok());
        Ok(match conversation {
            Some(asks) => decided.in_mode(asks.ask_before, kind, moves_shift(&request.action)),
            None => decided,
        })
    }

    /// Every kept receipt of a call an agent made for the person, each with who stood behind it
    /// and what the delegations decided, by call id.
    ///
    /// # Errors
    /// The receipts cannot be read.
    pub fn receipts(&self) -> Result<Vec<Value>, DelegationError> {
        self.with_store(|store| store.all(Records::CatalogReceipts))?
            .iter()
            .map(|(id, text)| {
                serde_json::from_str(text).map_err(|e| {
                    DelegationError::Store(format!("the receipt of the call {id} is not JSON: {e}"))
                })
            })
            .collect()
    }
}

impl Delegated for Delegations {
    fn authority(&self, request: &Request, kind: Option<ActionKind>) -> Result<Answer, String> {
        self.decide(request, kind).map_err(|e| format!("{e:?}"))
    }

    fn keep(&self, call_id: &str, record: &Value) -> Result<(), String> {
        let text = serde_json::to_string(record).map_err(|e| e.to_string())?;
        self.store
            .with(|store| store.put(Records::CatalogReceipts, call_id, &text))
    }
}

#[cfg(test)]
mod tests {
    use nightshift_domain::delegation::{ActionKind, AskBefore, Authority, Level};

    use super::super::contract::values;

    #[test]
    fn the_domain_names_levels_answers_and_kinds_as_the_contract_does() {
        assert_eq!(values("DELEGATION_LEVELS"), Level::ALL.map(Level::key));
        assert_eq!(values("AUTHORITY"), Authority::ALL.map(Authority::key));
        assert_eq!(values("ACTION_KINDS"), ActionKind::ALL.map(ActionKind::key));
        assert_eq!(
            values("APPROVAL_POLICIES"),
            AskBefore::ALL.map(AskBefore::key)
        );
        assert_eq!(
            values("DESTINATION_KINDS"),
            nightshift_domain::find::Kind::ALL.map(nightshift_domain::find::Kind::key)
        );
    }

    #[test]
    fn a_delegation_kept_by_an_earlier_app_covers_the_same_actions_by_their_names_now() {
        let mut kept = nightshift_domain::delegation::Delegation::from_json(
            &serde_json::json!({ "id": "d1", "representative": null, "level": "execute", "createdAt": "2026-12-01T20:00:00Z" }),
        )
        .expect("it reads");
        kept.actions = vec!["run.stop".into(), "plan.start".into()];
        assert_eq!(
            super::current_actions(kept).actions,
            ["shift.stop", "plan.start"]
        );
    }
}
