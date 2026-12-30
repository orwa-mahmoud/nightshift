//! What only this computer and this moment can say of a shift: who works it, and since when.

use std::collections::BTreeMap;
use std::path::Path;

use crate::crew::agents;
use crate::host::turn;
use crate::host::usage;
use crate::project::site::Site;
use crate::receipt::computer_use;
use crate::shift::active;
use crate::shift::gate_usage;
use crate::shift::leaving;
use crate::shift::shift_history;
use crate::system::process::Processes;
use nightshift_domain::leaving::Why;
use nightshift_domain::shift_records::ShiftState;

use super::{Role, Shift};

/// Says of each armed shift and agent whether the one that works it is gone, and of a shift what is
/// in hand and which subagents work besides its agents, as `ns status` tells it; of one told to stop,
/// who still works on it; and of a finished shift which items lack their evidence.
pub(super) fn tell_now(project: &Path, shifts: &mut [Shift], processes: &Processes) {
    let ids: BTreeMap<String, String> = shifts
        .iter()
        .filter(|s| s.archive.is_none())
        .map(|s| (s.live_name.clone(), s.id.clone()))
        .collect();
    let mut asked = shifts
        .iter_mut()
        .filter(|s| s.archive.is_none())
        .filter(|s| s.state != ShiftState::NotArmed || (s.role == Role::Shift && s.is_ticked_off()))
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
        tell_one(&site, shift, &ids);
    }
}

/// Says it of one `shift`; `ids` names each live shift and agent by its folder.
fn tell_one(site: &Site, shift: &mut Shift, ids: &BTreeMap<String, String>) {
    let own = site.for_shift(&shift.live_name);
    let is_armed = shift.state == ShiftState::Armed;
    if !is_armed {
        shift.stopping = leaving::staying(&own);
        for one in &mut shift.stopping {
            one.agent = one
                .agent
                .take()
                .map(|name| ids.get(&name).cloned().unwrap_or(name));
        }
    }
    match (is_armed, matches!(shift.role, Role::Agent(_))) {
        (true, true) => {
            shift.gone = agents::gone_why(site, &shift.live_name);
            shift.idle_since = idle_since(&own, shift.gone.is_some());
            shift.count_in_hand(gate_usage::in_hand(&own), None);
        }
        (true, false) => tell_coordinator(&own, shift),
        (false, false) if shift.is_ticked_off() => {
            let lacking = shift_history::lacking_evidence(&own);
            shift.evidence_missing = lacking.into_iter().map(|item| item.label).collect();
        }
        (false, _) => {}
    }
}

/// Says of the armed `shift`, whose site is `own`, how its Coordinator stands.
fn tell_coordinator(own: &Site, shift: &mut Shift) {
    shift.gone = agents::coordinator_gone(own).then_some(Why::Crashed);
    shift.in_hand = active::at_work(own);
    let beside = computer_use::beside_coordinator(own);
    shift.subagents = beside.untold();
    if !beside.any_helper() && !agent_works(own, &shift.live_name) {
        shift.idle_since = idle_since(own, shift.gone.is_some());
    }
    shift.count_in_hand(gate_usage::in_hand(own), gate_usage::agents_in_hand(own));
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
