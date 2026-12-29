//! Approvals and other actions, recorded with a signature where a key can give one, and disputes of them.

use crate::project::person;
use crate::project::person::Nameless;
use crate::record::attestation::{self as keys, HeldKey, Revision, SigningRules};
use nightshift_domain::attestation::{
    self as domain, Agent, Authority, Character, Payload, Role, Signed, ACTION_TARGET, DISPUTE,
};
use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::fits::{titled, RECORDED_ACTION};
use nightshift_domain::person::Actor;
use nightshift_domain::roster;
use nightshift_domain::roster::{Key, KeyKind, Op};

use super::devices::{append_entry, key_entry, read_roster, signing_device, Read};
use super::{
    failed, held, new_id, now, own_name, setting, unnamed, workspace, AttestError, Context, Done,
    Presence, Signer,
};

/// What an agent's grant covers.
pub struct GrantRequest<'a> {
    pub session: &'a str,
    pub actions: &'a [String],
    pub until: Option<&'a str>,
    pub delegation: Option<&'a str>,
}

/// Give the agent session a key of its own, registered under the person's trusted device and
/// scoped to `actions` until `until`: the agent then signs as itself, never as the person.
///
/// # Errors
/// No actions, an end that is not a future UTC moment, or no trusted device of the person's is
/// held here.
pub fn grant(ctx: &Context<'_>, presence: Presence, g: &GrantRequest<'_>) -> Done<HeldKey> {
    match presence {
        Presence::Clicked | Presence::Confirmed => {}
        Presence::Setting => {
            let set = setting(ctx)?;
            if !set.sign_what_i_do {
                return Err(AttestError::Refused(
                    "a grant from the setting is made only while Sign what I do is on".into(),
                ));
            }
            if g.actions.iter().any(|a| !set.covers(a)) {
                return Err(AttestError::Refused(
                    "a grant from the setting covers only the acts the person chose to sign".into(),
                ));
            }
        }
        Presence::Said => {
            return Err(AttestError::Refused(
                "a grant is made by the person, or when they turned signing on; a chat yes does not grant a key"
                    .into(),
            ));
        }
    }
    if g.actions.is_empty() || g.actions.iter().any(|a| a.trim().is_empty()) {
        return Err(AttestError::Invalid(
            "a grant names the actions it covers; an empty list grants nothing".into(),
        ));
    }
    if g.session.trim().is_empty() {
        return Err(AttestError::Invalid(
            "a grant names the agent session it is for".into(),
        ));
    }
    if let Some(until) = g.until {
        match utc_epoch(until) {
            Some(end) if end > now(ctx)?.1 => {}
            Some(_) => {
                return Err(AttestError::Invalid(format!(
                    "the grant would end at {until}, already past"
                )))
            }
            None => {
                return Err(AttestError::Invalid(format!(
                    "{until} is not a UTC moment such as 2026-12-01T08:00:00Z"
                )))
            }
        }
    }
    let read = read_roster(ctx)?;
    let voucher = signing_device(ctx, &read)?;
    let key = keys::generate(
        ctx.vault,
        &voucher.person,
        KeyKind::Agent,
        &format!("agent {}", g.session),
        Some(g.session),
    )
    .map_err(failed)?;
    let mut entry = key_entry(ctx, Op::Register, &key)?;
    entry.grant = Some(roster::Grant {
        actions: g.actions.to_vec(),
        until: g.until.map(str::to_owned),
        session: g.session.to_owned(),
        delegation: g.delegation.map(str::to_owned),
    });
    append_entry(ctx, entry, &voucher)?;
    Ok(key)
}

/// An action to record.
#[derive(Debug, Clone, Default)]
pub struct ActionRequest {
    pub action: String,
    pub targets: Vec<String>,
    pub outcome: String,
    pub role: Option<Role>,
    /// The id a retry reuses, so recording it again changes nothing; fresh when absent.
    pub action_id: Option<String>,
    /// The revision the caller read; refused when the record has moved since.
    pub revision: Option<String>,
    /// The shift whose stream it goes to; the workspace's when absent.
    pub run: Option<String>,
    /// Who acted, for an unsigned action only; a signed one is its key's person.
    pub actor: Option<String>,
    pub character: Option<Character>,
    pub delegation: Option<String>,
    pub agent: Option<Agent>,
}

/// What recording an action did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub signed: Signed,
    /// False when the action was already recorded under its id.
    pub new: bool,
    /// What the rules ask the person to hear about an unsigned action.
    pub warning: Option<String>,
}

pub(super) fn rules(ctx: &Context<'_>) -> Done<SigningRules> {
    keys::signing_rules(ctx.site).map_err(failed)
}

/// The revision the action binds to: the first target that names a record, as it is now.
pub(super) fn revision(ctx: &Context<'_>, req: &ActionRequest) -> Done<String> {
    for t in &req.targets {
        match keys::revision_of(ctx.site, t) {
            Revision::NotARecord => {}
            Revision::Missing => {
                return Err(AttestError::Unknown(format!(
                    "the record {t} names is not in this clone"
                )))
            }
            Revision::At(now) => {
                if let Some(read) = req.revision.as_ref().filter(|r| **r != now) {
                    return Err(AttestError::Refused(format!(
                        "{t} moved from revision {read} to {now}; read it again before acting on it"
                    )));
                }
                return Ok(now);
            }
        }
    }
    Ok(req.revision.clone().unwrap_or_default())
}

/// The key of a grant in this project that lets `session` sign `req` now. A session may hold
/// several, each for its own actions, delegation and end; with none that does, the reason is the
/// last one's.
fn agent_key(
    ctx: &Context<'_>,
    read: &Read,
    session: &str,
    req: &ActionRequest,
    at: i64,
) -> Done<HeldKey> {
    let mut refusal = format!(
        "no grant in this project gave session {session} a key; the person grants one on the app's signatures page or with ns keys grant"
    );
    for key in held(ctx)? {
        if key.kind != KeyKind::Agent || key.session.as_deref() != Some(session) {
            continue;
        }
        // A key no entry of this roster names is another project's.
        let Some(listed) = read.roster.key(&key.key_id) else {
            continue;
        };
        if listed.revoked_by(at) {
            refusal = format!("session {session}'s grant was revoked");
            continue;
        }
        let Authority { held, reason } = granted(listed, session, req, at);
        if held {
            return Ok(key);
        }
        refusal = reason;
    }
    Err(AttestError::Refused(refusal))
}

/// Whether the grant behind `listed` lets `session` sign `req` at `at`.
fn granted(listed: &Key, session: &str, req: &ActionRequest, at: i64) -> Authority {
    let probe = Payload {
        action: req.action.clone(),
        action_id: String::new(),
        workspace: String::new(),
        targets: Vec::new(),
        revision: String::new(),
        outcome: String::new(),
        at: String::new(),
        actor: String::new(),
        role: Role::Executed,
        character: None,
        delegation: req.delegation.clone(),
        agent: Some(Agent {
            session_id: session.to_owned(),
            host: String::new(),
            model: None,
        }),
        key_id: None,
    };
    domain::authority(&probe, listed, at)
}

/// Who a key signs as: the name it was registered under, on the person's computer.
pub(super) fn signed_by(ctx: &Context<'_>, key: &HeldKey) -> Done<Actor> {
    Ok(Actor::new(key.person.as_str(), setting(ctx)?.computer))
}

/// Who an unsigned action says acted: `by` when it names somebody, else the person; nobody when
/// neither has a name.
fn unsigned_by(ctx: &Context<'_>, by: &str) -> Done<Actor> {
    match person::acting_as(Some(ctx.vault.folder()), ctx.site, by) {
        Err(Nameless::Nobody) => Ok(Actor::default()),
        said => said.map_err(unnamed),
    }
}

/// Record an action, signed as `signer` says. A person signs with one of their own trusted
/// device keys; an agent with its session's granted key, within the grant; an unsigned action is
/// refused when the rules require a signature for it.
///
/// # Errors
/// Refused as above, a target whose record is missing or moved, or the stream cannot be written.
pub fn record(ctx: &Context<'_>, signer: Signer<'_>, req: &ActionRequest) -> Done<Recorded> {
    if req.action.trim().is_empty() || req.targets.is_empty() {
        return Err(AttestError::Invalid(
            "an action names what it is and at least one target".into(),
        ));
    }
    let rules = rules(ctx)?;
    let read = read_roster(ctx)?;
    let (at, epoch) = now(ctx)?;
    let revision = revision(ctx, req)?;
    let (key, who, warning) = match signer {
        Signer::Unsigned => {
            if rules.require.contains(&req.action) {
                return Err(AttestError::Refused(format!(
                    "the rules require a verified signature for {} (signing.require); sign it with your key",
                    req.action
                )));
            }
            let who = unsigned_by(ctx, req.actor.as_deref().unwrap_or_default())?;
            let warning = rules.warn.then(|| {
                format!(
                    "{} is recorded unsigned: nothing proves who did it",
                    req.action
                )
            });
            (None, who, warning)
        }
        Signer::Person(_) => {
            let key = signing_device(ctx, &read)?;
            let who = signed_by(ctx, &key)?;
            (Some(key), who, None)
        }
        Signer::Agent(session) => {
            if rules.require.contains(&req.action) && setting(ctx)?.sign_what_i_do {
                return Err(AttestError::Refused(format!(
                    "the rules require your own signature for {} (signing.require); an agent's key does not count while Sign what I do is on",
                    req.action
                )));
            }
            let key = agent_key(ctx, &read, session, req, epoch)?;
            let who = signed_by(ctx, &key)?;
            (Some(key), who, None)
        }
    };
    let agent = match signer {
        Signer::Agent(session) => Some(req.agent.clone().unwrap_or(Agent {
            session_id: session.to_owned(),
            host: String::new(),
            model: None,
        })),
        _ => req.agent.clone(),
    };
    let payload = Payload {
        action: req.action.clone(),
        action_id: match &req.action_id {
            Some(id) => id.clone(),
            None => new_id()?,
        },
        workspace: workspace(ctx, &read)?,
        targets: req.targets.clone(),
        revision,
        outcome: req.outcome.clone(),
        at,
        actor: who.person,
        role: req.role.unwrap_or(Role::Executed),
        character: req.character.clone(),
        delegation: req.delegation.clone(),
        agent,
        key_id: key.as_ref().map(|k| k.key_id.clone()),
    };
    let signature = match &key {
        Some(k) => Some(
            keys::sign(
                ctx.vault,
                k,
                domain::NAMESPACE,
                payload.canonical().as_bytes(),
            )
            .map_err(failed)?,
        ),
        None => None,
    };
    let goes_by = match &key {
        Some(k) => own_name(ctx)?.filter(|name| *name != k.person),
        None => None,
    };
    let action = Signed {
        payload,
        signature,
        computer: who.computer,
        goes_by,
    };
    let new =
        keys::append_action(ctx.site, req.run.as_deref(), &ctx.writer, &action).map_err(failed)?;
    Ok(Recorded {
        signed: action,
        new,
        warning,
    })
}

/// Dispute an action, as a new signed action of the person's: the original stays as it was.
///
/// # Errors
/// No such action, or the person cannot sign.
pub fn dispute(
    ctx: &Context<'_>,
    presence: Presence,
    action_id: &str,
    reason: &str,
) -> Done<Recorded> {
    if reason.trim().is_empty() {
        return Err(AttestError::Invalid("a dispute says why".into()));
    }
    let (merged, _) = keys::actions(ctx.site).map_err(failed)?;
    let original = merged
        .events
        .iter()
        .find(|e| e.id == action_id)
        .and_then(Signed::from_event)
        .ok_or_else(|| {
            let latest = merged.events.iter().rev().filter_map(Signed::from_event);
            let named = latest
                .flatten()
                .map(|s| titled(&s.payload.action_id, &s.payload.action));
            AttestError::Unknown(RECORDED_ACTION.refusal(action_id, named))
        })?
        .map_err(AttestError::Invalid)?;
    let req = ActionRequest {
        action: DISPUTE.to_owned(),
        targets: vec![format!("{ACTION_TARGET}{action_id}")],
        outcome: format!("disputed: {}", reason.trim()),
        role: Some(Role::Escalated),
        revision: Some(nightshift_domain::digest::sha256_hex(
            original.payload.canonical().as_bytes(),
        )),
        ..ActionRequest::default()
    };
    record(ctx, Signer::Person(presence), &req)
}
