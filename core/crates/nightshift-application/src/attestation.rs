//! Attributed actions and the keys behind them: registering, endorsing, rotating and revoking a
//! person's device keys, granting an agent a scoped key of its own, signing an action, disputing
//! one, and verifying every action a clone holds. A person's key signs only with the person
//! present: their own click in the app or their confirmation in a terminal, never an agent's
//! call. Authority is weighed apart from whether a signature holds, and verification never
//! claims completeness.

mod actions;
mod checking;
mod devices;

use std::collections::BTreeSet;

use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::person::Actor;
use nightshift_domain::roster::{Entry, KeyKind, Line, Op};
use nightshift_infra::attestation::{self as infra, HeldKey, Vault};
use nightshift_infra::person;
use nightshift_infra::person::{Nameless, Setting};
use nightshift_infra::site::Site;

use crate::ports::Signatures;
use devices::Read;

pub use actions::{dispute, grant, record, ActionRequest, GrantRequest, Recorded};
pub use checking::{alerts_for, verify, Checked, Report};
pub use devices::{endorse, keys, register, revoke, rotate, trust_key};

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

fn unnamed(n: Nameless) -> AttestError {
    match n {
        Nameless::Nobody => AttestError::Refused(
            "nobody is named: set your name in the app's settings or with ns person --name \"Your Name\""
                .into(),
        ),
        Nameless::Splits(_) => AttestError::Invalid(format!("{}; {}", n.what(), n.repair())),
        Nameless::Failed(why) => failed(why),
    }
}

fn setting(ctx: &Context<'_>) -> Done<Setting> {
    person::read(ctx.vault.folder()).map_err(failed)
}

/// Who acts through the context's user folder: `by` when it names somebody, else the person.
fn acting(ctx: &Context<'_>, by: &str) -> Done<Actor> {
    person::acting_as(Some(ctx.vault.folder()), ctx.site, by).map_err(unnamed)
}

/// The name the person's records carry now; `None` when they have none.
fn own_name(ctx: &Context<'_>) -> Done<Option<String>> {
    match acting(ctx, "") {
        Ok(who) => Ok(Some(who.person)),
        Err(e @ AttestError::Failed(_)) => Err(e),
        Err(_) => Ok(None),
    }
}

/// Every name that is the person's in this user folder: the one they set, and each one a device
/// key held here was registered under, which stays theirs after they change it.
///
/// # Errors
/// The setting or the index of held keys cannot be read.
pub fn own_names(ctx: &Context<'_>) -> Done<BTreeSet<String>> {
    let set = Some(setting(ctx)?.name).filter(|name| !name.is_empty());
    Ok(held(ctx)?
        .into_iter()
        .filter(|k| k.kind == KeyKind::Device)
        .map(|k| k.person)
        .chain(set)
        .collect())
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
