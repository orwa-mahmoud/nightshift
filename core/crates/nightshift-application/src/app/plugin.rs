//! The Nightshift runtime the app works with: where it is, how it was found, and its version. It
//! is found on its own, whatever each agent has installed: an agent's CLI is installed or not
//! whether or not a runtime is.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::record::said::said;
use crate::record::said::Said;
use nightshift_domain::agent_facts::version_at_least;

use super::contract::{text, value};

/// How the runtime was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `NIGHTSHIFT_PLUGIN_ROOT` names it.
    Environment,
    /// The copy the app's own core was packaged with.
    Packaged,
    /// The copy a host installed, by the host's name.
    Host(&'static str),
}

impl Source {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Environment => value("PLUGIN_SOURCES", "environment"),
            Self::Packaged => value("PLUGIN_SOURCES", "packaged"),
            Self::Host(name) => name,
        }
    }
}

/// Why no copy of the plugin can do what the app asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoCopy {
    /// No copy is installed anywhere.
    Missing,
    /// The copy that would do it cannot: why, and what to do about it.
    Unfit(Said),
}

impl std::fmt::Display for NoCopy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Missing => "no Nightshift runtime is installed for the app",
            Self::Unfit(why) => &why.text,
        })
    }
}

/// A runtime the app can run verbs through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub source: Source,
    pub root: PathBuf,
    /// The core that runs this copy's verbs.
    pub core: PathBuf,
    /// `None` when no manifest states one.
    pub version: Option<String>,
}

impl Installed {
    /// Why this runtime cannot do what the app asks of it; `None` when it can. The app's own
    /// packaged core is the app's version by construction.
    #[must_use]
    pub fn unsupported(&self) -> Option<Said> {
        if self.source == Source::Packaged {
            return None;
        }
        let version = self.version.as_deref()?;
        let needed = text("PLUGIN_COMPATIBLE_FROM");
        (!version_at_least(version, needed)).then(|| {
            said!(
                "copyOutdated",
                "The Nightshift runtime at {path} is version {version} and this app needs {needed} or later: update Nightshift there, or start the app with its own packaged core.",
                path = self.root.display(),
                version = version,
                needed = needed
            )
        })
    }

    /// This runtime, when it can do what the app asks of it.
    ///
    /// # Errors
    /// It is older than the app needs.
    pub fn fit(self) -> Result<Self, NoCopy> {
        match self.unsupported() {
            None => Ok(self),
            Some(why) => Err(NoCopy::Unfit(why)),
        }
    }
}

impl Installed {
    /// The host this copy was installed for, the only one it answers; `None` when it belongs to
    /// no host and answers any.
    #[must_use]
    pub fn owner(&self) -> Option<String> {
        Some(crate::host::hosts::installing_host(&self.root)).filter(|owner| owner != "any")
    }

    fn serves(&self, host: &str) -> bool {
        self.owner().is_none_or(|owner| owner == host)
    }
}

/// What the app knows about its runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runtime {
    Usable(Installed),
    /// A copy was selected and cannot run, and why.
    Unusable {
        source: Source,
        root: PathBuf,
        why: Said,
    },
    /// No copy anywhere.
    Missing,
}

fn version_of(root: &std::path::Path, host: Option<&str>) -> Option<String> {
    let version = crate::installed::plugin::version(root, host);
    (version != "unknown").then_some(version)
}

/// The copy at `root` as a runtime: usable with its launcher and a core, else why not.
fn at(source: Source, root: PathBuf, own_core: Option<PathBuf>) -> Runtime {
    if !root.join("runtime/ns").holds_file() {
        let why = if root.join("skills").holds_folder() {
            said!(
                "copySkillsOnly",
                "{path} holds Nightshift's skills and no runtime, so it can read no record and steer no shift: install the full plugin.",
                path = root.display()
            )
        } else {
            said!(
                "copyNoRuntime",
                "{path} holds no Nightshift runtime: install or update Nightshift there, then try again.",
                path = root.display()
            )
        };
        return Runtime::Unusable { source, root, why };
    }
    let Some(core) = own_core.or_else(|| crate::installed::plugin::core_exe(&root)) else {
        let why = said!(
            "copyNoCore",
            "The Nightshift runtime at {path} has no core for this computer: install it with {command}",
            path = root.display(),
            command = crate::installed::core_release::install_command(&root)
        );
        return Runtime::Unusable { source, root, why };
    };
    let host = match source {
        Source::Host(name) => Some(name),
        Source::Environment | Source::Packaged => None,
    };
    Runtime::Usable(Installed {
        source,
        version: version_of(&root, host),
        root,
        core,
    })
}

/// The copy this executable was packaged with: the nearest folder above it that holds the
/// plugin's skills. This executable is that copy's core.
fn packaged() -> Option<Runtime> {
    let exe = crate::system::env::current_exe().ok()?;
    let root = exe
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("skills/nightshift/SKILL.md").holds_file())?
        .to_path_buf();
    Some(at(Source::Packaged, root, Some(exe)))
}

/// The runtime the app works with. A root `NIGHTSHIFT_PLUGIN_ROOT` names is the person's choice
/// and is the only one looked at. Otherwise the copy the app's own core was packaged with, then
/// the newest usable copy a registered host installed.
#[must_use]
pub fn runtime() -> Runtime {
    if let Some(root) =
        crate::system::env::var_os("NIGHTSHIFT_PLUGIN_ROOT").filter(|v| !v.is_empty())
    {
        return at(Source::Environment, PathBuf::from(root), None);
    }
    if let Some(found) = packaged() {
        if matches!(found, Runtime::Usable(_)) {
            return found;
        }
    }
    let mut best: Option<Installed> = None;
    let mut broken: Option<Runtime> = None;
    for host in crate::host::hosts::names() {
        let Some(root) = crate::installed::installs::integration(host)
            .root()
            .map(std::path::Path::to_path_buf)
        else {
            continue;
        };
        match at(Source::Host(host), root, None) {
            Runtime::Usable(found) => {
                let newer = best.as_ref().is_none_or(|kept| {
                    let v = |i: &Installed| i.version.clone().unwrap_or_default();
                    v(&found) != v(kept) && version_at_least(&v(&found), &v(kept))
                });
                if newer {
                    best = Some(found);
                }
            }
            other => broken = broken.or(Some(other)),
        }
    }
    best.map(Runtime::Usable)
        .or(broken)
        .unwrap_or(Runtime::Missing)
}

/// The runtime that runs a verb for `host`, whichever host the app was opened from: the one the app
/// works with when it was installed for that host or for none, else the host's own copy, else the
/// copy the app was packaged with. [`Runtime::Unusable`] says what is wrong with the host's own
/// copy; [`Runtime::Missing`] is a host with no copy that serves it.
#[must_use]
pub fn runtime_for(host: &str) -> Runtime {
    let found = runtime();
    match &found {
        Runtime::Usable(copy) if !copy.serves(host) => {}
        _ => return found,
    }
    let own = crate::host::hosts::names()
        .into_iter()
        .find(|name| *name == host)
        .and_then(|name| {
            let root = crate::installed::installs::integration(name)
                .root()?
                .to_path_buf();
            Some(at(Source::Host(name), root, None))
        })
        .unwrap_or(Runtime::Missing);
    if matches!(own, Runtime::Usable(_)) {
        return own;
    }
    packaged()
        .filter(|copy| matches!(copy, Runtime::Usable(c) if c.serves(host)))
        .unwrap_or(own)
}

/// The usable runtime the app works with.
///
/// # Errors
/// None is installed, or the one that is cannot run.
pub fn found() -> Result<Installed, NoCopy> {
    match runtime() {
        Runtime::Usable(copy) => Ok(copy),
        Runtime::Unusable { why, .. } => Err(NoCopy::Unfit(why)),
        Runtime::Missing => Err(NoCopy::Missing),
    }
}

/// The usable runtime the app works with; `None` when there is none.
#[must_use]
pub fn locate() -> Option<Installed> {
    found().ok()
}

/// The runtime that does what the app asks for `host`.
///
/// # Errors
/// None is installed, or the one that serves the host cannot do it.
pub fn found_for(host: &str) -> Result<Installed, NoCopy> {
    match runtime_for(host) {
        Runtime::Usable(copy) => copy.fit(),
        Runtime::Unusable { why, .. } => Err(NoCopy::Unfit(why)),
        Runtime::Missing => Err(NoCopy::Unfit(serves_another(&found()?, host))),
    }
}

/// That `copy` was installed for another agent than `host`, which has none.
fn serves_another(copy: &Installed, host: &str) -> Said {
    let owner = copy.owner().unwrap_or_default();
    said!(
        "copyOfAnother",
        "Nightshift is not installed in {agent}, and the copy at {path} answers only {owner}: install Nightshift in {agent}, then try again.",
        agent = crate::host_registry::title(host),
        path = copy.root.display(),
        owner = crate::host_registry::title(&owner)
    )
}

/// The hosts that have a Nightshift copy of their own installed, whose hooks run in their
/// sessions; the copy the app itself runs is not one of them.
#[must_use]
pub fn integrations() -> Vec<&'static str> {
    crate::host::hosts::names()
        .into_iter()
        .filter(|host| crate::installed::installs::current(host).is_some())
        .collect()
}

/// The agents whose own Nightshift copy is there and cannot run a shift, such as one from before
/// the native core.
#[must_use]
pub fn unusable_integrations() -> Vec<&'static str> {
    crate::host::hosts::names()
        .into_iter()
        .filter(|host| {
            matches!(
                crate::installed::installs::integration(host),
                crate::installed::installs::Integration::Unusable { .. }
            )
        })
        .collect()
}
