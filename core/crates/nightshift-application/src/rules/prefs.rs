//! One owner preference as the shift reads it: tonight's snapshot when it froze the block, the
//! ending marker for where an ended shift files, else the rules. A start reads a snapshot it sets
//! aside as absent.

use crate::system::fs::OnDisk as _;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::frozen_field;

use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::record::records;
use crate::rules::policy_view::{policy_at_start, shift_policy};
use crate::rules::rules_loader::{json_text, load, load_read_only, Strictness};

/// The preference `block.key` as text; empty when nothing states it.
#[must_use]
pub fn pref(site: &Site, block: &str, key: &str) -> String {
    pref_as(site, block, key, &shift_policy(site), load)
}

/// [`pref`] without the rules read keeping a copy: for a preview that must change nothing.
#[must_use]
pub fn pref_read_only(site: &Site, block: &str, key: &str) -> String {
    pref_as(site, block, key, &shift_policy(site), load_read_only)
}

/// [`pref`] as a start of the shift of `site` reads it before the shift arms: tonight's snapshot
/// counts only when the start keeps it ([`policy_at_start`]).
#[must_use]
pub fn pref_at_start(site: &Site, block: &str, key: &str) -> String {
    pref_as(site, block, key, &kept_at_start(site), load)
}

type Loader = fn(
    &Site,
    Strictness,
    &dyn crate::rules::rules_loader::Notice,
) -> Result<crate::rules::rules_loader::Rules, String>;

/// Whether a start of the shift of `site` finds `block.key` answered by the shift itself, so its
/// rules do not: tonight's snapshot that the start keeps froze it, or the end marker records it.
#[must_use]
pub fn shift_answers_at_start(site: &Site, block: &str, key: &str) -> bool {
    answer_over_rules(site, block, key, &kept_at_start(site)).is_some()
}

/// Tonight's snapshot of the shift of `site` as a start reads it: absent when the start sets it
/// aside.
fn kept_at_start(site: &Site) -> ShiftPolicy {
    if policy_at_start(site).is_set_aside() {
        ShiftPolicy::Absent
    } else {
        shift_policy(site)
    }
}

/// The preference `block.key` as the shift of `site` answers it over its rules, with `tonight` its
/// snapshot: the snapshot when it froze the setting, empty when the snapshot cannot be read, else
/// the end marker's archive setting. `None` when the rules answer.
fn answer_over_rules(site: &Site, block: &str, key: &str, tonight: &ShiftPolicy) -> Option<String> {
    match tonight {
        ShiftPolicy::Ok(snapshot) => frozen_pref(&snapshot.document, block, key),
        ShiftPolicy::Malformed(_) => Some(String::new()),
        ShiftPolicy::Absent => Some(ended_pref(site, block, key)).filter(|ended| !ended.is_empty()),
    }
}

fn pref_as(site: &Site, block: &str, key: &str, tonight: &ShiftPolicy, load: Loader) -> String {
    if let Some(answer) = answer_over_rules(site, block, key, tonight) {
        return answer;
    }
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return String::new();
    }
    load(site, Strictness::Lenient, &ParkNotice)
        .ok()
        .and_then(|r| r.get_in(block, key))
        .unwrap_or_default()
}

/// The setting as the shift policy froze it: empty when it is not one a policy freezes or was frozen
/// with no value. `None` when the policy has no word on it, neither the block nor the setting, as
/// one written before the setting existed: the rules answer then, as they do for `ns status`.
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
    if frozen_field(&format!("{block}.{key}")).is_none() {
        return Some(String::new());
    }
    let value = frozen(document, block, key)?;
    if value.is_null() {
        return Some(String::new());
    }
    Some(json_text(&serde_json::to_string(value).unwrap_or_default()))
}

/// What the policy `document` froze of the setting `block.key`, JSON null for none; `None` where the
/// rules answer for it.
pub(crate) fn frozen<'v>(
    document: &'v serde_json::Map<String, serde_json::Value>,
    block: &str,
    key: &str,
) -> Option<&'v serde_json::Value> {
    frozen_field(&format!("{block}.{key}"))?;
    document.get(block)?.get(key)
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::pref;
    use crate::project::site::Site;

    #[test]
    fn a_setting_the_policy_never_heard_of_is_the_rules_and_one_it_froze_is_its_own() {
        let root = std::env::temp_dir().join(format!("ns-prefs-{}", std::process::id()));
        let shift = root.join(".nightshift/shifts/night");
        fs::create_dir_all(shift.join("runtime")).expect("a folder");
        for (file, text) in [
            (root.join(".nightshift/state-version"), "5\n"),
            (
                root.join(".nightshift/rules.json"),
                r#"{"shift": {"hours": 3, "isolation": "none", "teardown": "make clean"}}"#,
            ),
            (
                shift.join("runtime/shift-policy.json"),
                r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"start-defaults","verificationLevel":"none","toolingPolicy":"auto-add","shift":{"hours":null,"isolation":"worktree"}}"#,
            ),
        ] {
            fs::write(file, text).expect("written");
        }
        let site = Site::open(&root, Some("night".to_owned())).expect("the site opens");
        let read = |key| pref(&site, "shift", key);
        assert_eq!(read("teardown"), "make clean");
        assert_eq!(read("isolation"), "worktree");
        assert_eq!(read("hours"), "", "frozen with no limit");
        fs::remove_dir_all(&root).expect("removed");
    }
}
