//! Attributed actions: who proposed, executed, escalated or approved what, bound to the exact
//! revision acted on, and how each one stands against the key roster and the person's own trust.
//! An action is one line of its writer's event stream; nothing rewrites it. Verification never
//! claims completeness: a clone knows only the entries and revocations it has seen.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::calendar::utc_epoch;
use crate::events::{Event, Kind};
use crate::json::{optional_text_field, text_field};
use crate::person::{Actor, COMPUTER};
use crate::roster::{Key, KeyKind, Roster};

/// The signature namespace of an action.
pub const NAMESPACE: &str = "nightshift-action";
/// The version of the canonical payload.
pub const VERSION: i64 = 1;
/// The action a dispute is recorded as.
pub const DISPUTE: &str = "action.dispute";
/// How a target names another action: a dispute's target.
pub const ACTION_TARGET: &str = "action:";
/// How a target names a decision.
pub const DECISION_TARGET: &str = "decision:";
/// Answers to decisions.
pub const DECISION_APPROVE: &str = "decision.approve";
pub const DECISION_REJECT: &str = "decision.reject";
pub const DECISION_ANSWER: &str = "decision.answer";
pub const DECISION_FOLLOW_UP: &str = "decision.follow-up";
pub const DECISION_LATER: &str = "decision.later";
pub const DECISION_IGNORE: &str = "decision.ignore";
pub const DECISION_RECORD: &str = "decision.record";
/// What an outcome ends with when an agent signed that it recorded it for the person.
const FOR_PERSON: &str = "; recorded for the person";

/// `outcome` as an agent signs it for the person who decided it.
#[must_use]
pub fn for_person(outcome: &str) -> String {
    let own = outcome.strip_suffix(FOR_PERSON).unwrap_or(outcome);
    format!("{own}{FOR_PERSON}")
}

/// What an answer to a decision came to, with the words given: the outcome a signature names.
#[must_use]
pub fn answer_outcome(status: &str, words: &str) -> String {
    let words = words.trim();
    if words.is_empty() {
        status.to_owned()
    } else {
        format!("{status}: {words}")
    }
}

/// Whether the decision `text` still says what `action` was signed with as its `outcome`. The
/// question's own changes are its revision's to tell.
#[must_use]
pub fn answer_stands(action: &str, outcome: &str, text: &str) -> bool {
    use crate::line_ends::one_line;
    let signed = outcome.strip_suffix(FOR_PERSON).unwrap_or(outcome);
    let (status, words) = match action {
        DECISION_RECORD => ("", signed),
        DECISION_APPROVE | DECISION_REJECT | DECISION_ANSWER => {
            signed.split_once(": ").unwrap_or((signed, ""))
        }
        _ => return true,
    };
    let answer = crate::decision::last_answer(text);
    (status.is_empty() || crate::record::get(text, "status") == status)
        && one_line(&answer).contains(&one_line(words))
}
/// Approvals of plans, and starts of a shift.
pub const PLAN_APPROVED: &str = "plan.approved";
pub const PLAN_STARTED: &str = "plan.started";
/// Reviews of receipts.
pub const REVIEW_ACCEPT: &str = "review.accept";
pub const REVIEW_SEND_BACK: &str = "review.send-back";
/// The field of a stream's line that holds [`Signed::goes_by`].
const GOES_BY: &str = "goesBy";

/// The part someone played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Proposed,
    Executed,
    Escalated,
    Approved,
}

impl Role {
    pub const ALL: [Self; 4] = [
        Self::Proposed,
        Self::Executed,
        Self::Escalated,
        Self::Approved,
    ];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Executed => "executed",
            Self::Escalated => "escalated",
            Self::Approved => "approved",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.word() == word)
    }
}

/// What verification found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verification {
    Unsigned,
    Unknown,
    Invalid,
    Revoked,
    Verified,
    Disputed,
    Stale,
}

impl Verification {
    pub const ALL: [Self; 7] = [
        Self::Unsigned,
        Self::Unknown,
        Self::Invalid,
        Self::Revoked,
        Self::Verified,
        Self::Disputed,
        Self::Stale,
    ];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Unsigned => "unsigned",
            Self::Unknown => "unknown",
            Self::Invalid => "invalid",
            Self::Revoked => "revoked",
            Self::Verified => "verified",
            Self::Disputed => "disputed",
            Self::Stale => "stale",
        }
    }
}

/// The character an actor acted as, and who controlled it then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub id: String,
    pub name: String,
    pub controlled_by: String,
}

/// The agent that acted: its session, host and model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub session_id: String,
    pub host: String,
    pub model: Option<String>,
}

/// The canonical payload a signature covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub action: String,
    pub action_id: String,
    pub workspace: String,
    pub targets: Vec<String>,
    pub revision: String,
    pub outcome: String,
    /// A UTC moment; empty for a legacy record line that kept none.
    pub at: String,
    pub actor: String,
    pub role: Role,
    pub character: Option<Character>,
    pub delegation: Option<String>,
    pub agent: Option<Agent>,
    pub key_id: Option<String>,
}

impl Payload {
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "v": VERSION, "action": self.action, "actionId": self.action_id,
            "workspace": self.workspace, "targets": self.targets, "revision": self.revision,
            "outcome": self.outcome, "at": self.at, "actor": self.actor, "role": self.role.word(),
            "character": self.character.as_ref().map(|c| json!({ "id": c.id, "name": c.name, "controlledBy": c.controlled_by })),
            "delegation": self.delegation,
            "agent": self.agent.as_ref().map(|a| json!({ "sessionId": a.session_id, "host": a.host, "model": a.model })),
            "keyId": self.key_id,
        })
    }

    /// The bytes a signature covers: the payload as canonical JSON.
    #[must_use]
    pub fn canonical(&self) -> String {
        crate::json::canonical(&self.to_json())
    }

    /// A payload read back.
    ///
    /// # Errors
    /// A field missing or of the wrong shape, or a version this core does not read.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        if v.get("v").and_then(Value::as_i64) != Some(VERSION) {
            return Err(format!("a payload of a version other than {VERSION}"));
        }
        let targets = v["targets"]
            .as_array()
            .and_then(|all| {
                all.iter()
                    .map(|t| t.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or("targets must be a list of ids")?;
        let role = Role::parse(&text_field(v, "role")?).ok_or("an unknown role")?;
        let character = match v.get("character") {
            None | Some(Value::Null) => None,
            Some(c) => Some(Character {
                id: text_field(c, "id")?,
                name: text_field(c, "name")?,
                controlled_by: text_field(c, "controlledBy")?,
            }),
        };
        let agent = match v.get("agent") {
            None | Some(Value::Null) => None,
            Some(a) => Some(Agent {
                session_id: text_field(a, "sessionId")?,
                host: text_field(a, "host")?,
                model: optional_text_field(a, "model")?,
            }),
        };
        Ok(Self {
            action: text_field(v, "action")?,
            action_id: text_field(v, "actionId")?,
            workspace: text_field(v, "workspace")?,
            targets,
            revision: text_field(v, "revision")?,
            outcome: text_field(v, "outcome")?,
            at: text_field(v, "at")?,
            actor: text_field(v, "actor")?,
            role,
            character,
            delegation: optional_text_field(v, "delegation")?,
            agent,
            key_id: optional_text_field(v, "keyId")?,
        })
    }
}

/// One action as its stream holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub payload: Payload,
    /// The armored signature over the canonical payload; `None` for an unsigned action.
    pub signature: Option<String>,
    /// The computer it was recorded on; empty when it had no name. No signature covers it.
    pub computer: String,
    /// The name the person's other records carry, when their key was registered under another
    /// one. No signature covers it.
    pub goes_by: Option<String>,
}

impl Signed {
    /// Who acted, and on which computer.
    #[must_use]
    pub fn who(&self) -> Actor {
        Actor::new(self.payload.actor.as_str(), self.computer.as_str())
    }

    /// The action as an event of its stream, under its own id so a retry is read once.
    #[must_use]
    pub fn data(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("payload".into(), self.payload.to_json());
        m.insert(
            "signature".into(),
            self.signature.clone().map_or(Value::Null, Value::String),
        );
        if !self.computer.is_empty() {
            m.insert(COMPUTER.into(), self.computer.clone().into());
        }
        if let Some(name) = &self.goes_by {
            m.insert(GOES_BY.into(), name.clone().into());
        }
        m
    }

    /// The action an event records, or why its payload does not read; `None` for an event of
    /// another kind.
    #[must_use]
    pub fn from_event(event: &Event) -> Option<Result<Self, String>> {
        if event.kind != Kind::Action {
            return None;
        }
        Some(
            Payload::from_json(event.data.get("payload").unwrap_or(&Value::Null))
                .and_then(|payload| {
                    if payload.action_id == event.id {
                        Ok(payload)
                    } else {
                        Err(format!(
                            "the event {} carries the action {}",
                            event.id, payload.action_id
                        ))
                    }
                })
                .and_then(|payload| {
                    let line = Value::Object(event.data.clone());
                    Ok(Self {
                        payload,
                        signature: optional_text_field(&line, "signature")?,
                        computer: optional_text_field(&line, COMPUTER)?.unwrap_or_default(),
                        goes_by: optional_text_field(&line, GOES_BY)?,
                    })
                }),
        )
    }
}

/// Where the record an action names stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Current {
    /// At the revision the action names.
    Same,
    /// Moved on to this revision.
    Moved(String),
    /// A decision whose answer no longer says what was signed.
    Reworded,
    /// Not in this clone.
    Missing,
    /// The target names no record a revision is read from.
    NotARecord,
}

/// Whether the action had the authority it needed, checked apart from its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authority {
    pub held: bool,
    pub reason: String,
}

/// What verification found for one action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub verification: Verification,
    pub reason: String,
    pub uncertain_timing: bool,
    /// `None` when there is no verified key whose authority could be weighed.
    pub authority: Option<Authority>,
}

/// A dispute that verified, of the action it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispute {
    pub by: String,
    pub outcome: String,
}

/// What one action is checked against.
pub struct Facts<'a> {
    pub roster: &'a Roster,
    /// The signature holds for the key the payload names.
    pub signature_holds: bool,
    pub current: &'a Current,
    pub disputes: &'a [Dispute],
}

fn verdict(verification: Verification, reason: String) -> Verdict {
    Verdict {
        verification,
        reason,
        uncertain_timing: false,
        authority: None,
    }
}

/// The authority an action needed: a person's own key holds their own; an agent's key holds only
/// what its grant covers, for its own session and delegation, until the grant ends.
#[must_use]
pub fn authority(p: &Payload, key: &Key, at: i64) -> Authority {
    let Some(grant) = key.grant.as_ref().filter(|_| key.kind == KeyKind::Agent) else {
        return Authority {
            held: true,
            reason: format!("{}'s own key", key.person),
        };
    };
    let refuse = |reason: String| Authority {
        held: false,
        reason,
    };
    if !grant.actions.contains(&p.action) {
        return refuse(format!(
            "{}'s grant to {} does not cover {}",
            key.person, grant.session, p.action
        ));
    }
    if let Some(until) = &grant.until {
        if utc_epoch(until).is_none_or(|u| at > u) {
            return refuse(format!(
                "{}'s grant to {} ended at {until}",
                key.person, grant.session
            ));
        }
    }
    if p.agent.as_ref().map(|a| a.session_id.as_str()) != Some(grant.session.as_str()) {
        return refuse(format!(
            "the key belongs to session {}, not to the agent the action names",
            grant.session
        ));
    }
    if grant.delegation.is_some() && p.delegation != grant.delegation {
        return refuse(format!(
            "the grant carries delegation {}, not the one the action names",
            grant.delegation.as_deref().unwrap_or_default()
        ));
    }
    Authority {
        held: true,
        reason: format!("granted by {} to {}", key.person, grant.session),
    }
}

/// Whether the signature and the key behind it hold, before disputes and the record are weighed.
fn signature_verdict(p: &Payload, f: &Facts<'_>, key_id: &str) -> Verdict {
    let Some(key) = f.roster.key(key_id) else {
        return verdict(
            Verification::Unknown,
            format!("the key {key_id} is not in the roster this clone holds"),
        );
    };
    if !f.signature_holds {
        return verdict(
            Verification::Invalid,
            format!("the signature does not hold for {key_id}: the action was changed after it was signed, or signed by another key"),
        );
    }
    let Some(at) = utc_epoch(&p.at) else {
        return verdict(
            Verification::Invalid,
            format!("the time {} is not a UTC moment", p.at),
        );
    };
    if f.roster.workspace.as_deref() != Some(p.workspace.as_str()) {
        return verdict(
            Verification::Invalid,
            format!("signed for the workspace {}, not this one", p.workspace),
        );
    }
    if at < key.added {
        return verdict(
            Verification::Invalid,
            format!(
                "dated {} before its key was registered at {}: a new key cannot sign for the past",
                p.at, key.added_at
            ),
        );
    }
    if p.actor != key.person {
        return verdict(
            Verification::Invalid,
            format!("claims {} but is signed with {}'s key", p.actor, key.person),
        );
    }
    if key.trusted_from.is_none() {
        return verdict(
            Verification::Unknown,
            format!(
                "nobody you trust vouched for {}'s key {key_id}; compare its fingerprint {} with them out of band",
                key.person, key.fingerprint
            ),
        );
    }
    let mut v = if key.revoked_by(at) {
        verdict(
            Verification::Revoked,
            format!(
                "signed at {} after {key_id} was revoked at {}",
                p.at,
                key.revoked_at.as_deref().unwrap_or_default()
            ),
        )
    } else {
        verdict(
            Verification::Verified,
            if key.kind == KeyKind::Agent {
                format!(
                    "signed by an agent, with the key {key_id} that {} gave it",
                    key.person
                )
            } else {
                format!("signed with {}'s trusted key {key_id}", key.person)
            },
        )
    };
    if key.uncertain_since.is_some_and(|since| at >= since) {
        v.uncertain_timing = true;
        v.reason
            .push_str("; made when the roster marks control of this key as uncertain");
    }
    v.authority = Some(authority(p, key, at));
    v
}

/// How one action stands.
#[must_use]
pub fn classify(signed: &Signed, f: &Facts<'_>) -> Verdict {
    let p = &signed.payload;
    let mut v = match (&p.key_id, &signed.signature) {
        (Some(key_id), Some(_)) => signature_verdict(p, f, key_id),
        (Some(key_id), None) => verdict(
            Verification::Invalid,
            format!("names the key {key_id} but carries no signature"),
        ),
        (None, _) => verdict(Verification::Unsigned, "no signature".into()),
    };
    if v.verification == Verification::Verified {
        if let Current::Moved(now) = f.current {
            v.verification = Verification::Stale;
            v.reason = format!(
                "{}; the record moved from revision {} to {now}",
                v.reason, p.revision
            );
        }
    }
    if v.verification == Verification::Verified && *f.current == Current::Reworded {
        v.verification = Verification::Stale;
        v.reason
            .push_str("; the answer no longer says what was signed");
    }
    if let Current::Missing = f.current {
        v.reason
            .push_str("; the record it names is not in this clone");
    }
    if !f.disputes.is_empty() {
        let said: Vec<String> = f
            .disputes
            .iter()
            .map(|d| format!("{}: {}", d.by, d.outcome))
            .collect();
        v.reason = format!("{}; disputed by {}", v.reason, said.join("; "));
        v.verification = Verification::Disputed;
    }
    v
}

/// The approvals that disagree with each other: same targets and revision, other outcomes.
#[must_use]
pub fn conflicts(actions: &[&Payload]) -> BTreeMap<String, Vec<String>> {
    let mut by_subject: BTreeMap<(Vec<String>, String), Vec<&Payload>> = BTreeMap::new();
    for p in actions.iter().filter(|p| p.role == Role::Approved) {
        let mut targets = p.targets.clone();
        targets.sort();
        by_subject
            .entry((targets, p.revision.clone()))
            .or_default()
            .push(p);
    }
    let mut out = BTreeMap::new();
    for group in by_subject.values() {
        for p in group {
            let others: Vec<String> = group
                .iter()
                .filter(|o| o.outcome != p.outcome)
                .map(|o| o.action_id.clone())
                .collect();
            if !others.is_empty() {
                out.insert(p.action_id.clone(), others);
            }
        }
    }
    out
}

/// Whether a claim in `person`'s name should reach them: it does not verify as theirs.
#[must_use]
pub fn alerts(person: &str, payload: &Payload, verification: Verification) -> bool {
    payload.actor == person
        && matches!(
            verification,
            Verification::Unknown | Verification::Invalid | Verification::Revoked
        )
}

#[cfg(test)]
mod tests {
    use super::{
        answer_outcome, answer_stands, for_person, DECISION_ANSWER, DECISION_APPROVE,
        DECISION_LATER, DECISION_RECORD,
    };
    use super::{classify, conflicts, Current, Facts, Payload, Role, Signed, Verification};
    use crate::roster::Roster;

    fn payload(id: &str, outcome: &str) -> Payload {
        Payload {
            action: "item.approve".into(),
            action_id: id.into(),
            workspace: "w".into(),
            targets: vec!["item:aa11".into()],
            revision: "r1".into(),
            outcome: outcome.into(),
            at: "2026-12-01T08:00:00Z".into(),
            actor: "alice".into(),
            role: Role::Approved,
            character: None,
            delegation: None,
            agent: None,
            key_id: None,
        }
    }

    #[test]
    fn a_payload_reads_back_and_its_canonical_form_sorts_keys() {
        let p = payload("a1", "approved");
        assert_eq!(Payload::from_json(&p.to_json()), Ok(p.clone()));
        let text = p.canonical();
        assert!(text.starts_with("{\"action\":\"item.approve\",\"actionId\":\"a1\",\"actor\":"));
        assert!(text.ends_with("\"v\":1,\"workspace\":\"w\"}"));
    }

    #[test]
    fn an_unsigned_action_is_unsigned_and_a_named_key_without_a_signature_is_invalid() {
        let roster = Roster::default();
        let facts = Facts {
            roster: &roster,
            signature_holds: false,
            current: &Current::Same,
            disputes: &[],
        };
        let mut s = Signed {
            payload: payload("a1", "approved"),
            signature: None,
            computer: String::new(),
            goes_by: None,
        };
        assert_eq!(classify(&s, &facts).verification, Verification::Unsigned);
        s.payload.key_id = Some("k1".into());
        assert_eq!(classify(&s, &facts).verification, Verification::Invalid);
        s.signature = Some("sig".into());
        assert_eq!(classify(&s, &facts).verification, Verification::Unknown);
    }

    #[test]
    fn approvals_of_one_revision_with_other_outcomes_conflict() {
        let (a, b, c) = (
            payload("a", "approved"),
            payload("b", "rejected"),
            payload("c", "approved"),
        );
        let found = conflicts(&[&a, &b, &c]);
        assert_eq!(found["a"], ["b"]);
        assert_eq!(found["b"], ["a", "c"]);
    }

    #[test]
    fn a_signed_answer_stands_while_the_decision_says_the_same() {
        let text = |status: &str, said: &str| {
            format!("---\nstatus: {status}\n---\n# Which tax?\n\n## Answer\n\n{status} by Ana\n\n{said}\n")
        };
        let given = answer_outcome("answered", "Prices with\ntax.");
        for outcome in [given.clone(), for_person(&given)] {
            assert!(answer_stands(
                DECISION_ANSWER,
                &outcome,
                &text("answered", "Prices with tax.")
            ));
            assert!(!answer_stands(
                DECISION_ANSWER,
                &outcome,
                &text("answered", "Prices without tax.")
            ));
            assert!(!answer_stands(
                DECISION_ANSWER,
                &outcome,
                &text("rejected", "Prices with tax.")
            ));
        }
        assert!(answer_stands(
            DECISION_APPROVE,
            "approved",
            &text("approved", "")
        ));
        assert!(!answer_stands(
            DECISION_APPROVE,
            "approved",
            &text("rejected", "")
        ));
        assert!(!answer_stands(
            DECISION_RECORD,
            "UTC",
            &text("answered", "local time")
        ));
        assert!(answer_stands(DECISION_LATER, "put-off", &text("open", "")));
    }
}
