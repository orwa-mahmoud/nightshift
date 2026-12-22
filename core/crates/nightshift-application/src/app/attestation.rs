//! Attributed actions for the app: what `ns verify` and `ns keys` find in a project, and the
//! disputes and key changes the person makes with their own click. The click is the person's
//! presence: the change is signed here, by the same operation a person's `ns` runs after they
//! confirm in a terminal.

use std::path::Path;

use serde_json::Value;

use super::plugin::NoCopy;
use super::projects::{self, State, Summary};
use super::verbs::{self, VerbError};
use crate::attestation::{self as ops, AttestError, Context, GrantRequest, Presence};
use crate::ports::SshKeygen;
use nightshift_infra::attestation::Vault;
use nightshift_infra::site::Site;

/// `ns verify`'s exit when an action the rules require to verify does not: still a report.
const RULE_UNMET: i32 = 3;

/// Why an attestation request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttestationError {
    /// No such project.
    NotFound,
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// No copy of the plugin can read it.
    NoCopy(NoCopy),
    /// A record, the keychain or a verb failed.
    Failed(String),
}

fn project(id: &str) -> Result<Summary, AttestationError> {
    projects::by_id(id)
        .map_err(AttestationError::Failed)?
        .filter(|p| p.state == State::Ready)
        .ok_or(AttestationError::NotFound)
}

/// What a verb printed as one JSON document.
fn verb_json(
    p: &Summary,
    args: &[&str],
    accept: impl Fn(i32) -> bool,
) -> Result<Value, AttestationError> {
    let mut all: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    all.extend(["--project".to_owned(), p.path.clone()]);
    let out = verbs::run_accepted(Path::new(&p.path), &all, &[], accept).map_err(|e| match e {
        VerbError::NoCopy(why) => AttestationError::NoCopy(why),
        VerbError::Refused { stderr, .. } => AttestationError::Failed(stderr),
    })?;
    let printed = out.lines().find(|l| l.starts_with('{')).unwrap_or_default();
    serde_json::from_str(printed).map_err(|e| {
        AttestationError::Failed(format!("ns {} printed no JSON: {e}: {out}", args[0]))
    })
}

/// Every action in the project, each classified, as `ns verify --json` prints it.
///
/// # Errors
/// No such project, or the verb failed.
pub fn verify(id: &str) -> Result<Value, AttestationError> {
    let p = project(id)?;
    verb_json(&p, &["verify", "--json"], |c| c == 0 || c == RULE_UNMET)
}

/// The claims in the person's name that do not verify as theirs.
///
/// # Errors
/// No such project, or the verb failed.
pub fn alerts(id: &str) -> Result<Value, AttestationError> {
    let p = project(id)?;
    verb_json(&p, &["verify", "--json", "--alerts"], |c| {
        c == 0 || c == RULE_UNMET
    })
}

/// The roster's keys and the person's trust in each.
///
/// # Errors
/// No such project, or the verb failed.
pub fn keys(id: &str) -> Result<Value, AttestationError> {
    let p = project(id)?;
    verb_json(&p, &["keys", "--json"], |c| c == 0)
}

fn changed(e: &AttestError) -> AttestationError {
    match e {
        AttestError::Failed(m) => AttestationError::Failed(m.clone()),
        other => AttestationError::Invalid(other.message().to_owned()),
    }
}

/// Run `change` as the person, in the project's workspace.
fn as_person(
    p: &Summary,
    change: impl FnOnce(&Context<'_>) -> Result<(), AttestError>,
) -> Result<(), AttestationError> {
    let folder = Path::new(&p.path);
    let workspace = nightshift_infra::workspace::workspace_root(folder)
        .unwrap_or_else(|_| folder.to_path_buf());
    let site = Site::open(&workspace, None)
        .map_err(|e| AttestationError::Failed(format!("the layout table cannot be read: {e}")))?;
    let vault = Vault::here().map_err(AttestationError::Failed)?;
    let signatures = SshKeygen(&vault);
    let ctx = Context {
        site: &site,
        vault: &vault,
        signatures: &signatures,
        writer: ops::writer(),
        clock: &nightshift_infra::clock::utc_moment,
    };
    change(&ctx).map_err(|e| changed(&e))
}

fn text<'a>(body: &'a Value, field: &str) -> Result<&'a str, AttestationError> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AttestationError::Invalid(format!("the request needs a text field {field}")))
}

fn optional<'a>(body: &'a Value, field: &str) -> Option<&'a str> {
    body.get(field).and_then(Value::as_str)
}

/// Dispute an action by the person's click, and answer the project's actions after it.
///
/// # Errors
/// No such project, no such action, or the person cannot sign.
pub fn dispute(id: &str, body: &Value) -> Result<Value, AttestationError> {
    let p = project(id)?;
    let (action, reason) = (text(body, "actionId")?, text(body, "reason")?);
    as_person(&p, |ctx| {
        ops::dispute(ctx, Presence::Clicked, action, reason).map(|_| ())
    })?;
    verify(id)
}

/// Make the key change `body` names by the person's click, and answer the keys after it.
///
/// # Errors
/// No such project, a change that does not hold, or the keys cannot be kept.
pub fn change_keys(id: &str, body: &Value) -> Result<Value, AttestationError> {
    let p = project(id)?;
    let op = text(body, "op")?;
    let clicked = Presence::Clicked;
    as_person(&p, |ctx| match op {
        "register" => ops::register(
            ctx,
            clicked,
            optional(body, "person"),
            optional(body, "label").unwrap_or("device"),
            optional(body, "recovery"),
        )
        .map(|_| ()),
        "endorse" => key_id(body).and_then(|k| ops::endorse(ctx, clicked, k).map(|_| ())),
        "rotate" => key_id(body).and_then(|k| ops::rotate(ctx, clicked, k).map(|_| ())),
        "revoke" => key_id(body).and_then(|k| {
            ops::revoke(ctx, clicked, k, optional(body, "uncertainSince"), None).map(|_| ())
        }),
        "trust" => key_id(body).and_then(|k| {
            let fingerprint = optional(body, "fingerprint").unwrap_or_default();
            ops::trust_key(ctx, clicked, k, fingerprint)
        }),
        "grant" => {
            let actions: Vec<String> = body["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str().map(str::to_owned))
                .collect();
            ops::grant(
                ctx,
                clicked,
                &GrantRequest {
                    session: optional(body, "agentSession").unwrap_or_default(),
                    actions: &actions,
                    until: optional(body, "until"),
                    delegation: optional(body, "delegation"),
                },
            )
            .map(|_| ())
        }
        other => Err(AttestError::Invalid(format!("no key change {other}"))),
    })?;
    keys(id)
}

fn key_id(body: &Value) -> Result<&str, AttestError> {
    optional(body, "keyId")
        .filter(|k| !k.is_empty())
        .ok_or_else(|| AttestError::Invalid("the change names no keyId".into()))
}

#[cfg(test)]
mod tests {
    use nightshift_domain::attestation::{Role, Verification};

    use crate::app::contract::list;

    #[test]
    fn the_core_names_every_verification_and_role_the_screens_show() {
        let words = |all: Vec<&str>| all.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            list("VERIFICATIONS"),
            words(Verification::ALL.map(Verification::word).to_vec())
        );
        assert_eq!(list("ROLES"), words(Role::ALL.map(Role::word).to_vec()));
    }
}
