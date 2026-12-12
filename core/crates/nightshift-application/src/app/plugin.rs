//! The plugin copy the app works with: where it is, how it was found, and its version.

use std::path::PathBuf;

/// How the copy was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `NIGHTSHIFT_PLUGIN_ROOT` names it.
    Environment,
    /// The copy Claude Code installed.
    Claude,
    /// The copy Codex installed.
    Codex,
}

impl Source {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// An installed copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub source: Source,
    pub root: PathBuf,
    /// `None` when no manifest states one.
    pub version: Option<String>,
}

/// The copy the app works with: the one `NIGHTSHIFT_PLUGIN_ROOT` names, else the one Claude
/// Code installed, else Codex's; `None` when none is installed.
#[must_use]
pub fn locate() -> Option<Installed> {
    let named = std::env::var_os("NIGHTSHIFT_PLUGIN_ROOT")
        .filter(|v| !v.is_empty())
        .map(|r| (Source::Environment, PathBuf::from(r)));
    let installed = named.into_iter().chain(
        [(Source::Claude, "claude"), (Source::Codex, "codex")]
            .into_iter()
            .filter_map(|(source, host)| {
                nightshift_infra::installs::current(host).map(|root| (source, root))
            }),
    );
    installed
        .filter(|(_, root)| root.join("runtime/ns").is_file())
        .map(|(source, root)| {
            let host = match source {
                Source::Environment => None,
                Source::Claude => Some("claude"),
                Source::Codex => Some("codex"),
            };
            let version = nightshift_infra::plugin::version(&root, host);
            Installed {
                source,
                version: (version != "unknown").then_some(version),
                root,
            }
        })
        .next()
}

/// The hosts that have a Nightshift copy of their own installed, whose hooks run in their
/// sessions; the copy the app itself runs is not one of them.
#[must_use]
pub fn integrations() -> Vec<&'static str> {
    nightshift_infra::hosts::names()
        .into_iter()
        .filter(|host| nightshift_infra::installs::current(host).is_some())
        .collect()
}
