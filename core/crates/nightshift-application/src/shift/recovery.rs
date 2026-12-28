//! Whether an unattended revival could happen at all: the launch scope the owner chose for
//! recovery, and the scope a revival would actually start a session at.

use crate::system::fs::OnDisk as _;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::builtin;
use serde_json::Value;

use crate::host::hosts;
use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::record::said::{said, Said};
use crate::rules::policy_view;
use crate::rules::rules_loader::{json_text, load, Strictness};

/// The owner's recovery launch scope, read from the rules on every call: the session override,
/// the rules' value, the built-in when the rules say nothing, or `inherit-recorded-scope` when
/// the value is not one Nightshift knows or the rules cannot be read.
#[must_use]
pub fn launch_scope(site: &Site) -> String {
    let value = if let Some(v) = crate::system::env::var("NIGHTSHIFT_LAUNCH_SCOPE")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(v)
    } else if site.path("rules").is_some_and(|r| r.holds_file()) {
        match load(site, Strictness::Lenient, &ParkNotice) {
            Ok(rules) => Some(
                rules
                    .get_in("recovery", "launchScope")
                    .unwrap_or_default()
                    .replace(['\r', '\n'], ""),
            ),
            Err(reason) if reason == "missing" => Some(String::new()),
            Err(_) => None,
        }
    } else {
        Some(String::new())
    };
    match value.as_deref() {
        Some(v @ ("host-default" | "host-grant" | "inherit-recorded-scope")) => v.to_owned(),
        Some("") => {
            json_text(builtin("recovery.launchScope").unwrap_or("\"inherit-recorded-scope\""))
        }
        _ => "inherit-recorded-scope".to_owned(),
    }
}

fn launch_field(site: &Site, key: &str) -> String {
    match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(s) => s
            .document
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// The scope a revival of `host` would start a session at: `host-default`, `recorded:<scope>`, or
/// `unavailable:<why>`.
#[must_use]
pub fn effective_scope(site: &Site, host: &str) -> String {
    match launch_scope(site).as_str() {
        "host-grant" => return "unavailable:host-grant".to_owned(),
        "host-default" => return "host-default".to_owned(),
        _ => {}
    }
    let (recorded, provenance) = match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(_) => (
            launch_field(site, "launchScope"),
            launch_field(site, "launchProvenance"),
        ),
        // A start records the scope of the session it runs in.
        ShiftPolicy::Absent if site.start().is_some() => {
            let (scope, provenance) =
                crate::rules::policy_write::launch_observed(&hosts::env_host());
            (scope, provenance.to_owned())
        }
        ShiftPolicy::Absent => return "unavailable:unrecorded".to_owned(),
        ShiftPolicy::Malformed(_) => return "unavailable:unreadable".to_owned(),
    };
    if provenance == "observed" && !recorded.is_empty() && recorded != "unknown" {
        let supported = hosts::field(host, "LAUNCH_SCOPES")
            .unwrap_or_default()
            .split_whitespace()
            .any(|s| s == recorded);
        return if supported {
            format!("recorded:{recorded}")
        } else {
            format!("unavailable:unsupported:{recorded}")
        };
    }
    "unavailable:unrecorded".to_owned()
}

/// The one sentence that says why a revival is refused; `None` for a scope that is not a refusal.
#[must_use]
pub fn refusal(scope: &str) -> Option<String> {
    refusal_said(scope).map(|said| said.text)
}

/// What `refusal` says, with the words a page puts it in.
#[must_use]
pub fn refusal_said(scope: &str) -> Option<Said> {
    Some(match scope {
        "unavailable:host-grant" => said!(
            "hostGrantGone",
            "host-grant is no longer supported; configure permissions directly in the host and choose host-default for recovery"
        ),
        "unavailable:unrecorded" => said!(
            "scopeUnrecorded",
            "the host named no scope for the session this shift was started in, so there is nothing to inherit and no way to show a revival would be no broader"
        ),
        "unavailable:unreadable" => said!(
            "scopeUnreadable",
            "the policy that records the launch scope cannot be read, so what this shift was started under is unknown"
        ),
        s => {
            if let Some(f) = s.strip_prefix("unavailable:missing-file:") {
                said!("fileMissing", "Nightshift file missing: {path}", path = f)
            } else {
                let r = s.strip_prefix("unavailable:unsupported:")?;
                said!(
                    "scopeUnsupported",
                    "the shift was started under '{scope}', which Nightshift does not restore automatically",
                    scope = r
                )
            }
        }
    })
}

/// What the owner can do about a refused revival scope.
#[must_use]
pub fn repair(site: &Site, scope: &str) -> String {
    let rules = site.name("rules");
    if let Some(f) = scope.strip_prefix("unavailable:missing-file:") {
        return format!("Nightshift file missing: {f}");
    }
    let configured = launch_scope(site);
    if configured == "host-default" {
        return format!("recovery.launchScope is already host-default in {rules}");
    }
    if let Some(f) = configured.strip_prefix("unavailable:missing-file:") {
        return format!("Nightshift file missing: {f}");
    }
    format!("Resume the shift yourself, or configure permissions directly in the host and set recovery.launchScope to host-default in {rules}")
}

/// Whether unattended recovery is stuck on a scope Nightshift can never restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    /// Recovery can proceed; an earlier stuck record was cleared.
    Clear,
    /// Already recorded as stuck on this scope.
    Stuck,
    /// Newly stuck on this scope: the reason and one notice are written.
    NewlyStuck(String),
}

/// A scope that no change but the owner's own makes restorable.
#[must_use]
pub fn is_terminal(scope: &str) -> bool {
    scope == "unavailable:unrecorded" || scope.starts_with("unavailable:unsupported:")
}

/// Record, once, that revival and clock-out for `host` are stuck on a terminal scope, and clear
/// the record once the scope is restorable again.
#[must_use]
pub fn hold(site: &Site, host: &str) -> Hold {
    let scope = effective_scope(site, host);
    let prev = crate::shift::fence::reason_code(site);
    let reason = site.path("watch-reason");
    let detail = reason
        .as_ref()
        .and_then(|f| crate::system::fs::read_to_string(f).ok())
        .and_then(|t| {
            t.lines()
                .nth(1)
                .map(|l| l.trim_end_matches('\r').to_owned())
        })
        .unwrap_or_default();
    if is_terminal(&scope) {
        if prev == "recovery-stuck" && detail == scope {
            return Hold::Stuck;
        }
        if let Err(e) = crate::shift::shift_records::record_reason(site, "recovery-stuck", &scope) {
            eprintln!("nightshift: the watchman reason was not recorded: {e}");
        }
        let sentence = refusal(&scope).unwrap_or_default();
        crate::shift::watch::park(
            site,
            &format!(
                "unattended revival and watchman clock-out are stuck: {sentence}. {}",
                repair(site, &scope)
            ),
        );
        return Hold::NewlyStuck(scope);
    }
    if prev == "recovery-stuck" {
        if let Some(f) = reason {
            if let Err(e) = crate::system::fs::remove_file(&f) {
                eprintln!("nightshift: {} was not removed: {e}", f.display());
            }
        }
    }
    Hold::Clear
}
