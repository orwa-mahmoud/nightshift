//! What only this computer and this moment can say of a shift: who works it, since when, and whether another clone has it.

use std::path::Path;

use nightshift_domain::leaving::Why;
use nightshift_domain::shift_records::ShiftState;
use nightshift_infra::process::Processes;
use nightshift_infra::shifts::Brought;
use nightshift_infra::site::Site;
use nightshift_infra::{active, agents, computer_use, gate_usage, shift_history, turn, usage};

use super::{Elsewhere, Role, Shift};
use crate::app::records::layout;

/// Says of each armed shift and agent whether the one that works it is gone, and of a shift what is
/// in hand and which subagents work besides its agents, as `ns status` tells it; and of a finished
/// shift which items lack their evidence.
pub(super) fn tell_now(project: &Path, shifts: &mut [Shift], processes: &Processes) {
    let mut asked = shifts
        .iter_mut()
        .filter(|s| s.archive.is_none())
        .filter(|s| s.state == ShiftState::Armed || (s.role == Role::Shift && s.is_ticked_off()))
        .peekable();
    if asked.peek().is_none() {
        return;
    }
    let site = match Site::open(project, None) {
        Ok(site) => site.asking(processes),
        Err(e) => {
            eprintln!(
                "ns ui: who works the shifts of {} could not be read: {e}",
                project.display()
            );
            return;
        }
    };
    for shift in asked {
        if let Role::Agent(_) = shift.role {
            let own = site.for_shift(&shift.live_name);
            shift.gone = agents::gone_why(&site, &shift.live_name);
            shift.idle_since = idle_since(&own, shift.gone.is_some());
            shift.count_in_hand(gate_usage::in_hand(&own));
            continue;
        }
        let own = site.for_shift(&shift.live_name);
        if shift.state != ShiftState::Armed {
            let lacking = shift_history::lacking_evidence(&own);
            shift.evidence_missing = lacking.into_iter().map(|item| item.label).collect();
            continue;
        }
        shift.gone = agents::coordinator_gone(&own).then_some(Why::Crashed);
        shift.in_hand = active::at_work(&own);
        shift.subagents = computer_use::untold_now(&own);
        if shift.subagents == 0 && !agent_works(&own, &shift.live_name) {
            shift.idle_since = idle_since(&own, shift.gone.is_some());
        }
        shift.count_in_hand(gate_usage::all_in_hand(&own));
    }
}

/// Whether an agent of the shift `name` is at work.
fn agent_works(site: &Site, name: &str) -> bool {
    agents::of(site, name).iter().any(|agent| {
        let own = site.for_shift(agent);
        own.is_live() && idle_since(&own, agents::gone_why(site, agent).is_some()).is_none()
    })
}

/// When the work of a run that is `gone` or paused stopped; `None` while it goes on.
pub(super) fn idle_since(site: &Site, gone: bool) -> Option<i64> {
    let left = gone.then(|| turn::last_work(site)).flatten();
    [left, usage::paused_since(site)]
        .into_iter()
        .flatten()
        .min()
}

/// Says of each live shift nobody works here whether another clone started it, and who did.
pub(super) fn tell_elsewhere(project: &Path, shifts: &mut [Shift]) {
    let mut asked = shifts
        .iter_mut()
        .filter(|s| s.archive.is_none() && s.role == Role::Shift)
        .filter(|s| s.state == ShiftState::NotArmed)
        .peekable();
    if asked.peek().is_none() {
        return;
    }
    let read = || {
        let site = Site::open(project, None).map_err(|e| e.to_string())?;
        let brought = Brought::to(&site)?;
        let table = layout().map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>((site, brought, table))
    };
    let (site, brought, table) = match read() {
        Ok(all) => all,
        Err(why) => {
            eprintln!(
                "ns ui: which shifts of {} another clone started could not be read: {why}",
                project.display()
            );
            return;
        }
    };
    for shift in asked.filter(|s| brought.has(&site, &s.live_name)) {
        // What it owes stays with whoever works it: raw evidence is never shared by itself.
        shift.evidence_missing.clear();
        shift.elsewhere = Some(Elsewhere {
            by: crate::app::history::started_by(&table, &shift.dir),
        });
    }
}
