//! The verdict on how big the conversation Start runs in has grown, with the fresh session Start
//! offers for the shift in hand.

use crate::crew::cast;
use crate::shift::shift_records;
use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_places::{Misread, Place};

use super::{count_boxes, Main, Verdicts};
use crate::casting::Casting;
use crate::verbs::fresh_session::{ChosenAgent, ChosenBy, Measured};
use crate::verbs::start_shift::goes_on_with;

impl Main<'_> {
    /// One line on the conversation's size, when its host's record gives one and nothing refused:
    /// above the owner's threshold, it tells Start what to offer before anything else, or that no item
    /// is open to start yet. The size is kept for the morning page of the shift Start is about to make
    /// ready.
    pub(super) fn conversation_size(&self, v: &Verdicts) {
        if v.refused {
            return;
        }
        let Some(measured) = Measured::read(&self.o.host, &self.site.for_start("")) else {
            return;
        };
        let readies_a_shift =
            !self.o.dry_run && !self.keep_finished && self.site.selected_shift().is_some();
        if readies_a_shift {
            if let Err(e) = measured.keep_at_start(&self.site) {
                eprintln!(
                    "start-preflight: the conversation's size was not kept for the morning page: {e}"
                );
            }
        }
        if !measured.is_above() {
            v.ok(&measured.within());
            return;
        }
        let has_open_item = self
            .punch_text()
            .is_some_and(|text| count_boxes(&text, ' ') > 0);
        if !has_open_item {
            v.ok(&measured.above_with_nothing_open());
            return;
        }
        let works_in = self
            .target
            .as_deref()
            .unwrap_or_else(|| self.site.workspace());
        let agent = self.goes_on_agent();
        v.ok(&measured
            .offer(&[self.site.for_start("")], agent.as_ref(), works_in)
            .map_or_else(|none| none.to_string(), |offer| offer.to_string()));
    }

    /// The agent `start-shift` goes on with when Start passes it no `--host`, `--model` or `--effort`:
    /// the one the shift's Main line names, else the one its record names, on the conversation's host.
    /// The reset has cleared the last session by then, so the record is the last background worker's,
    /// though a conversation on another host may have held the shift since; a dry run resets nothing,
    /// and reads that host. `None` leaves the agent to the conversation: neither is there, the line
    /// names no agent or cannot be read, or the record names no model and no effort, or another host,
    /// whose shift Start goes on with here.
    fn goes_on_agent(&self) -> Option<ChosenAgent> {
        let text = crate::shift::punch_file::read(&self.site.path("punch-list")?).ok()?;
        let (placed, misread) = cast::places_in(&self.site, &text);
        if misread.iter().any(Misread::is_coordinators) {
            return None;
        }
        let ran = shift_records::coordinator_seat(&self.site);
        let has_line = placed
            .iter()
            .any(|p| p.place == Place::Coordinator && !p.lines.is_empty());
        if !has_line {
            let ran_here = ran.filter(|seat| seat.host == self.o.host)?;
            return ChosenAgent::on(ran_here, ChosenBy::Record, &self.o.host);
        }
        let casting = Casting::of(&self.site).ok()?;
        let said = casting.coordinator(&placed, None).ok()?.assignment();
        let seat = goes_on_with(Some(said.seat.clone()?), ran);
        Some(ChosenAgent {
            by: ChosenBy::MainLine,
            said: Assignment { seat, ..said },
        })
    }
}
