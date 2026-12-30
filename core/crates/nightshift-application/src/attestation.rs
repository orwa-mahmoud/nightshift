//! Attributed actions and the keys behind them: registering, endorsing, rotating and revoking a
//! person's device keys, granting an agent a scoped key of its own, signing an action, disputing
//! one, and verifying every action a clone holds. A person's key signs only with the person
//! present: their own click in the app or their confirmation in a terminal, never an agent's
//! call. Authority is weighed apart from whether a signature holds, and verification never
//! claims completeness.

mod acting;
mod actions;
mod checking;
mod devices;
mod shown;

use std::collections::BTreeSet;

use crate::project::person;
use crate::project::person::{Nameless, Setting};
use crate::project::site::Site;
use crate::record::attestation::{self as keys, HeldKey, Vault};
use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::person::Actor;
use nightshift_domain::roster::{Entry, KeyKind, Line, Op};

use devices::Read;

pub use acting::{
    after_act, after_verb, app_act, app_env, ask_after, before_act, before_verb,
    confirm_in_terminal, did_in, did_of_call, grant_actions, request, seal, session_here,
    setting_covers, sign_answered, tell, turn_on_key, warning_in, AfterAct, Did, SealError,
    APP_ACT, CONFIRM_WORD, WARNING_MARK,
};
pub use actions::{dispute, grant, record, ActionRequest, GrantRequest, Recorded};
pub use checking::{alerts_for, verify, Checked, Report};
pub use devices::{endorse, ensure_signing_device, keys, register, revoke, rotate, trust_key};
pub use shown::{ask, on_app_message, on_prompt, shown_at, shown_of, Shown};

/// How the person showed they were there: a click on the app's own screen, their typed
/// confirmation in a terminal, a bound yes in a chat, or the setting they turned on, which
/// lets an agent be given a key of its own. Only a transport that saw it constructs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Clicked,
    Confirmed,
    /// A yes in a chat, bound to the act that was shown.
    Said,
    /// The person's own setting, "Sign what I do", which allows a grant and nothing else.
    Setting,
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
    /// The stream this person's actions and roster entries go to on this machine.
    pub writer: String,
    /// Now, as a UTC moment.
    pub clock: &'a dyn Fn() -> String,
}

/// The stream the person's actions go to on this machine.
#[must_use]
pub fn writer() -> String {
    crate::shift::events::writer("attest")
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
    crate::record::ids::uuid().map_err(failed)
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
    keys::append_roster(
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
    keys::held(ctx.vault).map_err(failed)
}
