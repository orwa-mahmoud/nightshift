//! Attributed actions and the keys behind them: registering, endorsing, rotating and revoking a
//! person's device keys, granting an agent a scoped key of its own, signing an action, disputing
//! one, and verifying every action a clone holds. A person's key signs only with the person
//! present: their own click in the app or their confirmation in a terminal, never an agent's
//! call. Authority is weighed apart from whether a signature holds, and verification never
//! claims completeness.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use nightshift_domain::attestation::{
    self as domain, Agent, Authority, Character, Current, Dispute, Facts, Payload, Role, Signed,
    Verdict, Verification, ACTION_TARGET, DISPUTE,
};
use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::roster::{
    self, Authorization, Entry, HandTrust, Key, KeyKind, Line, Op, Roster,
};
use nightshift_infra::attestation::{
    self as infra, HeldKey, Introduced, Revision, SigningRules, TrustStore, Vault,
};
use nightshift_infra::older_records::ShiftAt;
use nightshift_infra::site::Site;

use crate::ports::Signatures;

/// How the person showed they were there: a click on the app's own screen, or their typed
/// confirmation in a terminal. Only a transport that saw it constructs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Clicked,
    Confirmed,
}

/// Who signs an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signer<'a> {
    /// The person, with one of their own device keys.
    Person(Presence),
    /// An agent, with the key its grant gave its session.
    Agent(&'a str),
    /// Nobody: an ordinary unsigned record.
    Unsigned,
}

/// Why an operation did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttestError {
    /// Not allowed as asked: no key, no grant, a rule that requires a signature.
    Refused(String),
    /// The request does not hold: a fingerprint that differs, a key that is not the person's.
    Invalid(String),
    /// No such key or action.
    Unknown(String),
    /// A file, the keychain or `ssh-keygen` failed.
    Failed(String),
}

impl AttestError {
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Refused(m) | Self::Invalid(m) | Self::Unknown(m) | Self::Failed(m) => m,
        }
    }
}

type Done<T> = Result<T, AttestError>;

fn failed(e: String) -> AttestError {
    AttestError::Failed(e)
}

/// One person's view of one workspace: where it is, their keys and the stream they write.
pub struct Context<'a> {
    pub site: &'a Site,
    pub vault: &'a Vault,
    pub signatures: &'a dyn Signatures,
    /// The stream this person's actions and roster entries go to on this machine.
    pub writer: String,
    /// Now, as a UTC moment.
    pub clock: &'a dyn Fn() -> String,
}

/// The stream the person's actions go to on this machine.
#[must_use]
pub fn writer() -> String {
    nightshift_infra::events::writer("attest")
}

/// The roster as it stands, every entry's signature checked.
struct Read {
    roster: Roster,
    unreadable: Vec<String>,
}

fn entry_holds(sig: &dyn Signatures, keys: &BTreeMap<String, String>, l: &Line) -> Done<bool> {
    let (Some(signature), Some(public)) = (&l.signature, keys.get(&l.entry.signed_by)) else {
        return Ok(false);
    };
    sig.verify(
        public,
        roster::NAMESPACE,
        l.entry.canonical().as_bytes(),
        signature,
    )
    .map_err(failed)
}

fn read_roster(ctx: &Context<'_>, trust: &TrustStore) -> Done<Read> {
    let (lines, unreadable) = infra::roster(ctx.site).map_err(failed)?;
    let keys = roster::public_keys(&lines);
    let signed = lines
        .iter()
        .map(|l| entry_holds(ctx.signatures, &keys, l))
        .collect::<Done<Vec<bool>>>()?;
    let roster = roster::evaluate(&lines, &signed, &trust.keys);
    Ok(Read { roster, unreadable })
}

fn trust(ctx: &Context<'_>) -> Done<TrustStore> {
    infra::trust_store(ctx.vault).map_err(failed)
}

fn me(trust: &TrustStore) -> Done<String> {
    trust.person.clone().ok_or_else(|| {
        AttestError::Refused(
            "this user folder has no key yet: register one with ns keys register --person <name>"
                .into(),
        )
    })
}

/// Now, as the context's clock tells it: the UTC moment and its epoch.
fn now(ctx: &Context<'_>) -> Done<(String, i64)> {
    let at = (ctx.clock)();
    let epoch =
        utc_epoch(&at).ok_or_else(|| failed(format!("the clock gave {at}, not a UTC moment")))?;
    Ok((at, epoch))
}

fn new_id() -> Done<String> {
    nightshift_infra::ids::uuid().map_err(failed)
}

/// The workspace id the roster names, written first when it names none.
fn workspace(ctx: &Context<'_>, read: &Read) -> Done<String> {
    if let Some(w) = &read.roster.workspace {
        return Ok(w.clone());
    }
    let id = new_id()?;
    let entry = Entry {
        id: new_id()?,
        at: now(ctx)?.0,
        op: Op::Workspace,
        workspace: id.clone(),
        key_id: String::new(),
        person: String::new(),
        public_key: String::new(),
        kind: KeyKind::Device,
        label: String::new(),
        grant: None,
        recovery: None,
        uncertain_since: None,
        replaced_by: None,
        signed_by: String::new(),
    };
    infra::append_roster(
        ctx.site,
        &ctx.writer,
        &Line {
            entry,
            signature: None,
        },
    )
    .map_err(failed)?;
    Ok(id)
}

fn held(ctx: &Context<'_>) -> Done<Vec<HeldKey>> {
    ctx.signatures.held().map_err(failed)
}

/// One of the person's own trusted device keys held here and standing now, other than `besides`.
fn own_device(
    ctx: &Context<'_>,
    read: &Read,
    person: &str,
    besides: &str,
) -> Done<Option<HeldKey>> {
    let at = now(ctx)?.1;
    let held = held(ctx)?;
    Ok(read
        .roster
        .trusted_devices(person)
        .filter(|k| k.key_id != besides && k.trusted_at(at))
        .find_map(|k| held.iter().find(|h| h.key_id == k.key_id).cloned()))
}

/// Sign `entry` with `key` and append it to the roster.
fn append_entry(ctx: &Context<'_>, mut entry: Entry, key: &HeldKey) -> Done<Entry> {
    entry.signed_by.clone_from(&key.key_id);
    let signature = ctx
        .signatures
        .sign(key, roster::NAMESPACE, entry.canonical().as_bytes())
        .map_err(failed)?;
    infra::append_roster(
        ctx.site,
        &ctx.writer,
        &Line {
            entry: entry.clone(),
            signature: Some(signature),
        },
    )
    .map_err(failed)?;
    Ok(entry)
}

fn key_entry(ctx: &Context<'_>, op: Op, key: &HeldKey) -> Done<Entry> {
    Ok(Entry {
        id: new_id()?,
        at: now(ctx)?.0,
        op,
        workspace: String::new(),
        key_id: key.key_id.clone(),
        person: key.person.clone(),
        public_key: if op == Op::Register {
            key.public_key.clone()
        } else {
            String::new()
        },
        kind: key.kind,
        label: key.label.clone(),
        grant: None,
        recovery: None,
        uncertain_since: None,
        replaced_by: None,
        signed_by: String::new(),
    })
}

fn trust_own(ctx: &Context<'_>, mut store: TrustStore, person: &str, key: &HeldKey) -> Done<()> {
    let fingerprint = roster::fingerprint(&key.public_key)
        .ok_or_else(|| failed(format!("the new key {} cannot be read", key.key_id)))?;
    store.person = Some(person.to_owned());
    store.keys.push(HandTrust {
        key_id: key.key_id.clone(),
        fingerprint,
    });
    infra::save_trust(ctx.vault, &store).map_err(failed)
}

/// Register a new device key for the person: signed by another of their trusted devices held
/// here when there is one, by itself otherwise, and as a recovery when `recovery` names the
/// out-of-band confirmation. The person's own trust store trusts it, since they made it.
///
/// # Errors
/// A name other than the one this user folder signs as, or the key cannot be made or kept.
pub fn register(
    ctx: &Context<'_>,
    _presence: Presence,
    person: Option<&str>,
    label: &str,
    recovery: Option<&str>,
) -> Done<HeldKey> {
    let store = trust(ctx)?;
    let person = match (person, &store.person) {
        (Some(named), Some(own)) if named != own => {
            return Err(AttestError::Invalid(format!(
                "this user folder signs as {own}, not {named}"
            )))
        }
        (Some(named), _) => named.to_owned(),
        (None, Some(own)) => own.clone(),
        (None, None) => {
            return Err(AttestError::Invalid(
                "name the person the key is for with --person".into(),
            ))
        }
    };
    if person.trim().is_empty() {
        return Err(AttestError::Invalid(
            "a person's name cannot be empty".into(),
        ));
    }
    let read = read_roster(ctx, &store)?;
    workspace(ctx, &read)?;
    let voucher = if recovery.is_some() {
        None
    } else {
        own_device(ctx, &read, &person, "")?
    };
    let key = ctx
        .signatures
        .generate(&person, KeyKind::Device, label, None)
        .map_err(failed)?;
    let mut entry = key_entry(ctx, Op::Register, &key)?;
    entry.recovery = recovery.map(str::to_owned);
    append_entry(ctx, entry, voucher.as_ref().unwrap_or(&key))?;
    trust_own(ctx, store, &person, &key)?;
    Ok(key)
}

fn roster_key<'a>(read: &'a Read, key_id: &str) -> Done<&'a Key> {
    read.roster
        .key(key_id)
        .ok_or_else(|| AttestError::Unknown(format!("the roster holds no key {key_id}")))
}

fn own_key<'a>(read: &'a Read, key_id: &str, person: &str) -> Done<&'a Key> {
    let key = roster_key(read, key_id)?;
    if key.person != person {
        return Err(AttestError::Invalid(format!(
            "{key_id} is {}'s key, not yours",
            key.person
        )));
    }
    Ok(key)
}

/// Vouch, with one of the person's trusted devices held here, for another key of theirs: how a
/// new device or a recovery comes to be trusted by everyone who trusts the first.
///
/// # Errors
/// The key is not the person's, or no trusted device of theirs is held here.
pub fn endorse(ctx: &Context<'_>, _presence: Presence, key_id: &str) -> Done<Entry> {
    let store = trust(ctx)?;
    let person = me(&store)?;
    let read = read_roster(ctx, &store)?;
    let subject = own_key(&read, key_id, &person)?.clone();
    let voucher = own_device(ctx, &read, &person, key_id)?.ok_or_else(|| {
        AttestError::Refused(format!(
            "no other trusted device of {person}'s is held in this user folder to vouch for {key_id}"
        ))
    })?;
    let mut entry = key_entry(ctx, Op::Endorse, &voucher)?;
    entry.key_id = subject.key_id;
    entry.kind = subject.kind;
    entry.label = subject.label;
    append_entry(ctx, entry, &voucher)
}

/// Revoke one of the person's keys from now on: signed by the key itself when it is held here,
/// else by another of their trusted devices, so a lost device is revoked from another one.
/// `uncertain_since` marks from when control of the key is in doubt.
///
/// # Errors
/// The key is not the person's, or nothing held here may revoke it.
pub fn revoke(
    ctx: &Context<'_>,
    _presence: Presence,
    key_id: &str,
    uncertain_since: Option<&str>,
    replaced_by: Option<&str>,
) -> Done<Entry> {
    let store = trust(ctx)?;
    let person = me(&store)?;
    if let Some(since) = uncertain_since {
        if utc_epoch(since).is_none() {
            return Err(AttestError::Invalid(format!(
                "{since} is not a UTC moment such as 2026-12-01T08:00:00Z"
            )));
        }
    }
    let read = read_roster(ctx, &store)?;
    let subject = own_key(&read, key_id, &person)?.clone();
    let signer = match held(ctx)?.into_iter().find(|h| h.key_id == key_id) {
        Some(own) => own,
        None => own_device(ctx, &read, &person, key_id)?.ok_or_else(|| {
            AttestError::Refused(format!(
                "neither {key_id} nor another trusted device of {person}'s is held in this user folder"
            ))
        })?,
    };
    let mut entry = key_entry(ctx, Op::Revoke, &signer)?;
    entry.key_id = subject.key_id;
    entry.kind = subject.kind;
    entry.label = subject.label;
    entry.uncertain_since = uncertain_since.map(str::to_owned);
    entry.replaced_by = replaced_by.map(str::to_owned);
    append_entry(ctx, entry, &signer)
}

/// Replace one of the person's held keys: a new key registered under the old one's signature,
/// and the old one revoked in its favour.
///
/// # Errors
/// The key is not held here, or a step fails.
pub fn rotate(ctx: &Context<'_>, presence: Presence, key_id: &str) -> Done<HeldKey> {
    let store = trust(ctx)?;
    let person = me(&store)?;
    let read = read_roster(ctx, &store)?;
    let old_key = own_key(&read, key_id, &person)?;
    if old_key.revoked.is_some() {
        return Err(AttestError::Refused(format!("{key_id} is already revoked")));
    }
    let old = held(ctx)?
        .into_iter()
        .find(|h| h.key_id == key_id)
        .ok_or_else(|| {
            AttestError::Refused(format!(
                "{key_id} is not held in this user folder; revoke it from another device and register a new key"
            ))
        })?;
    let new = ctx
        .signatures
        .generate(&person, KeyKind::Device, &old.label, None)
        .map_err(failed)?;
    append_entry(ctx, key_entry(ctx, Op::Register, &new)?, &old)?;
    trust_own(ctx, store, &person, &new)?;
    revoke(ctx, presence, key_id, None, Some(&new.key_id))?;
    Ok(new)
}

/// Record in the person's own trust store that they compared `fingerprint` with the key's holder
/// out of band; refused when it is not the fingerprint the roster holds.
///
/// # Errors
/// No such key, or the fingerprint differs.
pub fn trust_key(
    ctx: &Context<'_>,
    _presence: Presence,
    key_id: &str,
    fingerprint: &str,
) -> Done<()> {
    let mut store = trust(ctx)?;
    let read = read_roster(ctx, &store)?;
    let key = roster_key(&read, key_id)?;
    if key.fingerprint != fingerprint {
        return Err(AttestError::Invalid(format!(
            "the roster holds {} for {key_id}, not the fingerprint you compared; do not trust it",
            key.fingerprint
        )));
    }
    if !store.keys.iter().any(|h| h.key_id == key_id) {
        store.keys.push(HandTrust {
            key_id: key_id.to_owned(),
            fingerprint: fingerprint.to_owned(),
        });
    }
    infra::save_trust(ctx.vault, &store).map_err(failed)
}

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
pub fn grant(ctx: &Context<'_>, _presence: Presence, g: &GrantRequest<'_>) -> Done<HeldKey> {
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
    let store = trust(ctx)?;
    let person = me(&store)?;
    let read = read_roster(ctx, &store)?;
    let voucher = own_device(ctx, &read, &person, "")?.ok_or_else(|| {
        AttestError::Refused(format!(
            "no trusted device of {person}'s is held in this user folder to grant from"
        ))
    })?;
    let key = ctx
        .signatures
        .generate(
            &person,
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

fn rules(ctx: &Context<'_>) -> Done<SigningRules> {
    infra::signing_rules(ctx.site).map_err(failed)
}

/// The revision the action binds to: the first target that names a record, as it is now.
fn revision(ctx: &Context<'_>, req: &ActionRequest) -> Done<String> {
    for t in &req.targets {
        match infra::revision_of(ctx.site, t) {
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
    let store = trust(ctx)?;
    let read = read_roster(ctx, &store)?;
    let (at, epoch) = now(ctx)?;
    let revision = revision(ctx, req)?;
    let (key, actor, warning) = match signer {
        Signer::Unsigned => {
            if rules.require.contains(&req.action) {
                return Err(AttestError::Refused(format!(
                    "the rules require a verified signature for {} (signing.require); sign it with your key",
                    req.action
                )));
            }
            let actor = req
                .actor
                .clone()
                .or_else(|| store.person.clone())
                .unwrap_or_else(|| nightshift_infra::git::user_name(ctx.site));
            let warning = rules.warn.then(|| {
                format!(
                    "{} is recorded unsigned: nothing proves who did it",
                    req.action
                )
            });
            (None, actor, warning)
        }
        Signer::Person(_) => {
            let person = me(&store)?;
            let key = own_device(ctx, &read, &person, "")?.ok_or_else(|| {
                AttestError::Refused(format!(
                    "no trusted, unrevoked device key of {person}'s is held in this user folder"
                ))
            })?;
            (Some(key), person, None)
        }
        Signer::Agent(session) => {
            let key = agent_key(ctx, &read, session, req, epoch)?;
            let person = key.person.clone();
            (Some(key), person, None)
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
        actor,
        role: req.role.unwrap_or(Role::Executed),
        character: req.character.clone(),
        delegation: req.delegation.clone(),
        agent,
        key_id: key.as_ref().map(|k| k.key_id.clone()),
    };
    let signature = match &key {
        Some(k) => Some(
            ctx.signatures
                .sign(k, domain::NAMESPACE, payload.canonical().as_bytes())
                .map_err(failed)?,
        ),
        None => None,
    };
    let action = Signed { payload, signature };
    let new =
        infra::append_action(ctx.site, req.run.as_deref(), &ctx.writer, &action).map_err(failed)?;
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
    let (merged, _) = infra::actions(ctx.site).map_err(failed)?;
    let original = merged
        .events
        .iter()
        .find(|e| e.id == action_id)
        .and_then(Signed::from_event)
        .ok_or_else(|| AttestError::Unknown(format!("no action {action_id} in this clone")))?
        .map_err(AttestError::Invalid)?;
    let req = ActionRequest {
        action: DISPUTE.to_owned(),
        targets: vec![format!("{ACTION_TARGET}{action_id}")],
        outcome: format!("disputed: {}", reason.trim()),
        role: Some(Role::Escalated),
        revision: Some(nightshift_domain::punch::digest_bytes(
            original.payload.canonical().as_bytes(),
        )),
        ..ActionRequest::default()
    };
    record(ctx, Signer::Person(presence), &req)
}

/// One action as verification found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub payload: Payload,
    pub verdict: Verdict,
    pub introduced: Option<Introduced>,
    pub conflicts: Vec<String>,
    /// The rules require a verified signature for it.
    pub required: bool,
}

impl Checked {
    /// Whether a rule that requires a verified signature for it is not met.
    #[must_use]
    pub fn breaks_rule(&self) -> bool {
        self.required
            && (self.verdict.verification != Verification::Verified
                || self.verdict.authority.as_ref().is_some_and(|a| !a.held))
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "payload": self.payload.to_json(),
            "verification": self.verdict.verification.word(),
            "reason": self.verdict.reason,
            "uncertainTiming": self.verdict.uncertain_timing,
            "authority": self.verdict.authority.as_ref().map(|a| json!({ "held": a.held, "reason": a.reason })),
            "required": self.required,
            "introduced": self.introduced.as_ref().map(|i| json!({ "commit": i.commit, "author": i.author, "pullRequest": i.pull_request })),
            "conflicts": self.conflicts,
        })
    }
}

/// Everything verification found in this clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub actions: Vec<Checked>,
    /// Streams, lines, entries or records the clone cannot account for.
    pub missing_history: Vec<String>,
}

impl Report {
    #[must_use]
    pub fn to_json(&self, only: Option<&dyn Fn(&Checked) -> bool>) -> Value {
        let actions: Vec<Value> = self
            .actions
            .iter()
            .filter(|c| only.is_none_or(|keep| keep(c)))
            .map(Checked::to_json)
            .collect();
        match only {
            Some(_) => json!({ "actions": actions }),
            None => {
                json!({ "actions": actions, "missingHistory": self.missing_history, "incomplete": true })
            }
        }
    }
}

/// The path an unsigned record line's id is made from: where layout 3 kept the record of the plan
/// or shift `name`, read from the layout table's `key` rows, so the id an entry was first given
/// stays the same in every layout. `None` when the table keeps no such row.
fn record_id_path(site: &Site, key: &str, name: &str) -> Option<String> {
    let path = site
        .table()
        .path_at(nightshift_domain::layout::FIRST_SHIFT_FOLDER_LAYOUT, key)?;
    Some(if path.contains('*') {
        path.replacen('*', name, 1)
    } else {
        format!("{path}/{name}.md")
    })
}

/// One plan record: the plan it is of, its file, and the path the ids of its lines are made from.
struct PlanRecord {
    plan: String,
    file: std::path::PathBuf,
    id_path: String,
}

/// Every plan record of the project: staged, in a waiting plan's folder, in a live shift's and in a
/// filed one's, the filed ones last.
fn plan_records(site: &Site, filed: &[ShiftAt]) -> Vec<PlanRecord> {
    let ns = site.state().root();
    let rel = |p: &std::path::Path| {
        p.strip_prefix(ns)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let of = |key: &str, plan: String, file: std::path::PathBuf| PlanRecord {
        id_path: record_id_path(site, key, &plan).unwrap_or_else(|| rel(&file)),
        plan,
        file,
    };
    let mut out: Vec<PlanRecord> = site
        .path("plan-records")
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .filter_map(|file| {
            Some(PlanRecord {
                plan: file.file_stem()?.to_string_lossy().into_owned(),
                id_path: rel(&file),
                file,
            })
        })
        .collect();
    for plan in nightshift_infra::plans::waiting(site) {
        if let Some(p) = nightshift_infra::plans::path_in(site, "plan-history", &plan.key) {
            out.push(of("plan-records", plan.key, p));
        }
    }
    for run in nightshift_domain::layout::shifts(site.state()) {
        if let Some(p) = site.for_shift(&run).path("shift-plan-record") {
            out.push(of("shift-plan-record", run, p));
        }
    }
    out.sort_by(|a, b| (&a.plan, &a.file).cmp(&(&b.plan, &b.file)));
    // Once filed, a record keeps the ids it had live.
    out.extend(filed.iter().filter_map(|s| {
        let file = ns.join(s.plan_record(site)?);
        Some(of("shift-plan-record", s.started_as().to_owned(), file))
    }));
    out
}

/// The plan records' action lines no signed action already records: legacy and unsigned work.
fn record_lines(site: &Site, filed: &[ShiftAt], signed: &[&Payload]) -> Vec<Payload> {
    let id_of = |path: &str, n: usize| {
        let digest = nightshift_domain::punch::digest_bytes(format!("{path}:{n}").as_bytes());
        format!("record-{}", &digest[..16])
    };
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for record in plan_records(site, filed) {
        let target = format!("plan:{}", record.plan);
        for (n, (action, name, rev)) in nightshift_infra::plan_record::lines(&record.file)
            .into_iter()
            .enumerate()
        {
            let word = format!("plan.{action}");
            let recorded = signed.iter().any(|p| {
                p.action == word
                    && p.actor == name
                    && p.revision == rev
                    && p.targets.contains(&target)
            });
            if recorded {
                continue;
            }
            let mut action_id = id_of(&record.id_path, n);
            if !taken.insert(action_id.clone()) {
                // Another shift of the same name has a line there.
                action_id = id_of(
                    &record.file.strip_prefix(site.state().root()).map_or_else(
                        |_| record.file.display().to_string(),
                        |rel| rel.to_string_lossy().replace('\\', "/"),
                    ),
                    n,
                );
                taken.insert(action_id.clone());
            }
            out.push(Payload {
                action_id,
                workspace: String::new(),
                targets: vec![target.clone()],
                revision: rev,
                outcome: action.clone(),
                at: String::new(),
                actor: name,
                role: match action.as_str() {
                    "approved" => Role::Approved,
                    "proposed" => Role::Proposed,
                    _ => Role::Executed,
                },
                action: word,
                character: None,
                delegation: None,
                agent: None,
                key_id: None,
            });
        }
    }
    out
}

fn signature_holds(ctx: &Context<'_>, roster: &Roster, s: &Signed) -> Done<bool> {
    let (Some(key_id), Some(sig)) = (&s.payload.key_id, &s.signature) else {
        return Ok(false);
    };
    let Some(key) = roster.key(key_id) else {
        return Ok(false);
    };
    ctx.signatures
        .verify(
            &key.public_key,
            domain::NAMESPACE,
            s.payload.canonical().as_bytes(),
            sig,
        )
        .map_err(failed)
}

/// The disputes that verified, by the action each names; `judged` says how action `i` stands
/// before any dispute is weighed.
fn disputes(
    actions: &[(Signed, bool)],
    judged: impl Fn(usize) -> Verification,
) -> BTreeMap<String, Vec<Dispute>> {
    let mut out: BTreeMap<String, Vec<Dispute>> = BTreeMap::new();
    for (i, (s, _)) in actions.iter().enumerate() {
        if s.payload.action != DISPUTE || judged(i) != Verification::Verified {
            continue;
        }
        for t in &s.payload.targets {
            if let Some(id) = t.strip_prefix(ACTION_TARGET) {
                out.entry(id.to_owned()).or_default().push(Dispute {
                    by: s.payload.actor.clone(),
                    outcome: s.payload.outcome.clone(),
                });
            }
        }
    }
    out
}

/// Check every action the clone holds against the roster and the person's own trust store.
///
/// # Errors
/// A stream, the roster or the rules cannot be read, or no signature can be checked at all.
pub fn verify(ctx: &Context<'_>) -> Done<Report> {
    let rules = rules(ctx)?;
    let store = trust(ctx)?;
    let read = read_roster(ctx, &store)?;
    let (merged, streams) = infra::actions(ctx.site).map_err(failed)?;
    let mut missing: Vec<String> = merged
        .unreadable
        .iter()
        .map(|at| format!("{at} is not a readable line: an interrupted write or a damaged stream"))
        .collect();
    missing.extend(read.unreadable.iter().map(|at| format!("roster {at}")));
    missing.extend(read.roster.problems.iter().cloned());
    let mut signed: Vec<(Signed, bool)> = Vec::new();
    for event in &merged.events {
        match Signed::from_event(event) {
            Some(Ok(s)) => {
                let holds = signature_holds(ctx, &read.roster, &s)?;
                signed.push((s, holds));
            }
            Some(Err(why)) => missing.push(format!("action {} does not read: {why}", event.id)),
            None => {}
        }
    }
    let payloads: Vec<&Payload> = signed.iter().map(|(s, _)| &s.payload).collect();
    let targets = infra::Targets::of(ctx.site);
    let legacy = record_lines(ctx.site, targets.filed(), &payloads);
    signed.extend(legacy.into_iter().map(|payload| {
        (
            Signed {
                payload,
                signature: None,
            },
            false,
        )
    }));
    let currents: Vec<Current> = signed
        .iter()
        .map(|(s, _)| targets.current(&s.payload.targets, &s.payload.revision))
        .collect();
    let judge = |i: usize, disputes: &[Dispute]| {
        domain::classify(
            &signed[i].0,
            &Facts {
                roster: &read.roster,
                signature_holds: signed[i].1,
                current: &currents[i],
                disputes,
            },
        )
    };
    let disputes = disputes(&signed, |i| judge(i, &[]).verification);
    let all: Vec<&Payload> = signed.iter().map(|(s, _)| &s.payload).collect();
    let conflicts = domain::conflicts(&all);
    let mut introduced: BTreeMap<String, BTreeMap<String, Introduced>> = BTreeMap::new();
    let mut actions = Vec::new();
    for (i, (s, _)) in signed.iter().enumerate() {
        let id = &s.payload.action_id;
        let mut verdict = judge(i, disputes.get(id).map_or(&[], Vec::as_slice));
        if merged.conflicts.contains(id) {
            verdict.verification = Verification::Invalid;
            verdict.reason = format!(
                "two streams hold different actions under the id {id}; the first read is shown"
            );
            verdict.authority = None;
        }
        if let Current::Missing = currents[i] {
            missing.push(format!(
                "{id}: the record {} names is not in this clone",
                s.payload.targets.join(", ")
            ));
        }
        let from = streams.get(id).and_then(|rel| {
            introduced
                .entry(rel.clone())
                .or_insert_with(|| infra::introduced(ctx.site, rel))
                .get(id)
                .cloned()
        });
        actions.push(Checked {
            payload: s.payload.clone(),
            verdict,
            introduced: from,
            conflicts: conflicts.get(id).cloned().unwrap_or_default(),
            required: rules.require.contains(&s.payload.action),
        });
    }
    Ok(Report {
        actions,
        missing_history: missing,
    })
}

/// Whether a checked action is a claim in `person`'s name that does not verify as theirs.
#[must_use]
pub fn alerts_for(person: &str, c: &Checked) -> bool {
    domain::alerts(person, &c.payload, c.verdict.verification)
}

/// The person's name in this user folder, when they have registered a key.
///
/// # Errors
/// The trust store cannot be read.
pub fn person(ctx: &Context<'_>) -> Done<Option<String>> {
    Ok(trust(ctx)?.person)
}

/// The roster's keys as the person sees them.
///
/// # Errors
/// The roster or the trust store cannot be read.
pub fn keys(ctx: &Context<'_>) -> Done<Value> {
    let store = trust(ctx)?;
    let read = read_roster(ctx, &store)?;
    let me = store.person.clone().unwrap_or_default();
    let held = held(ctx)?;
    let is_here = |k: &Key| held.iter().any(|h| h.key_id == k.key_id);
    let keys: Vec<Value> = read
        .roster
        .keys
        .iter()
        .map(|k| {
            json!({
                "keyId": k.key_id, "person": k.person, "fingerprint": k.fingerprint,
                "kind": k.kind.word(), "addedAt": k.added_at, "revokedAt": k.revoked_at,
                "replacedBy": k.replaced_by,
                "authorizedBy": match &k.authorized_by {
                    Some(Authorization::By(id)) => json!(id),
                    Some(Authorization::Recovery) => json!("recovery"),
                    None => Value::Null,
                },
                "trustedByMe": k.trusted_by_me,
                "trusted": k.trusted_from.is_some(),
                "mine": !me.is_empty() && k.person == me,
                "label": k.label,
                "here": is_here(k),
                "grant": k.grant.as_ref().map(|g| json!({ "actions": g.actions, "until": g.until })),
            })
        })
        .collect();
    Ok(json!({ "person": store.person, "keys": keys }))
}
