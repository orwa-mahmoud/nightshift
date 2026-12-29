//! The policy a workspace runs under, as every reader sees it: the resolved settings with their
//! source and expiry, what a start does with tonight's snapshot, and the owner's shift defaults.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use nightshift_domain::defaults::{read as read_defaults, Defaults, ShiftBlock};
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::{resolve, Setting};

use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::rules::rules_loader::{json_text, load, load_read_only, Rules, Strictness};

/// The live shift policy.
#[must_use]
pub fn shift_policy(site: &Site) -> ShiftPolicy {
    let text = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    ShiftPolicy::read(text.as_deref())
}

/// What a start does with tonight's snapshot before the shift arms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyAtStart {
    /// It keeps the snapshot: one that reads, in a file, whose shift the archive has not filed.
    Kept,
    /// It finds no snapshot in a file, and arms from the rules.
    Absent,
    /// It sets aside a snapshot that cannot be read, for the reason given, and arms from the rules.
    Malformed(String),
    /// It sets aside the snapshot of the shift `id`, which has already run and is filed as `filed`,
    /// and arms from the rules.
    Filed { id: String, filed: PathBuf },
}

impl PolicyAtStart {
    /// Whether the start sets the snapshot aside, so the shift reads its rules where it would have
    /// read the snapshot.
    #[must_use]
    pub fn is_set_aside(&self) -> bool {
        matches!(self, Self::Malformed(_) | Self::Filed { .. })
    }
}

/// What a start of the shift of `site` does with tonight's snapshot: a malformed one, or one whose
/// shift the archive has already filed, is set aside.
#[must_use]
pub fn policy_at_start(site: &Site) -> PolicyAtStart {
    let in_a_file = site.path("shift-policy").is_some_and(|p| p.holds_file());
    match shift_policy(site) {
        ShiftPolicy::Malformed(reason) => PolicyAtStart::Malformed(reason),
        ShiftPolicy::Ok(snapshot) if in_a_file => {
            match crate::filing::archive::archived_policy(site, &snapshot.shift_id) {
                Some(filed) => PolicyAtStart::Filed {
                    id: snapshot.shift_id,
                    filed,
                },
                None => PolicyAtStart::Kept,
            }
        }
        _ => PolicyAtStart::Absent,
    }
}

/// Every setting resolved from the rules and tonight's snapshot, and why the rules could not be
/// loaded strictly when they could not.
#[must_use]
pub fn settings(site: &Site) -> (Vec<Setting>, Option<String>) {
    let rules_file = site.path("rules").unwrap_or_default();
    let present = rules_file.holds_file();
    let why = present
        .then(
            || match load_read_only(site, Strictness::Strict, &ParkNotice) {
                Ok(_) => None,
                Err(reason) if reason.is_empty() => Some("unreadable".to_owned()),
                Err(reason) => Some(reason),
            },
        )
        .flatten();
    let frozen = crate::rules::freeze::held(site);
    let rules = (present || frozen)
        .then(|| load(site, Strictness::Lenient, &ParkNotice).ok())
        .flatten();
    let policy = shift_policy(site);
    let snapshot = match &policy {
        ShiftPolicy::Ok(snapshot) => Some(snapshot),
        _ => None,
    };
    let mut settings = resolve(rules.as_ref().map(|r| r.rows.as_slice()), snapshot);
    if let Some(freeze) = crate::rules::freeze::read(site) {
        for setting in &mut settings {
            if setting.source == "one-shift" || setting.name == "deadlineEpoch" {
                continue;
            }
            if let Some(origin) = freeze.origin_of(&setting.name) {
                setting.source = origin;
            }
        }
    }
    (settings, why)
}

/// One `name=value (source, expiry)` line per setting, as `shift-policy resolve --table` prints.
/// A path in the records is named by the folder the project keeps them in.
#[must_use]
pub fn table_line(site: &Site, s: &Setting) -> String {
    let value = site.stored_name(&json_text(&s.value));
    format!("{}={value} ({}, {})", s.name, s.source, s.expiry)
}

struct RulesShift(Option<Rules>);

impl ShiftBlock for RulesShift {
    fn get(&self, key: &str) -> Option<String> {
        self.0.as_ref()?.get_in("shift", key)
    }
}

/// The owner's shift defaults, and whether they could not be read.
#[must_use]
pub fn defaults(site: &Site) -> (Defaults, bool) {
    let legacy = site
        .path("shift-defaults")
        .filter(|p| p.holds_file())
        .and_then(|p| fs::read_to_string(p).ok());
    let rules = site
        .path("rules")
        .filter(|p| p.holds_file())
        .map(|_| RulesShift(load(site, Strictness::Lenient, &ParkNotice).ok()));
    read_defaults(
        legacy.as_deref(),
        rules.as_ref().map(|r| r as &dyn ShiftBlock),
    )
}
