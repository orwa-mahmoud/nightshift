//! The person's name and their computer's for the app's settings: the same setting `ns person`
//! reads and changes, with the Git user name used while they set none.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::checkout::git;
use crate::project::paths;
use crate::project::person::{self, Nameless, Setting};
use nightshift_domain::json::optional_text_field;

/// Why the names were not read or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonError {
    /// The request is no change, or a name in it cannot go on a record.
    Invalid(String),
    /// The setting's file cannot be read or written.
    Failed(String),
}

fn folder() -> Result<PathBuf, PersonError> {
    paths::user_folder().ok_or_else(|| {
        PersonError::Failed("no per-user folder for the person's names: set HOME".to_owned())
    })
}

/// The setting as the contract's `PersonSetting`.
fn shown(set: &Setting) -> Value {
    let git_name = paths::home().map_or_default(|home| git::user_name_in(&home));
    json!({ "name": set.name, "computer": set.computer, "gitName": git_name })
}

/// What the person set, and Git's name.
///
/// # Errors
/// The setting cannot be read.
pub fn read() -> Result<Value, PersonError> {
    person::read(&folder()?)
        .map(|set| shown(&set))
        .map_err(PersonError::Failed)
}

/// Change the names the `PersonPatch` in `body` gives, and answer the setting after it.
///
/// # Errors
/// A body that is no such change, a name no record can hold, or a setting that cannot be kept.
pub fn change(body: &Value) -> Result<Value, PersonError> {
    if !body.is_object() {
        return Err(PersonError::Invalid("the change must be an object".into()));
    }
    let field = |key: &str| optional_text_field(body, key).map_err(PersonError::Invalid);
    let (name, computer) = (field("name")?, field("computer")?);
    person::change(&folder()?, name.as_deref(), computer.as_deref())
        .map(|set| shown(&set))
        .map_err(|nameless| match nameless {
            Nameless::Failed(why) => PersonError::Failed(why),
            _ => PersonError::Invalid(nameless.what()),
        })
}
