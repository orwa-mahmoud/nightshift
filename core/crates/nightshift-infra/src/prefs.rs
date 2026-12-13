//! One owner preference as the shift reads it: tonight's snapshot when it froze the block, the
//! ending marker for where an ended shift files, else the rules.

use std::fs;

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::frozen_field;

use crate::decisions::ParkNotice;
use crate::records;
use crate::rules_loader::{json_text, load, load_read_only, Strictness};
use crate::site::Site;

/// The preference `block.key` as text; empty when nothing states it.
#[must_use]
pub fn pref(site: &Site, block: &str, key: &str) -> String {
    pref_as(site, block, key, load)
}

/// [`pref`] without the rules read keeping a copy: for a preview that must change nothing.
#[must_use]
pub fn pref_read_only(site: &Site, block: &str, key: &str) -> String {
    pref_as(site, block, key, load_read_only)
}

type Loader = fn(
    &Site,
    Strictness,
    &dyn crate::rules_loader::Notice,
) -> Result<crate::rules_loader::Rules, String>;

fn pref_as(site: &Site, block: &str, key: &str, load: Loader) -> String {
    let text = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    match ShiftPolicy::read(text.as_deref()) {
        ShiftPolicy::Ok(snapshot) => {
            if let Some(frozen) = frozen_pref(&snapshot.document, block, key) {
                return frozen;
            }
        }
        ShiftPolicy::Malformed(_) => return String::new(),
        ShiftPolicy::Absent => {
            let ended = ended_pref(site, block, key);
            if !ended.is_empty() {
                return ended;
            }
        }
    }
    if !site.path("rules").is_some_and(|r| r.is_file()) {
        return String::new();
    }
    load(site, Strictness::Lenient, &ParkNotice)
        .ok()
        .and_then(|r| r.get_in(block, key))
        .unwrap_or_default()
}

/// The setting as the shift policy froze it, when the policy holds `block`: empty when the
/// setting is not one a policy freezes or the policy leaves it out. `None` without the block.
fn frozen_pref(
    document: &serde_json::Map<String, serde_json::Value>,
    block: &str,
    key: &str,
) -> Option<String> {
    if !document
        .get(block)
        .is_some_and(serde_json::Value::is_object)
    {
        return None;
    }
    let name = format!("{block}.{key}");
    if frozen_field(&name).is_none() {
        return Some(String::new());
    }
    let mut value = serde_json::Value::Object(document.clone());
    for part in name.split('.') {
        value = value.get(part).cloned().unwrap_or(serde_json::Value::Null);
    }
    if value.is_null() {
        return Some(String::new());
    }
    Some(json_text(
        &serde_json::to_string(&value).unwrap_or_default(),
    ))
}

/// The archive setting the end marker of a shift with no policy recorded; empty for any other.
fn ended_pref(site: &Site, block: &str, key: &str) -> String {
    let field = match (block, key) {
        ("archive", "root") => Some("archiveRoot"),
        ("archive", "layout") => Some("archiveLayout"),
        _ => None,
    };
    field
        .and_then(|f| site.path("ended").and_then(|e| records::field(&e, f)))
        .unwrap_or_default()
}
