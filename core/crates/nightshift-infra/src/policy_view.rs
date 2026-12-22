//! The policy a workspace runs under, as every reader sees it: the resolved settings with their
//! source and expiry, and the owner's shift defaults.

use std::fs;

use nightshift_domain::defaults::{read as read_defaults, Defaults, ShiftBlock};
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::{resolve, Setting};

use crate::decisions::ParkNotice;
use crate::rules_loader::{json_text, load, load_read_only, Rules, Strictness};
use crate::site::Site;

/// The live shift policy.
#[must_use]
pub fn shift_policy(site: &Site) -> ShiftPolicy {
    let text = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    ShiftPolicy::read(text.as_deref())
}

/// Every setting resolved from the rules and tonight's snapshot, and why the rules could not be
/// loaded strictly when they could not.
#[must_use]
pub fn settings(site: &Site) -> (Vec<Setting>, Option<String>) {
    let rules_file = site.path("rules").unwrap_or_default();
    let present = rules_file.is_file();
    let why = present
        .then(
            || match load_read_only(site, Strictness::Strict, &ParkNotice) {
                Ok(_) => None,
                Err(reason) if reason.is_empty() => Some("unreadable".to_owned()),
                Err(reason) => Some(reason),
            },
        )
        .flatten();
    let rules = present
        .then(|| load(site, Strictness::Lenient, &ParkNotice).ok())
        .flatten();
    let policy = shift_policy(site);
    let snapshot = match &policy {
        ShiftPolicy::Ok(snapshot) => Some(snapshot),
        _ => None,
    };
    (
        resolve(rules.as_ref().map(|r| r.rows.as_slice()), snapshot),
        why,
    )
}

/// One `name=value (source, expiry)` line per setting, as `shift-policy resolve --table` prints.
/// A path in the records is named by the folder the project keeps them in.
#[must_use]
pub fn table_line(site: &Site, s: &Setting) -> String {
    let value = json_text(&s.value);
    let value = match value.strip_prefix(STATE_FOLDER) {
        Some(inside) if inside.starts_with('/') => format!("{}{inside}", site.records_name()),
        _ => value,
    };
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
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok());
    let rules = site
        .path("rules")
        .filter(|p| p.is_file())
        .map(|_| RulesShift(load(site, Strictness::Lenient, &ParkNotice).ok()));
    read_defaults(
        legacy.as_deref(),
        rules.as_ref().map(|r| r as &dyn ShiftBlock),
    )
}
