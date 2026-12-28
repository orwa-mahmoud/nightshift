//! The name a person's records carry, and the name they give the computer: one file in their own
//! Nightshift folder, for every project on that computer and never in one. Who acts is read
//! through it by everything that writes a record.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::Path;

use nightshift_domain::json::{optional_text_field, pretty};
use nightshift_domain::person::{self, Actor, COMPUTER};
use serde_json::{json, Value};

use crate::project::site::Site;

const FILE: &str = "person.json";
const NAME: &str = "name";

/// What the person set; each is empty until they set it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    pub computer: String,
}

/// Why a name can neither go on a record nor be set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nameless {
    /// Nobody is named: not on the command, not in the setting and not in Git.
    Nobody,
    /// The name holds what separates the parts of a record's line.
    Splits(String),
    /// The setting's file cannot be read or written, with its path and the reason.
    Failed(String),
}

impl Nameless {
    /// What is wrong, as a refusal says it.
    #[must_use]
    pub fn what(&self) -> String {
        match self {
            Self::Nobody => "name no --by, no name set and no Git user name".to_owned(),
            Self::Splits(name) => format!("name {name} holds the record's separator"),
            Self::Failed(why) => format!("name {why}"),
        }
    }

    /// What to do about it.
    #[must_use]
    pub fn repair(&self) -> &'static str {
        match self {
            Self::Nobody => "set your name with ns person --name \"Your Name\", or pass --by",
            Self::Splits(_) => "pass a name without ' · '",
            Self::Failed(_) => "check that file, or move it aside and set your name again",
        }
    }
}

/// What the person set in the user folder `folder`. A name kept with their signing keys, where a
/// version without this file put it, counts until the setting is first changed.
///
/// # Errors
/// A file is there and cannot be read, with its path.
pub fn read(folder: &Path) -> Result<Setting, String> {
    let file = folder.join(FILE);
    let Some(kept) = object(&file)? else {
        return Ok(Setting {
            name: crate::record::attestation::earlier_name(folder)?,
            computer: String::new(),
        });
    };
    let field = |key: &str| {
        optional_text_field(&kept, key)
            .map(Option::unwrap_or_default)
            .map_err(|e| format!("{} cannot be read: {e}", file.display()))
    };
    Ok(Setting {
        name: field(NAME)?,
        computer: field(COMPUTER)?,
    })
}

/// The JSON the person's own file `file` holds; `None` when there is no such file.
///
/// # Errors
/// It cannot be read, or is not JSON.
pub(crate) fn object(file: &Path) -> Result<Option<Value>, String> {
    let text = match fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{} is not JSON: {e}", file.display()))
}

/// Keep `setting` in the user folder `folder`.
///
/// # Errors
/// It cannot be written, with its path.
fn save(folder: &Path, setting: &Setting) -> Result<(), String> {
    let file = folder.join(FILE);
    let kept = pretty(&json!({ NAME: setting.name, COMPUTER: setting.computer }));
    fs::create_dir_all(folder)
        .and_then(|()| crate::system::write::replace_private(&file, &format!("{kept}\n")))
        .map_err(|e| format!("{} cannot be written: {e}", file.display()))
}

/// Move a name kept with the signing keys into the setting's own file, before what kept it is
/// written without it.
///
/// # Errors
/// A file cannot be read or written, with its path.
pub(crate) fn settle(folder: &Path) -> Result<(), String> {
    if folder.join(FILE).holds_file() {
        return Ok(());
    }
    let setting = read(folder)?;
    if setting.name.is_empty() {
        return Ok(());
    }
    save(folder, &setting)
}

/// Set the name, the computer's name or both in the user folder `folder`; an empty one takes it
/// off, and one left out stays.
///
/// # Errors
/// A name no record can hold, or a file that cannot be read or written.
pub fn change(
    folder: &Path,
    name: Option<&str>,
    computer: Option<&str>,
) -> Result<Setting, Nameless> {
    let mut setting = read(folder).map_err(Nameless::Failed)?;
    for (field, value) in [(&mut setting.name, name), (&mut setting.computer, computer)] {
        if let Some(value) = value {
            *field = person::name(value).map_err(Nameless::Splits)?;
        }
    }
    save(folder, &setting).map_err(Nameless::Failed)?;
    Ok(setting)
}

/// Who acts in the project of `site`: `by` when a command names somebody, else the name set in the
/// user folder `folder`, else Git's. The computer is the person's own, so it goes with nobody
/// else's name.
///
/// # Errors
/// There is no name, or none a record can hold.
pub fn acting_as(folder: Option<&Path>, site: &Site, by: &str) -> Result<Actor, Nameless> {
    let setting = folder
        .map_or_else(|| Ok(Setting::default()), read)
        .map_err(Nameless::Failed)?;
    let named = |text: &str| person::name(text).map_err(Nameless::Splits);
    let own = named(&setting.name).and_then(|name| {
        if name.is_empty() {
            named(&crate::checkout::git::user_name(site))
        } else {
            Ok(name)
        }
    });
    let who = if by.is_empty() {
        own.clone()?
    } else {
        named(by)?
    };
    if who.is_empty() {
        return Err(Nameless::Nobody);
    }
    let computer = if own.as_ref() == Ok(&who) {
        named(&setting.computer)?
    } else {
        String::new()
    };
    Ok(Actor::new(who, computer))
}

/// Who acts in the project of `site`, by the setting of the person whose user folder it is: `by`
/// when a command names somebody, else them.
///
/// # Errors
/// There is no name, or none a record can hold.
pub fn acting(site: &Site, by: &str) -> Result<Actor, Nameless> {
    acting_as(crate::project::paths::user_folder().as_deref(), site, by)
}
