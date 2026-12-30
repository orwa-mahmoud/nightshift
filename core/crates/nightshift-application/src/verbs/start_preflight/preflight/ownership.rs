//! One shift, one agent: a live session, a live lease holder or a recovering watchman refuse.

use super::{
    control, count_boxes, exists_or_link, fence, lease, recorded, shift_records, state_dir, Alive,
    Fence, Main, Occupant, Verdicts,
};
use crate::system::fs::OnDisk as _;

impl Main<'_> {
    /// One shift, one agent: a live session, a live lease holder or a recovering watchman refuse.
    pub(super) fn ownership(&self, v: &mut Verdicts) -> Result<bool, u8> {
        let site = &self.site;
        let lease_file = site.path("lease").unwrap_or_default();
        let lease = lease::load(site);
        let lease_valid = lease.is_some();
        if exists_or_link(&lease_file) && !lease_valid {
            v.refuse("lease malformed - ownership cannot be proven, so this is unowned state");
            v.repair("issue STOP, then run ns stop-shift in a terminal and start again; never edit or delete .shift-lease by hand");
            v.repair("if the lease is still unowned after that, run Reset (\"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns\" reset-shift), which clears a lease no live process holds - a refusal there is not permission to delete the lease directly");
        }
        let paused = fence::site_paused(site);
        let holder = fence::holder(site);
        if !paused && crate::host::ownership::session_present(site) {
            self.live_session(v, holder.as_ref());
        }
        if let Some((l, by)) = lease
            .as_ref()
            .filter(|l| !paused && fence::lease_pid_live(l))
            .zip(holder.as_ref())
        {
            v.refuse(&format!(
                "lease {}, at generation {} of its lease",
                by.works("this shift"),
                l.generation
            ));
            v.repair(&by.gives_way(site));
        }
        if let Some(by @ Occupant::Seen { .. }) = holder.filter(|_| site.is_live()) {
            v.refuse(&format!("session {}", by.works("this shift")));
            v.repair(&by.gives_way(site));
        }
        if fence::reason_code(site) == "clock-out-failed"
            && lease.as_ref().is_some_and(|l| l.nonce.is_empty())
        {
            v.warn("lease terminal clock-out failed without releasing the shift - reopen the recorded conversation rather than resetting the lease");
        }
        self.recovering_watchman(v);
        if v.refused {
            return Err(1);
        }
        Ok(lease_valid)
    }

    /// Refuses while the recorded session's process is alive and `holder` is at work in it, or while
    /// it cannot be classified.
    pub(super) fn live_session(&self, v: &mut Verdicts, holder: Option<&Occupant>) {
        let site = &self.site;
        let pid: String = shift_records::session_line(site, 3)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let start = shift_records::session_line(site, 4);
        let alive = nightshift_domain::words::is_digits(&pid).then(|| recorded(&pid, &start));
        match (alive, holder) {
            (Some(Alive::Yes), Some(by)) => {
                v.refuse(&format!("session {}", by.works("this punch list")));
                v.repair(&by.gives_way(site));
            }
            (Some(Alive::Unknown | Alive::Invalid), _) => {
                v.refuse(&format!("session process-evidence-unavailable - process {pid}, which kill -0 cannot classify, is not a dead session"));
                v.repair(&format!(
                    "run Start from a shell that can see that process, or clear the session it left with {}",
                    fence::shift_command(site, "reset-shift")
                ));
            }
            _ => {}
        }
    }

    /// Refuses while a live watchman recovers this armed shift with items still open.
    pub(super) fn recovering_watchman(&self, v: &mut Verdicts) {
        let site = &self.site;
        let open = site
            .path("punch-list")
            .filter(|p| state_dir::is_plain_file(p))
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .map_or(0, |t| count_boxes(&t, ' '));
        let watchman_live = site
            .path("watchman")
            .and_then(|p| control::pidfile(&p))
            .is_some_and(|[pid, start, _, _]| {
                !pid.is_empty()
                    && pid.bytes().all(|b| b.is_ascii_digit())
                    && recorded(&pid, &start) == Alive::Yes
            });
        let armed = site.path("armed").is_some_and(|a| a.holds_file());
        // One that finds its conversation closed stands down by itself, and is stopped here.
        let closed = site
            .path("session-end")
            .is_some_and(|f| state_dir::is_plain_file(&f))
            && fence::holder(site).is_none();
        if watchman_live && armed && open > 0 && !closed {
            v.refuse("watchman a live watchman is recovering this shift, including between recovery attempts");
            v.repair(&format!(
                "leave the shift to it, or pause the shift with {} and start again; never kill that watchman as stale",
                fence::shift_command(site, "stop-shift")
            ));
            v.repair(&format!(
                "if you cannot run that, write the marker yourself with: touch \"{}\" - the watchman then stands down at its next Stop event",
                site.path("stop").unwrap_or_default().display()
            ));
        }
    }

    /// The cross-host handoff: a prior worker must be fenced before this one takes over.
    pub(super) fn handoff(&self, v: &mut Verdicts, lease_valid: bool) -> Result<(), u8> {
        if lease_valid {
            match fence::check(&self.site) {
                Fence::Proceed => v.ok(
                    "fence takeover allowed - the prior worker is fenced and no duplicate is live",
                ),
                Fence::Refuse => match fence::holder(&self.site) {
                    Some(by) => {
                        v.refuse(&format!(
                            "fence the on-disk fence does not permit takeover: {}",
                            by.works("this shift")
                        ));
                        v.repair(&by.gives_way(&self.site));
                    }
                    None => v.ok(
                        "fence takeover allowed - the conversation that had the shift is open, and no turn of it goes on",
                    ),
                },
                Fence::Unavailable => {
                    v.refuse("fence the on-disk fence is missing or unreadable");
                    v.repair(&format!(
                        "clear it with {}, then start again",
                        fence::shift_command(&self.site, "reset-shift")
                    ));
                }
            }
        } else {
            v.ok("fence no prior worker to fence");
        }
        if v.refused {
            return Err(1);
        }
        Ok(())
    }
}
