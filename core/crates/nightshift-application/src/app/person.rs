//! The person's name, their computer's, and whether what they do is signed: the same setting
//! `ns person` reads and changes, with the Git user name used while they set none.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::attestation::{turn_on_key, Presence};
use crate::checkout::git;
use crate::project::paths;
use crate::project::person::{self, Nameless, Setting, SignKind, SignPatch};
use crate::record::attestation::{self as keys, Vault};
use nightshift_domain::json::optional_text_field;
use nightshift_domain::roster::{self, KeyKind};

/// Why the setting was not read or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonError {
    /// The request is no change, a name in it cannot go on a record, or signing cannot be turned on.
    Invalid(String),
    /// A change to signing did not come from the person's own click.
    NotByPerson,
    /// The setting's file cannot be read or written.
    Failed(String),
}

fn folder() -> Result<PathBuf, PersonError> {
    paths::user_folder().ok_or_else(|| {
        PersonError::Failed("no per-user folder for the person's names: set HOME".to_owned())
    })
}

/// The public short code of the device key the person holds, or `None` while they hold none.
///
/// # Errors
/// The vault or the keys cannot be read.
pub fn fingerprint() -> Result<Option<String>, PersonError> {
    let vault = Vault::here().map_err(PersonError::Failed)?;
    let held = keys::held(&vault).map_err(PersonError::Failed)?;
    Ok(held
        .into_iter()
        .find(|k| k.kind == KeyKind::Device)
        .and_then(|k| roster::fingerprint(&k.public_key)))
}

/// The setting as the contract's `PersonSetting`. `key_made` is set only in the answer to the
/// change that turned signing on.
fn shown(set: &Setting, key_made: Option<bool>) -> Result<Value, PersonError> {
    let git_name = paths::home().map_or_default(|home| git::user_name_in(&home));
    let mut signing = json!({
        "on": set.sign_what_i_do,
        "fingerprint": fingerprint()?,
    });
    for kind in SignKind::ALL {
        signing[kind.word()] = json!(set.sign_kinds.contains(&kind));
    }
    if let Some(made) = key_made {
        signing["keyMade"] = json!(made);
    }
    Ok(json!({
        "name": set.name,
        "computer": set.computer,
        "gitName": git_name,
        "signing": signing,
    }))
}

/// What the person set, Git's name, and whether what they do is signed.
///
/// # Errors
/// The setting or the keys cannot be read.
pub fn read() -> Result<Value, PersonError> {
    let set = person::read(&folder()?).map_err(PersonError::Failed)?;
    shown(&set, None)
}

fn optional_flag(body: &Value, field: &str) -> Result<Option<bool>, String> {
    match body.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(v)) => Ok(Some(*v)),
        Some(_) => Err(format!("{field} must be true or false")),
    }
}

/// The signing change in `body`, when it names one.
fn signing_patch(body: &Value) -> Result<Option<SignPatch>, PersonError> {
    let Some(signing) = body.get("signing") else {
        return Ok(None);
    };
    if !signing.is_object() {
        return Err(PersonError::Invalid("signing must be an object".into()));
    }
    let flag = |key: &str| optional_flag(signing, key).map_err(PersonError::Invalid);
    let mut sign_kinds = BTreeMap::new();
    for kind in SignKind::ALL {
        if let Some(on) = flag(kind.word())? {
            sign_kinds.insert(kind, on);
        }
    }
    Ok(Some(SignPatch {
        sign_what_i_do: flag("on")?,
        sign_kinds,
        share_offer: None,
    }))
}

/// Change what the person signs. Turning it on makes their key when they hold none, for the name
/// they go by. The setting stays off when the key cannot be made.
///
/// # Errors
/// No name, the key cannot be made, or the setting cannot be kept.
pub fn apply_signing(
    patch: &SignPatch,
    presence: Presence,
) -> Result<(Setting, Option<bool>), PersonError> {
    let folder = folder()?;
    let before = person::read(&folder).map_err(PersonError::Failed)?;
    let turning_on = patch.sign_what_i_do == Some(true) && !before.sign_what_i_do;
    let mut key_made = None;
    if patch.sign_what_i_do == Some(true) {
        let (_, made) = turn_on_key(presence).map_err(PersonError::Invalid)?;
        if turning_on {
            key_made = Some(made);
        }
    }
    let set = person::change_signing(&folder, patch).map_err(PersonError::Failed)?;
    Ok((set, key_made))
}

/// Change the names and the signing the `PersonPatch` in `body` gives, and answer the setting
/// after it. A change to signing is kept only when `by_person`.
///
/// # Errors
/// A body that is no such change, a name no record can hold, signing without the person's click,
/// no name or key when turning signing on, or a setting that cannot be kept.
pub fn change(body: &Value, by_person: bool) -> Result<Value, PersonError> {
    if !body.is_object() {
        return Err(PersonError::Invalid("the change must be an object".into()));
    }
    let field = |key: &str| optional_text_field(body, key).map_err(PersonError::Invalid);
    let (name, computer) = (field("name")?, field("computer")?);
    let signing = signing_patch(body)?;
    if signing.is_some() && !by_person {
        return Err(PersonError::NotByPerson);
    }
    let folder = folder()?;
    if name.is_some() || computer.is_some() || signing.is_none() {
        person::change(&folder, name.as_deref(), computer.as_deref()).map_err(|nameless| {
            match nameless {
                Nameless::Failed(why) => PersonError::Failed(why),
                _ => PersonError::Invalid(nameless.what()),
            }
        })?;
    }
    let (set, key_made) = if let Some(patch) = signing {
        apply_signing(&patch, Presence::Clicked)?
    } else {
        (person::read(&folder).map_err(PersonError::Failed)?, None)
    };
    shown(&set, key_made)
}
