//! A shift's helper runs: which helpers belong to it, and which are working now.

use nightshift_domain::layout::runs;

use crate::hosts;
use crate::lease;
use crate::process::{pid_alive, recorded, Alive};
use crate::records;
use crate::site::Site;

/// The helper runs whose record names `parent`.
#[must_use]
pub fn of(site: &Site, parent: &str) -> Vec<String> {
    runs(site.state())
        .into_iter()
        .filter(|r| site.layout().helper_field(r, "parent").as_deref() == Some(parent))
        .collect()
}

/// The last `field=` value of a helper's worker-result record.
#[must_use]
pub fn worker_result(site: &Site, helper: &str, field: &str) -> Option<String> {
    let file = site.for_run(helper).path("worker-result")?;
    let text = std::fs::read_to_string(file).ok()?;
    let prefix = format!("{field}=");
    text.lines()
        .filter_map(|l| l.strip_prefix(&prefix))
        .next_back()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// Whether a helper is working: its run has not ended and the worker its lease names is alive,
/// or, for a custom worker with no lease, its recorded process is.
#[must_use]
pub fn running(site: &Site, helper: &str) -> bool {
    let run = site.for_run(helper);
    if run.path("ended").is_some_and(|e| e.is_file()) {
        return false;
    }
    if let Some(lease) = lease::load(&run) {
        if !lease.pid.is_empty() && recorded(&lease.pid, &lease.start) == Alive::Yes {
            return true;
        }
    }
    let pid = worker_result(site, helper, "pid").unwrap_or_default();
    let host = worker_result(site, helper, "host").unwrap_or_default();
    !pid.is_empty() && !hosts::known(&host) && pid_alive(&pid) == Alive::Yes
}

/// The items helpers of `run` are working now.
#[must_use]
pub fn held_items(site: &Site, run: &str) -> Vec<String> {
    if run.is_empty() {
        return Vec::new();
    }
    of(site, run)
        .iter()
        .filter(|h| running(site, h))
        .filter_map(|h| site.layout().helper_field(h, "item"))
        .collect()
}

/// A run record's `field=` value; kept here so helper callers read records one way.
#[must_use]
pub fn record_field(path: &std::path::Path, field: &str) -> Option<String> {
    records::field(path, field)
}
