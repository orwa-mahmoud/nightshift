//! Whether an unattended revival could happen at all: the launch scope the owner chose for
//! recovery, and the scope a revival would actually start a session at.

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::resolve::builtin;
use serde_json::Value;

use crate::decisions::ParkNotice;
use crate::rules_loader::{json_text, load, Strictness};
use crate::site::Site;
use crate::{hosts, policy_view};

/// The owner's recovery launch scope, read from the rules on every call: the session override,
/// the rules' value, the built-in when the rules say nothing, or `inherit-recorded-scope` when
/// the value is not one Nightshift knows or the rules cannot be read.
#[must_use]
pub fn launch_scope(site: &Site) -> String {
    let value = if let Some(v) = std::env::var("NIGHTSHIFT_LAUNCH_SCOPE")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(v)
    } else if site.path("rules").is_some_and(|r| r.is_file()) {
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
    match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(_) => {}
        ShiftPolicy::Absent => return "unavailable:unrecorded".to_owned(),
        ShiftPolicy::Malformed(_) => return "unavailable:unreadable".to_owned(),
    }
    let recorded = launch_field(site, "launchScope");
    let provenance = launch_field(site, "launchProvenance");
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
    Some(match scope {
        "unavailable:host-grant" => "host-grant is no longer supported; configure permissions directly in the host and choose host-default for recovery".to_owned(),
        "unavailable:unrecorded" => "the host named no scope for the session this shift was started in, so there is nothing to inherit and no way to show a revival would be no broader".to_owned(),
        "unavailable:unreadable" => "the policy that records the launch scope cannot be read, so what this shift was started under is unknown".to_owned(),
        s => {
            if let Some(f) = s.strip_prefix("unavailable:missing-file:") {
                format!("Nightshift file missing: {f}")
            } else {
                let r = s.strip_prefix("unavailable:unsupported:")?;
                format!(
                    "the shift was started under '{r}', which Nightshift does not restore automatically"
                )
            }
        }
    })
}
