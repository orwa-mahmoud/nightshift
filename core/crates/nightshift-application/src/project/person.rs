//! The name a person's records carry, the name they give the computer, and whether what they do
//! is signed: one file in their own Nightshift folder, for every project on that computer and
//! never in one. Who acts is read through it by everything that writes a record.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use nightshift_domain::json::{optional_text_field, pretty};
use nightshift_domain::person::{self, Actor, COMPUTER};
use serde_json::{json, Value};

use crate::project::site::Site;

const FILE: &str = "person.json";
const NAME: &str = "name";
/// Whether what the person does is signed.
pub const SIGN_WHAT_I_DO: &str = "signWhatIDo";
/// Whether signing was offered after Share through Git.
pub const SHARE_OFFER: &str = "shareOffer";
/// The offer has not been made.
pub const OFFER_UNSET: &str = "unset";
/// The person said no to the offer.
pub const OFFER_DECLINED: &str = "declined";
/// The person turned signing on from the offer.
pub const OFFER_ACCEPTED: &str = "accepted";
/// Signing was offered once after Share through Git, and not answered yet.
pub const OFFER_OFFERED: &str = "offered";

/// What the person set; each is empty or off until they set it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    pub computer: String,
    /// Sign what the person does, with the key they hold.
    pub sign_what_i_do: bool,
    /// The kinds of act that are signed while signing is on.
    pub sign_kinds: BTreeSet<SignKind>,
    /// `unset`, `offered`, `declined` or `accepted`.
    pub share_offer: String,
}

impl Setting {
    /// Whether this act of the person's is one they chose to sign.
    #[must_use]
    pub fn signs(&self, kind: SignKind) -> bool {
        self.sign_what_i_do && self.sign_kinds.contains(&kind)
    }

    /// Whether the person chose to sign the action `action`.
    #[must_use]
    pub fn covers(&self, action: &str) -> bool {
        SignKind::of_action(action).is_some_and(|kind| self.signs(kind))
    }
}

/// Which of the person's acts a signature covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SignKind {
    /// Answers to decisions.
    Decisions,
    /// Approvals of plans.
    Plans,
    /// Starts of a shift.
    Starts,
    /// Reviews of receipts.
    Reviews,
}

impl SignKind {
    /// Every kind, in the order a person reads them.
    pub const ALL: [Self; 4] = [Self::Decisions, Self::Plans, Self::Starts, Self::Reviews];

    /// Its name in the app's answers and after `--sign-` on the command line.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Decisions => "decisions",
            Self::Plans => "plans",
            Self::Starts => "starts",
            Self::Reviews => "reviews",
        }
    }

    /// Its field in the person's own file.
    fn field(self) -> &'static str {
        match self {
            Self::Decisions => "signDecisions",
            Self::Plans => "signPlans",
            Self::Starts => "signStarts",
            Self::Reviews => "signReviews",
        }
    }

    /// The kind `action` belongs to, when it is one the person can choose to sign.
    #[must_use]
    pub fn of_action(action: &str) -> Option<Self> {
        use nightshift_domain::attestation::{PLAN_APPROVED, PLAN_STARTED};
        if action.starts_with("decision.") {
            Some(Self::Decisions)
        } else if action == PLAN_APPROVED {
            Some(Self::Plans)
        } else if action == PLAN_STARTED {
            Some(Self::Starts)
        } else if action.starts_with("review.") {
            Some(Self::Reviews)
        } else {
            None
        }
    }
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

fn flag(kept: &Value, key: &str, fallback: bool) -> bool {
    kept.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn offer_of(kept: &Value) -> String {
    match kept.get(SHARE_OFFER).and_then(Value::as_str) {
        Some(OFFER_DECLINED) => OFFER_DECLINED.to_owned(),
        Some(OFFER_ACCEPTED) => OFFER_ACCEPTED.to_owned(),
        Some(OFFER_OFFERED) => OFFER_OFFERED.to_owned(),
        _ => OFFER_UNSET.to_owned(),
    }
}

/// What the person set in the user folder `folder`. A name kept with their signing keys, where a
/// version without this file put it, counts until the setting is first changed. A file without
/// the signing fields reads as signing off.
///
/// # Errors
/// A file is there and cannot be read, with its path.
pub fn read(folder: &Path) -> Result<Setting, String> {
    let file = folder.join(FILE);
    let Some(kept) = object(&file)? else {
        return Ok(Setting {
            name: crate::record::attestation::earlier_name(folder)?,
            computer: String::new(),
            share_offer: OFFER_UNSET.to_owned(),
            ..Setting::default()
        });
    };
    let field = |key: &str| {
        optional_text_field(&kept, key)
            .map(Option::unwrap_or_default)
            .map_err(|e| format!("{} cannot be read: {e}", file.display()))
    };
    let on = flag(&kept, SIGN_WHAT_I_DO, false);
    Ok(Setting {
        name: field(NAME)?,
        computer: field(COMPUTER)?,
        sign_what_i_do: on,
        sign_kinds: SignKind::ALL
            .into_iter()
            .filter(|kind| flag(&kept, kind.field(), on))
            .collect(),
        share_offer: offer_of(&kept),
    })
}

/// Whether the person turned signing on, in their user folder. Off when there is no folder or
/// the file cannot be read: nothing is signed and no key is made.
#[must_use]
pub fn signing_on() -> bool {
    crate::project::paths::user_folder()
        .and_then(|folder| read(&folder).ok())
        .is_some_and(|s| s.sign_what_i_do)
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

/// Keep `setting` in the user folder `folder`. Fields an earlier file held besides these stay.
///
/// # Errors
/// It cannot be written, with its path.
fn save(folder: &Path, setting: &Setting) -> Result<(), String> {
    let file = folder.join(FILE);
    let mut kept = object(&file)?.unwrap_or_else(|| json!({}));
    if !kept.is_object() {
        kept = json!({});
    }
    kept[NAME] = json!(setting.name);
    kept[COMPUTER] = json!(setting.computer);
    kept[SIGN_WHAT_I_DO] = json!(setting.sign_what_i_do);
    for kind in SignKind::ALL {
        kept[kind.field()] = json!(setting.sign_kinds.contains(&kind));
    }
    kept[SHARE_OFFER] = json!(if setting.share_offer.is_empty() {
        OFFER_UNSET
    } else {
        setting.share_offer.as_str()
    });
    let text = pretty(&kept);
    fs::create_dir_all(folder)
        .and_then(|()| crate::system::write::replace_private(&file, &format!("{text}\n")))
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

/// A change to what the person signs, and to the share offer.
#[derive(Debug, Clone, Default)]
pub struct SignPatch {
    pub sign_what_i_do: Option<bool>,
    /// The kinds the person turned on or off.
    pub sign_kinds: BTreeMap<SignKind, bool>,
    pub share_offer: Option<String>,
}

/// Change what the person signs in the user folder `folder`. Turning signing on turns on every
/// kind they did not name. Turning it off leaves the kinds as they were, and signs nothing.
///
/// # Errors
/// A share offer that is not one of its words, or a file that cannot be read or written.
pub fn change_signing(folder: &Path, patch: &SignPatch) -> Result<Setting, String> {
    let mut setting = read(folder)?;
    if let Some(on) = patch.sign_what_i_do {
        let turning_on = on && !setting.sign_what_i_do;
        setting.sign_what_i_do = on;
        if turning_on {
            setting.sign_kinds.extend(SignKind::ALL);
            if setting.share_offer == OFFER_OFFERED {
                OFFER_ACCEPTED.clone_into(&mut setting.share_offer);
            }
        }
    }
    for (kind, on) in &patch.sign_kinds {
        if *on {
            setting.sign_kinds.insert(*kind);
        } else {
            setting.sign_kinds.remove(kind);
        }
    }
    if let Some(offer) = &patch.share_offer {
        match offer.as_str() {
            OFFER_UNSET | OFFER_OFFERED | OFFER_DECLINED | OFFER_ACCEPTED => {
                setting.share_offer.clone_from(offer);
            }
            other => {
                return Err(format!(
                    "shareOffer is unset, offered, declined or accepted, not {other}"
                ))
            }
        }
    }
    save(folder, &setting)?;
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
