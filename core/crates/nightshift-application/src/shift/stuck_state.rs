//! Runtime state no agent or command can go on from: a record that is damaged, or a clock-out that
//! failed with nobody left to finish it. Reset clears it and keeps every record of the work.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::fence;
use crate::shift::lease;
use crate::system::process::{recorded, Alive};

/// The runtime files that hold text only Nightshift writes.
const RECORDS: [&str; 7] = [
    "session",
    "lease",
    "deadline",
    "ended",
    "session-end",
    "pulse",
    "stall",
];

/// Whether the shift's runtime state is damaged, so that only Reset takes it further.
#[must_use]
pub fn damaged(site: &Site) -> bool {
    unusable_record(site)
        || deadline_unread(site)
        || lease_unread(site)
        || hosts_differ(site)
        || clock_out_left(site)
}

/// Whether something that is not a plain file stands where a record belongs.
fn unusable_record(site: &Site) -> bool {
    RECORDS
        .iter()
        .filter_map(|key| site.path(key))
        .any(|p| p.is_named() && !is_plain_file(&p))
}

fn deadline_unread(site: &Site) -> bool {
    let Some(text) = site
        .path("deadline")
        .and_then(|p| fs::read_to_string(p).ok())
    else {
        return false;
    };
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit())
}

fn lease_unread(site: &Site) -> bool {
    site.path("lease").is_some_and(|p| p.is_there()) && lease::load(site).is_none()
}

/// Whether the lease and the recorded session name different hosts.
fn hosts_differ(site: &Site) -> bool {
    let session = crate::shift::shift_records::session_host(site);
    session != "none" && lease::load(site).is_some_and(|l| l.host != session)
}

/// Whether a clock-out failed under a recovery whose worker is gone, so nobody finishes it.
fn clock_out_left(site: &Site) -> bool {
    fence::reason_code(site) == "clock-out-failed"
        && lease::load(site).is_some_and(|l| {
            !l.nonce.is_empty() && (l.pid.is_empty() || recorded(&l.pid, &l.start) != Alive::Yes)
        })
}
