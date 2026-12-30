//! Which sections a morning page shows, and in which order.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::morning_read::SECTIONS;

use super::Page;
use crate::project::site::Site;
use crate::rules::prefs;

/// The documented readers of the page.
pub const VIEWS: [&str; 4] = ["owner", "reviewer", "release", "artifact"];

/// The reader the owner configured for the handoff, `owner` when it names none known.
pub(super) fn configured_view(site: &Site) -> String {
    let v = prefs::pref(site, "handoff", "view");
    if VIEWS.contains(&v.as_str()) {
        v
    } else {
        "owner".to_owned()
    }
}

impl Page<'_> {
    /// The sections the owner's settings ask for; `None` when they leave it to the profile.
    fn owner_sections(&self) -> Option<Vec<String>> {
        let chosen = prefs::pref(self.site, "handoff", "sections");
        if chosen.is_empty() || chosen == "[]" {
            return None;
        }
        Some(
            chosen
                .split(',')
                .map(|s| {
                    s.chars()
                        .filter(|c| !"[]\" ".contains(*c))
                        .collect::<String>()
                })
                .flat_map(|s| s.split('\n').map(str::to_owned).collect::<Vec<_>>())
                .filter(|s| !s.is_empty())
                .collect(),
        )
    }

    /// The morning report the profile in force picks, its key and file, on the views that take
    /// their sections from it; `None` when no profile is chosen.
    fn profile_report(&self) -> Option<(String, Option<PathBuf>)> {
        if !matches!(self.view.as_str(), "" | "artifact") {
            return None;
        }
        crate::rules::profile::project_entry(self.site, "morning-reports", "ns morning-receipt")
    }

    /// The sections the morning report `key` at `file` names, in its order; `None` when it cannot
    /// be read, or names no section this page renders.
    fn report_sections(key: &str, file: &Path) -> Option<Vec<String>> {
        let text = fs::read_to_string(file)
            .inspect_err(|e| {
                eprintln!(
                    "ns morning-receipt: the morning report {key} could not be read from {}: {e}",
                    file.display()
                );
            })
            .ok()?;
        let named = nightshift_domain::morning_read::report_sections(&text);
        (!named.is_empty()).then_some(named)
    }

    /// The sections this view shows when neither the owner nor a profile says.
    fn usual_sections(&self) -> Vec<String> {
        let names = match self.view.as_str() {
            "reviewer" => "review baseline changed architecture",
            "release" => "shift changed",
            "artifact" => "shift usage items review interruptions parked snags unsupported next",
            _ => return SECTIONS.iter().map(|s| (*s).to_owned()).collect(),
        };
        names.split(' ').map(str::to_owned).collect()
    }

    /// The sections to show, in order, and the morning report the profile names when its catalog
    /// does not hold it.
    pub(super) fn sections(&self) -> (Vec<String>, Option<String>) {
        if let Some(chosen) = self.owner_sections() {
            return (chosen, None);
        }
        match self.profile_report() {
            Some((key, Some(file))) => (
                Self::report_sections(&key, &file).unwrap_or_else(|| self.usual_sections()),
                None,
            ),
            Some((key, None)) => (self.usual_sections(), Some(key)),
            None => (self.usual_sections(), None),
        }
    }
}
