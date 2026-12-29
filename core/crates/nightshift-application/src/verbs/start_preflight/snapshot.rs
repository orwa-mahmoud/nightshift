//! The snapshot phase: right before arming, a plain Start records tonight's policy, so the gate
//! holds the shift to the contract and items it starts with. A composed shift keeps its own.

use crate::project::site::Site;
use crate::receipt::file_map;
use crate::rules::policy_write;
use crate::rules::verdicts::Verdicts;
use crate::shift::list_history;
use crate::system::fs::OnDisk as _;
use nightshift_domain::punch::count_boxes;

use super::Opts;

/// The shift's first commit for the file map, and the list as it starts, recorded.
fn record_start(site: &Site, v: &mut Verdicts) {
    super::characters::keep(site, v);
    if let Err(e) = file_map::start(site) {
        eprintln!("start-preflight: the file map's first commit was not recorded: {e}");
    }
    if let Err(why) = list_history::note(site) {
        eprintln!("start-preflight: the punch list was not noted: {why}");
    }
}

/// Run the phase. Returns the exit status.
pub fn run(site: &Site, o: &Opts, v: &mut Verdicts) -> u8 {
    let policy = site.path("shift-policy").unwrap_or_default();
    if policy.is_named() {
        v.ok("snapshot composed - this shift keeps the policy it was composed with");
        if !o.dry_run {
            freeze_settings(site, v);
            record_start(site, v);
        }
        return 0;
    }
    let open = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .map_or(0, |t| count_boxes(&t, ' '));
    if open == 0 {
        v.warn("snapshot none recorded - the punch list has no open item to hold a shift to");
        return 0;
    }
    if o.dry_run {
        v.ok("snapshot dry-run - nothing recorded");
        return 0;
    }
    match policy_write::start_snapshot(site) {
        Ok(id) => {
            v.ok(&format!("snapshot start-defaults recorded for shift {id}"));
            freeze_settings(site, v);
            record_start(site, v);
        }
        Err(_) => v.warn("snapshot none recorded - the gate cannot hold this shift to the list it armed with; Start again, or compose it through Hunt"),
    }
    0
}

/// Copy every setting in force into the shift, once, on the first start.
fn freeze_settings(site: &Site, v: &mut Verdicts) {
    if let Err(why) = crate::rules::freeze::write_at_start(site) {
        v.warn(&format!(
            "settings in force none recorded - {why}; Start again"
        ));
    }
}
