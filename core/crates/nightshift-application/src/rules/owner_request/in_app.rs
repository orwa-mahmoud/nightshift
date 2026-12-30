//! Changes an agent asked for in the app, which wait there for the person's click.

use std::io;

use nightshift_domain::owner_request::{Proposal, Since, Waiting};
use nightshift_domain::owner_words;
use serde_json::{json, Value};

use super::{folder, live, read, LOCK_TRIES};
use crate::project::site::Site;
use crate::system::clock;
use crate::system::lock::PidLock;
use crate::system::write;

/// A change an agent asked for through the app, waiting for the person's click there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InApp {
    pub id: String,
    /// The shift it is shown with.
    pub shift: String,
    /// The command that makes it, and its arguments.
    pub verb: String,
    pub args: Vec<String>,
    pub waiting: Waiting,
}

/// The file of the changes that wait in the app.
const IN_APP: &str = "in-app.json";

impl InApp {
    pub(super) fn to_json(&self) -> Value {
        json!({ "id": self.id, "shift": self.shift, "verb": self.verb, "args": self.args, "waiting": self.waiting.to_json() })
    }

    pub(super) fn from_json(v: &Value) -> Option<Self> {
        let text = |name: &str| v.get(name)?.as_str().map(str::to_owned);
        Some(Self {
            id: text("id")?,
            shift: text("shift")?,
            verb: text("verb")?,
            args: v
                .get("args")?
                .as_array()?
                .iter()
                .filter_map(|a| a.as_str().map(str::to_owned))
                .collect(),
            waiting: Waiting::from_json(v.get("waiting")?)?,
        })
    }
}

/// Every change that still waits for a click in the app.
#[must_use]
pub fn waiting_in_app(site: &Site) -> Vec<InApp> {
    let (now, live) = (clock::epoch_now(), live(site));
    let Some(all) = folder(site).ok().and_then(|d| read(&d.join(IN_APP))) else {
        return Vec::new();
    };
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(InApp::from_json)
        .filter(|w| w.waiting.stands(now, &live))
        .collect()
}

/// Rewrites the changes that wait in the app as `work` leaves them.
fn change_in_app<T>(site: &Site, work: impl FnOnce(&mut Vec<InApp>) -> T) -> io::Result<T> {
    let dir = folder(site)?;
    let _held = PidLock::acquire(&dir.join("lock"), LOCK_TRIES)
        .ok_or_else(|| io::Error::other(format!("{} is held by another process", dir.display())))?;
    let mut all = waiting_in_app(site);
    let out = work(&mut all);
    let all: Vec<Value> = all.iter().map(InApp::to_json).collect();
    write::replace_private(&dir.join(IN_APP), &Value::Array(all).to_string())?;
    Ok(out)
}

/// Let `asked`, which the command `call` makes, wait for the person's click in the app, shown with
/// the shift `shift`. The same change asked for again is the one already waiting.
///
/// # Errors
/// It could not be written.
pub fn wait_in_app(
    site: &Site,
    shift: &str,
    call: &[String],
    asked: &Proposal,
) -> io::Result<InApp> {
    let key = asked.change.key();
    let digest = nightshift_domain::digest::sha256_hex(format!("{shift} {key}").as_bytes());
    let (verb, args) = call
        .split_first()
        .ok_or_else(|| io::Error::other("no command was named"))?;
    let new = InApp {
        id: digest[..16].to_owned(),
        shift: shift.to_owned(),
        verb: verb.clone(),
        args: args.to_vec(),
        waiting: Waiting::new(
            Since {
                at: clock::epoch_now(),
                record: 0,
            },
            asked,
            owner_words::question(asked, "en"),
            &live(site),
        ),
    };
    put_in_app(site, &new)?;
    Ok(new)
}

/// Put `change` with those that wait in the app, in the place of the same one asked for before.
///
/// # Errors
/// The records could not be written.
pub fn put_in_app(site: &Site, change: &InApp) -> io::Result<()> {
    change_in_app(site, |all| {
        all.retain(|w| w.id != change.id);
        all.push(change.clone());
    })
}

/// Take the change `id` of the shift `shift` out of those that wait in the app, once the person
/// answered it.
///
/// # Errors
/// The records could not be written.
pub fn answered_in_app(site: &Site, shift: &str, id: &str) -> io::Result<Option<InApp>> {
    change_in_app(site, |all| {
        let at = all.iter().position(|w| w.id == id && w.shift == shift)?;
        Some(all.remove(at))
    })
}
