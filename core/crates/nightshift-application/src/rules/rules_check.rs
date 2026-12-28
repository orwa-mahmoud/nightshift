//! What Start asks of the rules before it arms: that they read strictly, that a member's settings
//! read, the value of one setting with its session override, the keys a file names, and how an
//! ask tool is set.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::fits;
use nightshift_domain::rules::{Kind, Row};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::decisions::ParkNotice;
use crate::record::record_files::entries;
use crate::rules::rules_loader::{ingest, json_text, load, Rules, Strictness};

/// How the rules read.
#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    Readable,
    Missing,
    /// Not the accepted shape, and why.
    Broken(String),
}

/// Whether the rules read strictly, their item budget and fresh-session threshold included.
#[must_use]
pub fn check(site: &Site) -> Check {
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Check::Missing;
    }
    match load(site, Strictness::Strict, &ParkNotice) {
        Err(reason) if reason.is_empty() => Check::Broken("unreadable".to_owned()),
        Err(reason) => Check::Broken(reason),
        Ok(rules) => {
            let budget = rules.get_in("shift", "itemBudget").unwrap_or_default();
            if !budget.is_empty() && nightshift_domain::budget::parse(&budget).is_err() {
                return Check::Broken("shift.itemBudget is not a valid budget".to_owned());
            }
            if let Some(written) = unread_threshold(&rules) {
                return Check::Broken(format!(
                    "shift.freshSessionAboveTokens is {written}, not a number of tokens from 0 to {}",
                    u64::MAX
                ));
            }
            Check::Readable
        }
    }
}

/// The threshold above which Start offers a fresh session, as written, when Start cannot read it
/// as a number of tokens.
fn unread_threshold(rules: &Rules) -> Option<String> {
    let text = rules.get_in("shift", "freshSessionAboveTokens")?;
    if text.parse::<u64>().is_ok() {
        return None;
    }
    let row = rules
        .rows
        .iter()
        .find(|r| r.p1 == "shift" && r.p2 == "freshSessionAboveTokens" && r.p3.is_empty());
    Some(
        row.map(|r| r.value.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or(text),
    )
}

/// What keeps the member settings `name` from being used: one line per problem.
#[must_use]
pub fn member_problems(site: &Site, name: &str) -> Vec<String> {
    let ok_name = !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !ok_name {
        return vec![format!(
            "the name {name} is not a settings name: lowercase letters, digits and hyphens"
        )];
    }
    let Some(dir) = site.path("settings") else {
        return vec!["this layout keeps no member settings".to_owned()];
    };
    let file = dir.join(format!("{name}.json"));
    if !is_plain_file(&file) {
        return vec![match entries(&dir) {
            Ok((_, files)) => fits::MEMBER_SETTINGS
                .refusal(name, files.iter().filter_map(|f| f.strip_suffix(".json"))),
            Err(e) => format!("settings/ cannot be listed: {e}"),
        }];
    }
    match ingest(&file) {
        Ok(_) => Vec::new(),
        Err(reason) => vec![format!("settings/{name}.json: {reason}")],
    }
}

/// One top-level setting: the session's override when it is set, else the rules' value.
#[must_use]
pub fn rule(site: &Site, key: &str, overriding: Option<&str>) -> String {
    if let Some(v) = overriding.filter(|v| !v.is_empty()) {
        return v.to_owned();
    }
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return String::new();
    }
    load(site, Strictness::Lenient, &ParkNotice)
        .ok()
        .and_then(|r| r.get_scalar(key))
        .unwrap_or_default()
}

/// The top-level keys a rules file names, in the order it names them.
#[must_use]
pub fn keys(file: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in ingest(file).unwrap_or_default() {
        if !row.p1.is_empty() && !out.contains(&row.p1) {
            out.push(row.p1);
        }
    }
    out
}

fn find<'a>(rows: &'a [Row], p1: &str, p2: &str) -> Option<&'a Row> {
    rows.iter()
        .find(|r| r.p1 == p1 && r.p2 == p2 && r.p3.is_empty())
}

/// How the rules set an ask tool: `allow` (an empty value), `deny`, `missing` or `invalid`.
#[must_use]
pub fn tool_state(file: &Path, tool: &str) -> &'static str {
    let Ok(rows) = ingest(file) else {
        return "invalid";
    };
    let Some(block) = find(&rows, "toolDeny", "") else {
        return "missing";
    };
    if block.kind != Kind::Object {
        return "invalid";
    }
    let Some(row) = find(&rows, "toolDeny", tool) else {
        return "missing";
    };
    if row.kind != Kind::String {
        return "invalid";
    }
    if json_text(&row.value).is_empty() {
        "allow"
    } else {
        "deny"
    }
}

/// The settings the watchman refuses to arm without: each rule key, the session variable that
/// overrides it, and whether the watchman expands it as a prompt it injects.
const WATCH_SETTINGS: [(&str, &str, bool); 3] = [
    ("watchRetrySeconds", "NIGHTSHIFT_WATCH_RETRY", false),
    ("revivalPrompt", "NIGHTSHIFT_REVIVAL_PROMPT", true),
    ("freshRevivalPrompt", "NIGHTSHIFT_FRESH_PROMPT", true),
];

/// The watch settings that read empty for `site`, as the watchman would read them: each from its
/// session variable or the rules file, a prompt expanded as the watchman injects it.
#[must_use]
pub fn empty_watch_settings(site: &Site) -> Vec<&'static str> {
    WATCH_SETTINGS
        .into_iter()
        .filter(|(key, var, injected)| {
            let value = rule(site, key, crate::system::env::var(var).ok().as_deref());
            let value = if *injected {
                site.expand(&value)
            } else {
                value
            };
            value.is_empty()
        })
        .map(|(key, _, _)| key)
        .collect()
}
