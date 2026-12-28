//! The snags a filed shift leaves open, carried to the project's snag log.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::carry;
use nightshift_domain::carry::{Copied, Snag, SnagPlan};

use super::open_items::item_number_in;
use super::{
    append, plain_store, put_over, text_of, Carried, Ready, Shift, Unfiled, KEEPS_CHANGING,
};
use crate::filing::filing_links::{moving, place};
use crate::record::revise::{attempted, Attempt};
use crate::shift::shift_page::REVIEW_DISPOSITIONS;

impl Shift<'_> {
    pub(super) fn snag_log(&self) -> Option<PathBuf> {
        self.path("snag-log")
    }

    pub(super) fn carry_snags(&self, out: &mut Carried) {
        let Some(log) = self.snag_log() else { return };
        let gave_up = Unfiled::new(log.display().to_string(), KEEPS_CHANGING);
        match attempted(gave_up, || self.snags(&log)) {
            Ok(carried) => {
                out.lines.extend(carried.lines);
                out.failed.extend(carried.failed);
            }
            Err(e) => out.failed.push(e),
        }
    }

    /// Every open snag of the log carried onto the project's: the copies are brought up to date
    /// first, then all the references written at once.
    fn snags(&self, log: &Path) -> Result<Attempt<Carried>, Unfiled> {
        let text = text_of(Some(log))?;
        let gone = self.carried_before()?;
        let open = carry::open_snags(self.id, &text, REVIEW_DISPOSITIONS, &gone);
        let mut out = Carried::default();
        if text.is_empty() {
            return Ok(Attempt::Done(out));
        }
        let none = |open: Vec<Snag>, why: &str| {
            open.into_iter()
                .map(|s| Unfiled::new(format!("snag {}", s.title), why))
                .collect()
        };
        let Some(to) = self.site.path("project-snag-log") else {
            out.failed = none(open, "this layout keeps no project snag log");
            return Ok(Attempt::Done(out));
        };
        let project = plain_store(self.site, &to)
            .and_then(|()| text_of(Some(&to)).map_err(|e| e.to_string()));
        let project = match project {
            Ok(project) => project,
            Err(why) => {
                out.failed = none(open, &why);
                return Ok(Attempt::Done(out));
            }
        };
        let (here, there) = (log.parent().unwrap_or(log), to.parent().unwrap_or(&to));
        let shown = |words: &str| self.moving().relink(words, &place(here), &place(there));
        let back = moving(self.filed, self.live);
        let target = Self::link(there, &self.filed_at(log));
        let copies = carry::copied_snags(self.id, &project, &target, |words| {
            back.relink(words, &place(there), &place(here))
        });
        let plan = carry::settle_snags(&text, open, &copies, (REVIEW_DISPOSITIONS, &gone), shown);
        for copy in &plan.closed {
            out.lines.push(format!(
                "took the snag {} out of {}: it was closed in the shift's log after it was copied",
                nightshift_domain::inbox::key(&copy.text),
                self.site_name(&to)
            ));
        }
        let Some(ready) = self.copy_snags(plan, (log, &to), &project, shown) else {
            return Ok(Attempt::Again);
        };
        let mut lines = Vec::new();
        for Ready { snag, failed } in ready {
            if let Some(why) = failed {
                out.failed
                    .push(Unfiled::new(format!("snag {}", snag.title), why));
                continue;
            }
            let at = format!(
                "{}#{}",
                Self::link(&self.filed_at(here), &to),
                carry::anchor(&snag.identity)
            );
            let line = carry::reference(&snag.title, &at, "open", self.date);
            out.lines.push(format!(
                "carried the open snag {} to {}",
                snag.title,
                self.site_name(&to)
            ));
            lines.push((snag, line));
        }
        if !lines.is_empty() {
            let failed = |why| Unfiled::new(log.display().to_string(), why);
            if !put_over(log, &text, &carry::with_references(&text, &lines)).map_err(failed)? {
                return Ok(Attempt::Again);
            }
        }
        Ok(Attempt::Done(out))
    }

    /// Bring the project's log `to`, which read `project`, up to date with `plan`: each snag with
    /// why it is not there when it is not; `None` when the log changed meanwhile.
    fn copy_snags(
        &self,
        plan: SnagPlan,
        (log, to): (&Path, &Path),
        project: &str,
        shown: impl Fn(&str) -> String,
    ) -> Option<Vec<Ready>> {
        let there = to.parent().unwrap_or(to);
        let entry = |snag: &Snag| {
            let item = item_number_in(&snag.text);
            let from = self.from(there, log, item, &carry::anchor(&snag.identity));
            carry::carried_entry(&shown(&snag.text), &from)
        };
        let new = plan
            .open
            .iter()
            .any(|(_, step)| matches!(step, carry::Step::Add | carry::Step::Instead(_)));
        let mut written = if new { self.exposed(log, to) } else { Ok(()) };
        let mut changes: Vec<(Copied, Option<String>)> =
            plan.closed.into_iter().map(|copy| (copy, None)).collect();
        let mut adds = String::new();
        let mut ready = Vec::new();
        for (snag, step) in plan.open {
            let also = |copy: &Copied| {
                format!(
                    "{} already has \"{}\" from this shift",
                    self.site_name(to),
                    nightshift_domain::inbox::key(&copy.text)
                )
            };
            let failed = match step {
                carry::Step::There => None,
                carry::Step::Add => {
                    adds.push_str(&entry(&snag));
                    adds.push('\n');
                    None
                }
                carry::Step::Instead(copy) => {
                    changes.push((copy, Some(entry(&snag))));
                    None
                }
                carry::Step::Both(copy) => Some(format!(
                    "{}, and both were edited since it was copied; bring what matters into that copy and delete this one, then file the shift again",
                    also(&copy)
                )),
                carry::Step::Unsure(copy) => Some(format!(
                    "{}, which is no longer in the shift's log; if this is the same snag, or that one is settled, delete that copy, then file the shift again",
                    also(&copy)
                )),
            };
            ready.push(Ready { snag, failed });
        }
        if written.is_ok() && !changes.is_empty() {
            match put_over(to, project, &carry::with_copies(project, &changes)) {
                Ok(true) => {}
                Ok(false) => return None,
                Err(why) => written = Err(why),
            }
        }
        if written.is_ok() && !adds.is_empty() {
            written =
                append(to, &adds).map_err(|e| format!("{} was not written: {e}", to.display()));
        }
        let now = fs::read_to_string(to).unwrap_or_default();
        for one in ready.iter_mut().filter(|r| r.failed.is_none()) {
            if !carry::holds_snag(&now, &one.snag.identity) {
                one.failed =
                    Some(written.clone().err().unwrap_or_else(|| {
                        format!("{} does not read back as written", to.display())
                    }));
            }
        }
        Some(ready)
    }
}
