//! Whether the owner is asked by phone for a significant decision, and how long the shift waits.

use crate::site::Site;

/// Whether the owner asks for decisions by phone: the session override, else the rules.
#[must_use]
pub fn enabled(site: &Site) -> bool {
    match std::env::var("NIGHTSHIFT_ASK_OWNER").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    site.path("rules").is_some_and(|r| r.is_file())
        && crate::rules_loader::load(
            site,
            crate::rules_loader::Strictness::Lenient,
            &crate::decisions::ParkNotice,
        )
        .ok()
        .and_then(|r| r.get_in("askOwner", "enabled"))
        .as_deref()
            == Some("true")
}

/// Whole minutes the shift waits for a reply, at least one.
#[must_use]
pub fn wait(site: &Site) -> u64 {
    let minutes = |t: &str| {
        (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse::<u64>().ok())
            .flatten()
            .filter(|m| *m > 0)
    };
    if let Some(m) = std::env::var("NIGHTSHIFT_ASK_OWNER_WAIT")
        .ok()
        .as_deref()
        .and_then(minutes)
    {
        return m;
    }
    site.path("rules")
        .filter(|r| r.is_file())
        .and_then(|_| {
            crate::rules_loader::load(
                site,
                crate::rules_loader::Strictness::Lenient,
                &crate::decisions::ParkNotice,
            )
            .ok()
        })
        .and_then(|r| r.get_in("askOwner", "waitMinutes"))
        .as_deref()
        .and_then(minutes)
        .unwrap_or(10)
}
