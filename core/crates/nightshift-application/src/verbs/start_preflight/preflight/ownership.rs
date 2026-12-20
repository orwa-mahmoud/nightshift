//! One shift, one agent: a live session, a live lease holder or a recovering watchman refuse.

use super::{
    control, count_boxes, exists_or_link, fence, fs, lease, recorded, shift_records, state_dir,
    Alive, Fence, Main, Occupant, Verdicts,
};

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
        if !paused && shift_records::session_present(site) {
            self.live_session(v);
        }
        if let Some(l) = lease
            .as_ref()
            .filter(|l| !paused && fence::lease_pid_live(l))
        {
            v.refuse(&format!(
                "lease a live process holds generation {} of this shift",
                l.generation
            ));
            v.repair("wait for that worker to exit, or pause the shift with ns stop-shift");
            v.repair(
                "if that shift is already stopped, clear the leftover session with ns reset-shift",
            );
        }
        if let Some(Occupant::Seen { host, at }) = fence::occupant(site) {
            v.refuse(&format!(
                "session a conversation on {host} works this shift, last seen at {}",
                nightshift_infra::deadline::spoken(at)
            ));
            v.repair("go on in that conversation, or pause the shift with ns stop-shift and let its turn end, then start again");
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

    /// Refuses while the recorded session's process is alive, or cannot be classified.
    pub(super) fn live_session(&self, v: &mut Verdicts) {
        let site = &self.site;
        let pid: String = shift_records::session_line(site, 3)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let start = shift_records::session_line(site, 4);
        let host = shift_records::session_host(site);
        let alive = (!pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
            .then(|| recorded(&pid, &start));
        match alive {
            Some(Alive::Yes) => {
                v.refuse(&format!(
                    "session an agent is already working this punch list on {host}"
                ));
                v.repair("ask Nightshift for status, or pause it with ns stop-shift before starting a second shift");
            }
            Some(Alive::Unknown | Alive::Invalid) => {
                v.refuse("session process-evidence-unavailable - a pid that kill -0 cannot classify is not a dead session");
                v.repair("run Start from a shell that can see the recorded process, or pause the shift with ns stop-shift");
            }
            _ => return,
        }
        v.repair(
            "if that shift is already stopped, clear the leftover session with ns reset-shift",
        );
    }

    /// Refuses while a live watchman recovers this armed shift with items still open.
    pub(super) fn recovering_watchman(&self, v: &mut Verdicts) {
        let site = &self.site;
        let open = site
            .path("punch-list")
            .filter(|p| state_dir::is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(0, |t| count_boxes(&t, ' '));
        let watchman_live = site
            .path("watchman")
            .and_then(|p| control::pidfile(&p))
            .is_some_and(|[pid, start, _, _]| {
                !pid.is_empty()
                    && pid.bytes().all(|b| b.is_ascii_digit())
                    && recorded(&pid, &start) == Alive::Yes
            });
        let armed = site.path("armed").is_some_and(|a| a.is_file());
        if watchman_live && armed && open > 0 {
            v.refuse("watchman a live watchman is recovering this shift, including between recovery attempts");
            v.repair("ask Nightshift for status, or pause it with ns stop-shift; never kill that watchman as stale");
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
                Fence::Refuse => {
                    v.refuse("fence the on-disk fence does not permit takeover");
                    if let Some(Occupant::Worker(pid) | Occupant::Conversation(pid)) =
                        fence::occupant(&self.site)
                    {
                        v.repair(&format!(
                            "let process {pid} end its turn: it still works this shift"
                        ));
                    }
                    v.repair("pause the shift with ns stop-shift, then start again");
                }
                Fence::Unavailable => {
                    v.refuse("fence the on-disk fence is missing or unreadable");
                    v.repair("pause the shift with ns stop-shift, then start again");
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
