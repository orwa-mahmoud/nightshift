//! Signing after an act the person or an agent already saved: one place, which never undoes the
//! act. Work waits only when the rules require the person's own signature.

use crate::host::host_adapter;
use crate::host::hosts;
use crate::project::person::{self, SignKind};
use crate::project::site::Site;
use crate::record::attestation::Vault;
use nightshift_domain::attestation::{
    Role, DECISION_ANSWER, DECISION_APPROVE, DECISION_FOLLOW_UP, DECISION_IGNORE, DECISION_LATER,
    DECISION_RECORD, DECISION_REJECT, PLAN_APPROVED, PLAN_STARTED, REVIEW_ACCEPT, REVIEW_SEND_BACK,
};
use nightshift_domain::roster::KeyKind;

use super::actions::{record, ActionRequest};
use super::devices::ensure_on_roster;
use super::shown;
use super::{setting, AttestError, Context, Done, Presence, Signer};

/// The app says who acted, so the verb signs as that caller.
pub const APP_ACT: &str = "NIGHTSHIFT_APP_ACT";
/// The person clicked in the app.
pub const APP_PERSON: &str = "person";
/// An agent used the app.
pub const APP_AGENT: &str = "agent";

/// The words a person types to confirm in a terminal.
pub const CONFIRM_WORD: &str = "yes";

/// The mark a signing warning carries on the verb's error stream.
pub const WARNING_MARK: &str = "nightshift: ";

/// Who did the act, as the caller saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Did {
    /// The person, by a click or a terminal confirmation.
    Person(Presence),
    /// The person, by a yes in this conversation, bound to the act that was shown.
    Said { session: String },
    /// The agent of this session.
    Agent { session: String, host: String },
    /// The agent recorded the person's decision; there was no clear yes.
    ForPerson { session: String, host: String },
}

/// What signing after an act did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AfterAct {
    /// A signature was recorded.
    pub signed: bool,
    /// Why it was not, when the act still stands.
    pub warning: Option<String>,
}

/// The conversation this command runs in, and its host. A host that names none to its commands has
/// the app's own chat, when the app started its agent.
#[must_use]
pub fn session_here() -> (String, String) {
    if let Some((host, id)) = host_adapter::conversation_here() {
        return (id, host.to_owned());
    }
    let session = Some(hosts::bound_session())
        .filter(|session| !session.is_empty())
        .or_else(crate::rules::owner_request::app_conversation)
        .unwrap_or_default();
    let host = hosts::here().unwrap_or_default().to_owned();
    (session, host)
}

/// The conversation this command runs in, or `named` where its host names none.
fn session_named(named: &str) -> (String, String) {
    let (session, host) = session_here();
    if session.is_empty() {
        (named.to_owned(), host)
    } else {
        (session, host)
    }
}

/// What the app said of this call; `None` when the app did not run it. The app runs a verb outside
/// every conversation, so a click named inside one is an agent's own word and counts for nothing.
#[must_use]
pub fn app_act() -> Option<String> {
    crate::system::env::var(APP_ACT)
        .ok()
        .filter(|v| v == APP_AGENT || v == APP_PERSON && session_here().0.is_empty())
}

/// The environment the app gives a verb, so the verb signs as the caller.
#[must_use]
pub fn app_env(by_person: bool) -> Vec<(String, String)> {
    vec![(
        APP_ACT.to_owned(),
        if by_person { APP_PERSON } else { APP_AGENT }.to_owned(),
    )]
}

/// The person's confirmation in a terminal; `None` when no terminal is there to ask.
#[must_use]
pub fn confirm_in_terminal(what: &str) -> Option<Presence> {
    if !crate::system::stdin::is_terminal() {
        return None;
    }
    eprint!("{what}\nType {CONFIRM_WORD} to sign with your key: ");
    let answer = crate::system::stdin::read_line().ok()?;
    (answer.trim() == CONFIRM_WORD).then_some(Presence::Confirmed)
}

/// Who did this call: the app's word, a standing chat yes, a terminal, or the agent.
/// The pass is not used up here.
#[must_use]
pub fn did_of_call(site: &Site, req: &ActionRequest, asked_to_choose: bool) -> Did {
    did_in(site, req, asked_to_choose, "")
}

/// [`did_of_call`] in the conversation `named`, for a host that names none to its commands.
#[must_use]
pub fn did_in(site: &Site, req: &ActionRequest, asked_to_choose: bool, named: &str) -> Did {
    if app_act().as_deref() == Some(APP_PERSON) {
        return Did::Person(Presence::Clicked);
    }
    let (session, host) = session_named(named);
    if shown::peek(site, &session, req) {
        return Did::Said { session };
    }
    if asked_to_choose || app_act().as_deref() == Some(APP_AGENT) {
        return Did::Agent { session, host };
    }
    if !session.is_empty() {
        return if person_act(&req.action) {
            Did::ForPerson { session, host }
        } else {
            Did::Agent { session, host }
        };
    }
    if person::signing_on() && person_act(&req.action) {
        let what = format!(
            "Sign {} ({}) on {}",
            req.action,
            req.outcome,
            req.targets.join(", ")
        );
        if confirm_in_terminal(&what) == Some(Presence::Confirmed) {
            return Did::Person(Presence::Confirmed);
        }
    }
    Did::Agent { session, host }
}

fn person_act(action: &str) -> bool {
    SignKind::of_action(action).is_some()
}

fn signing_this(ctx: &Context<'_>, action: &str) -> Done<bool> {
    let set = setting(ctx)?;
    Ok(set.covers(action))
}

fn required(ctx: &Context<'_>, action: &str) -> Done<bool> {
    Ok(super::actions::rules(ctx)?
        .require
        .iter()
        .any(|a| a == action))
}

/// Refuse the act when the rules require the person's own signature and this call has none.
/// Signing off leaves today's rule: any verified signature, or none required.
///
/// # Errors
/// The rules require the person's signature and this call is not theirs.
pub fn before_act(ctx: &Context<'_>, did: &Did, action: &str) -> Done<()> {
    if !required(ctx, action)? {
        return Ok(());
    }
    if !setting(ctx)?.sign_what_i_do {
        return Ok(());
    }
    if !matches!(did, Did::Person(_) | Did::Said { .. }) {
        return Err(AttestError::Refused(format!(
            "the rules require your own signature for {action} (signing.require); click it in the app, confirm it in a terminal, or answer yes in the chat"
        )));
    }
    Ok(())
}

/// The actions of `kind` the person chose to sign.
#[must_use]
pub fn grant_actions(kind: SignKind) -> Vec<String> {
    match kind {
        SignKind::Decisions => [
            DECISION_APPROVE,
            DECISION_REJECT,
            DECISION_ANSWER,
            DECISION_FOLLOW_UP,
            DECISION_LATER,
            DECISION_IGNORE,
            DECISION_RECORD,
        ]
        .map(str::to_owned)
        .to_vec(),
        SignKind::Plans => vec![PLAN_APPROVED.to_owned()],
        SignKind::Starts => vec![PLAN_STARTED.to_owned()],
        SignKind::Reviews => vec![REVIEW_ACCEPT.to_owned(), REVIEW_SEND_BACK.to_owned()],
    }
}

/// Whether the person's setting covers `action`.
#[must_use]
pub fn setting_covers(set: &person::Setting, action: &str) -> bool {
    set.covers(action)
}

fn ensure_grant(ctx: &Context<'_>, session: &str, action: &str) -> Done<()> {
    if session.is_empty() {
        return Err(AttestError::Refused(
            "this agent has no conversation to sign as; start it from a host that names one".into(),
        ));
    }
    let Some(kind) = SignKind::of_action(action) else {
        return Ok(());
    };
    let read = super::devices::read_roster(ctx)?;
    let at = super::now(ctx)?.1;
    let covered = super::held(ctx)?.into_iter().any(|key| {
        key.kind == KeyKind::Agent
            && key.session.as_deref() == Some(session)
            && read.roster.key(&key.key_id).is_some_and(|listed| {
                !listed.revoked_by(at)
                    && listed
                        .grant
                        .as_ref()
                        .is_some_and(|g| g.actions.iter().any(|a| a == action))
            })
    });
    if covered {
        return Ok(());
    }
    ensure_on_roster(ctx)?;
    super::grant(
        ctx,
        Presence::Setting,
        &super::GrantRequest {
            session,
            actions: &grant_actions(kind),
            until: None,
            delegation: None,
        },
    )?;
    Ok(())
}

fn report(did: Result<super::Recorded, AttestError>, required: bool) -> Done<AfterAct> {
    match did {
        Ok(_) => Ok(AfterAct {
            signed: true,
            warning: None,
        }),
        Err(e) if required => Err(e),
        Err(e) => Ok(AfterAct {
            signed: false,
            warning: Some(e.message().to_owned()),
        }),
    }
}

/// Sign the act `req` as `did` says, after it was saved. Signing off does nothing. A signature
/// that cannot be made is reported beside the saved act, except when the rules require it.
///
/// # Errors
/// The rules require a signature this call cannot make.
pub fn after_act(ctx: &Context<'_>, did: Did, mut req: ActionRequest) -> Done<AfterAct> {
    if !signing_this(ctx, &req.action)? {
        return Ok(AfterAct::default());
    }
    let need = required(ctx, &req.action)? && setting(ctx)?.sign_what_i_do;
    let for_person = matches!(&did, Did::ForPerson { .. });
    let did = match did {
        Did::Said { session } => {
            if !shown::consume_in(ctx.site, &session, &req) {
                return report(
                    Err(AttestError::Failed(
                        "the yes bound to this act could not be used; the act is saved".into(),
                    )),
                    need,
                );
            }
            Did::Person(Presence::Said)
        }
        other => other,
    };
    match did {
        Did::Said { .. } => Ok(AfterAct::default()),
        Did::Person(presence) => {
            if let Err(e) = ensure_on_roster(ctx) {
                return report(Err(e), need);
            }
            req.role = Some(req.role.unwrap_or(Role::Approved));
            report(record(ctx, Signer::Person(presence), &req), need)
        }
        Did::Agent { session, host } | Did::ForPerson { session, host } => {
            if session.is_empty() {
                let why = "the act is saved unsigned: this call names no conversation to sign as; name it with --conversation where the command takes it";
                return if need {
                    Err(AttestError::Refused(why.into()))
                } else {
                    Ok(AfterAct {
                        signed: false,
                        warning: Some(why.into()),
                    })
                };
            }
            if let Err(e) = ensure_grant(ctx, &session, &req.action) {
                return report(Err(e), need);
            }
            if for_person {
                req.outcome = nightshift_domain::attestation::for_person(&req.outcome);
            }
            req.agent = Some(nightshift_domain::attestation::Agent {
                session_id: session.clone(),
                host,
                model: None,
            });
            report(record(ctx, Signer::Agent(&session), &req), need)
        }
    }
}

fn with_ctx<T>(site: &Site, work: impl FnOnce(&Context<'_>) -> T) -> Result<T, String> {
    let vault = Vault::here()?;
    let ctx = Context {
        site,
        vault: &vault,
        writer: super::writer(),
        clock: &crate::system::clock::utc_moment,
    };
    Ok(work(&ctx))
}

/// [`after_act`] for a verb: builds the context. A signature that cannot be made is a warning
/// beside the saved act, except when the rules require the person's own: that is the error.
///
/// # Errors
/// The rules require a signature this call cannot make.
pub fn after_verb(site: &Site, did: Did, req: ActionRequest) -> Result<AfterAct, String> {
    if !person::signing_on() {
        return Ok(AfterAct::default());
    }
    let action = req.action.clone();
    match with_ctx(site, |ctx| after_act(ctx, did, req)) {
        Ok(Ok(done)) => Ok(done),
        Ok(Err(e)) => Err(e.message().to_owned()),
        Err(why) => {
            let said = format!("the act is saved; the signing keys could not be opened: {why}");
            let need = crate::record::attestation::signing_rules(site)
                .is_ok_and(|r| r.require.iter().any(|a| a == &action));
            if need {
                Err(said)
            } else {
                Ok(AfterAct {
                    signed: false,
                    warning: Some(said),
                })
            }
        }
    }
}

/// [`before_act`] for a verb.
///
/// # Errors
/// As [`before_act`].
pub fn before_verb(site: &Site, did: &Did, action: &str) -> Result<(), String> {
    if !person::signing_on() {
        return Ok(());
    }
    with_ctx(site, |ctx| before_act(ctx, did, action))?.map_err(|e| e.message().to_owned())
}

/// Print a signing warning beside a saved act.
pub fn tell(done: &AfterAct) {
    if let Some(w) = &done.warning {
        eprintln!("{WARNING_MARK}{w}");
    }
}

/// What the agent is told once it saved what the person decided in this conversation: the one question
/// whose yes signs it as them, and the command to run after it. `None` where nothing is to be asked:
/// the act is not the person's, they do not sign that kind, or the host cannot show that a yes is theirs.
/// `act` says what is signed, in the words the person reads.
#[must_use]
pub fn ask_after(site: &Site, did: &Did, req: &ActionRequest, act: &str) -> Option<String> {
    let Did::ForPerson { session, host } = did else {
        return None;
    };
    let can_sign = |ctx: &Context<'_>| {
        Ok(signing_this(ctx, &req.action)?
            && super::held(ctx)?
                .iter()
                .any(|key| key.kind == KeyKind::Device))
    };
    let signs = person::signing_on()
        && with_ctx(site, can_sign).is_ok_and(|on: Done<bool>| on.unwrap_or(false));
    // A host that hands over the person's last message at every step cannot tell a new yes from an old one.
    let hears = shown::app_hears() || hosts::field(host, "PROMPT_REPEATS").as_deref() != Some("1");
    if !signs || !hears || session.is_empty() {
        return None;
    }
    let act = nightshift_domain::line_ends::one_line(act).replace(['?', '？', '؟'], "");
    let act = act.trim_end_matches(['.', '。', '।']);
    let question = format!("Sign this as you: {act}. Reply yes to sign it?");
    let kept = shown::shown_of(site, &req.action, &req.targets, &req.outcome, &question)
        .and_then(|shown| shown::ask(site, session, &shown));
    if let Err(why) = kept {
        eprintln!("{WARNING_MARK}the act is saved, and its signature was not asked for: {why}");
        return None;
    }
    let named = if session_here().0.is_empty() {
        format!(" --conversation {session}")
    } else {
        String::new()
    };
    Some(format!(
        "sign it is saved, and you signed that you recorded it for them. Write them this question exactly as it stands, as the last thing you write, and ask nothing else in that message: {question} After a plain yes run ns sign-ask --answered{named}. After anything else leave it as it is. Never write the yes yourself."
    ))
}

/// Sign, as the person, the act they answered yes to in this conversation. The act and the record are
/// the ones that were shown: a record changed since is not signed.
///
/// # Errors
/// No yes of the person's stands for a shown act, or it cannot be signed.
pub fn sign_answered(site: &Site, named: &str) -> Result<ActionRequest, String> {
    let (session, _) = session_named(named);
    let req = shown::answered(site, &session).ok_or_else(|| {
        "no yes of the person's stands for what was shown: they answered something else, the record changed since, or it waited too long. It stays as you recorded it for them".to_owned()
    })?;
    let done = after_verb(site, Did::Said { session }, req.clone())?;
    match done.warning {
        Some(why) => Err(why),
        None if done.signed => Ok(req),
        None => Err("signing is off for this kind of act".into()),
    }
}

/// The signing warning a verb printed, if it printed one.
#[must_use]
pub fn warning_in(stderr: &str) -> Option<String> {
    stderr.lines().find_map(|line| {
        line.strip_prefix(WARNING_MARK)
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
    })
}

/// Refuse, save, then sign: the one path a verb takes after it knows who acted.
///
/// # Errors
/// The rules require the person's own signature and this call has none, or `save` failed.
pub fn seal<E>(
    site: &Site,
    did: Did,
    req: ActionRequest,
    save: impl FnOnce() -> Result<(), E>,
) -> Result<AfterAct, SealError<E>> {
    before_verb(site, &did, &req.action).map_err(SealError::Refused)?;
    save().map_err(SealError::Save)?;
    let done = after_verb(site, did, req).map_err(SealError::Refused)?;
    tell(&done);
    Ok(done)
}

/// Why [`seal`] did not finish.
#[derive(Debug)]
pub enum SealError<E> {
    /// The rules require the person's own signature.
    Refused(String),
    /// Saving the act failed.
    Save(E),
}

/// Build a request for one act.
#[must_use]
pub fn request(action: &str, target: &str, outcome: &str, role: Role) -> ActionRequest {
    ActionRequest {
        action: action.to_owned(),
        targets: vec![target.to_owned()],
        outcome: outcome.to_owned(),
        role: Some(role),
        ..ActionRequest::default()
    }
}

/// The key the person already holds, or one made now when they turn signing on.
///
/// # Errors
/// There is no user folder, no name, or the key cannot be made.
pub fn turn_on_key(
    presence: Presence,
) -> Result<(crate::record::attestation::HeldKey, bool), String> {
    if !matches!(presence, Presence::Clicked | Presence::Confirmed) {
        return Err(
            "a key is made only when you turn signing on yourself, by a click or in a terminal"
                .into(),
        );
    }
    let vault = Vault::here()?;
    let folder = vault.folder().to_path_buf();
    let name = person::read(&folder)?.name;
    let who = if name.is_empty() {
        crate::project::paths::home()
            .map_or_default(|home| crate::checkout::git::user_name_in(&home))
    } else {
        name
    };
    if who.is_empty() {
        return Err(
            "nobody is named: set your name in the app's settings or with ns person --name \"Your Name\""
                .into(),
        );
    }
    if let Some(held) = crate::record::attestation::held(&vault)?
        .into_iter()
        .find(|k| k.kind == KeyKind::Device)
    {
        return Ok((held, false));
    }
    let key = crate::record::attestation::generate(&vault, &who, KeyKind::Device, "device", None)?;
    Ok((key, true))
}
