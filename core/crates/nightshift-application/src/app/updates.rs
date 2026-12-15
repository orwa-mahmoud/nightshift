//! What the app tells a person about newer versions: the screens it can put in place by itself,
//! and the agents whose copy of the plugin is older.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use nightshift_infra::updates::{self, Published};
use nightshift_infra::{clock, plugin};

use crate::host_registry;

use super::{agents, contract, settings};

/// How long an answer holds before the app looks again.
const LOOK_AGAIN: Duration = Duration::from_hours(12);
/// How long the app waits after a look that failed.
const TRY_AGAIN: Duration = Duration::from_hours(1);

/// When the last look failed; one look at a time, and callers that wait share its answer.
static FAILED: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(Mutex::default);

/// The screens the app serves now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serving {
    /// The version, when it fits this core.
    pub version: Option<String>,
    /// Whether a person named them, so no other version takes their place.
    pub chosen: bool,
}

/// Whether to look only when the last answer is old, or whatever its age.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    WhenDue,
    Now,
}

fn last() -> Option<Published> {
    updates::kept().unwrap_or_else(|e| {
        eprintln!("ns ui: the last look for updates is ignored: {e}");
        None
    })
}

fn is_old(published: Option<&Published>) -> bool {
    published.is_none_or(|p| {
        let age = clock::epoch_now().saturating_sub(p.at);
        // An answer from the future was written under another clock.
        u64::try_from(age).map_or(true, |age| age > LOOK_AGAIN.as_secs())
    })
}

/// What is published, looked up when `look` asks for it, and whether the last look failed.
fn published(look: Look) -> (Option<Published>, bool) {
    let mut failed = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = last();
    let due = match look {
        Look::Now => true,
        Look::WhenDue => {
            is_old(kept.as_ref()) && failed.is_none_or(|at| at.elapsed() > TRY_AGAIN) && allowed()
        }
    };
    if !due {
        return (kept, failed.is_some());
    }
    let answer = plugin::root()
        .ok_or_else(|| "no plugin folder names where to look".to_owned())
        .and_then(|root| updates::ask(&root));
    match answer {
        Ok(found) => {
            *failed = None;
            if let Err(e) = updates::keep(&found) {
                eprintln!("ns ui: what was found about updates was not kept: {e}");
            }
            (Some(found), false)
        }
        Err(e) => {
            eprintln!("ns ui: looking for updates failed: {e}");
            *failed = Some(Instant::now());
            (kept, true)
        }
    }
}

/// Whether the person lets the app look by itself.
fn allowed() -> bool {
    settings::read().map_or_else(
        |e| {
            eprintln!("ns ui: the settings could not be read, so no updates are looked for: {e}");
            false
        },
        |c| c.settings["updateChecks"] == json!(true),
    )
}

/// The screens to offer over `serving`: the newest that fit this core, when they are newer.
fn ready(published: &Published, serving: &Serving) -> Option<String> {
    let newest = published.screens_for(&contract::digest())?;
    let better = !serving.chosen
        && serving
            .version
            .as_deref()
            .is_none_or(|v| updates::newer(newest, v));
    better.then(|| newest.to_owned())
}

/// What the screens show about updates.
#[must_use]
pub fn report(serving: &Serving, look: Look) -> Value {
    let (published, failed) = published(look);
    let released = published.as_ref().and_then(|p| p.plugin.as_deref());
    let old = updates::behind(released);
    let newest = old.first().map(|b| b.newest.as_str()).or(released);
    json!({
        "checkedAt": published.as_ref().map(|p| p.at * 1000),
        "failed": failed,
        "screens": {
            "version": serving.version,
            "ready": published.as_ref().and_then(|p| ready(p, serving)),
        },
        "plugin": {
            "newest": newest,
            "old": old.iter().map(|copy| json!({
                "host": copy.host,
                "title": host_registry::title(copy.host),
                "version": copy.version,
                "updatable": agents::updates_plugin(copy.host),
            })).collect::<Vec<_>>(),
        },
    })
}

/// Install the screens [`report`] offers over `serving`; false when it offers none.
///
/// # Errors
/// They cannot be fetched or checked; the text is what the installer said.
pub fn install_screens(serving: &Serving) -> Result<bool, String> {
    let Some(version) = last().and_then(|p| ready(&p, serving)) else {
        return Ok(false);
    };
    fetch(&["--version", &version])?;
    Ok(true)
}

fn fetch(which: &[&str]) -> Result<(), String> {
    let root = plugin::root().ok_or("no plugin folder holds the installer")?;
    let mut args = vec![crate::INSTALL_UI_VERB];
    args.extend_from_slice(which);
    plugin::run_launcher(&root, &args)
}

/// The screens to fetch before the app starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// The ones the plugin copy ships with, checked against its own digest.
    Named(String),
    /// The newest published for this core.
    Newest(String),
}

impl Wanted {
    #[must_use]
    pub fn version(&self) -> &str {
        match self {
            Self::Named(version) | Self::Newest(version) => version,
        }
    }

    /// Install them.
    ///
    /// # Errors
    /// They cannot be fetched or checked; the text is what the installer said.
    pub fn fetch(&self) -> Result<(), String> {
        match self {
            Self::Named(_) => fetch(&["--named"]),
            Self::Newest(version) => fetch(&["--version", version]),
        }
    }
}

/// What the app fetches as it starts: the screens its plugin copy names, when they fit this core
/// and come after `fitting`, the newest installed that do; with nothing that fits and nothing
/// named, the newest published that do.
///
/// # Errors
/// Nothing installed fits, and what is published cannot be read.
pub fn wanted(fitting: Option<&str>) -> Result<Option<Wanted>, String> {
    let Some(root) = plugin::root() else {
        return Ok(None);
    };
    let ours = contract::digest();
    if let Some(named) = updates::named_screens(&root).filter(|n| n.contract == ours) {
        if fitting.is_none_or(|v| updates::newer(&named.version, v)) {
            return Ok(Some(Wanted::Named(named.version)));
        }
    }
    if fitting.is_some() {
        return Ok(None);
    }
    let published = updates::ask(&root)?;
    Ok(published
        .screens_for(&ours)
        .map(|v| Wanted::Newest(v.to_owned())))
}
