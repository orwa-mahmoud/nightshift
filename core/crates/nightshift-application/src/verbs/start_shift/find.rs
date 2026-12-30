//! Where Start finds what it was asked for: a plan that waits, or the live shift it already became.

use crate::system::fs;

use crate::planning::plans;
use crate::planning::plans::Waiting;
use crate::project::folder_move;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::shift_history;
use nightshift_domain::fits;
use nightshift_domain::normal_form::composed;
use nightshift_domain::punch::shift_name;

use super::moving::move_lock;
use super::{ok, Opts};

/// Where Start finds the plan it was asked for.
pub(super) enum Located {
    /// Waiting in its own folder under `plans/`.
    Waiting(Waiting),
    /// Already moved into this live shift, by an earlier Start of this clone.
    Started(String),
}

/// Finish or roll back any move an earlier Start left part way, so every plan is in one place. A
/// journal is only settled under the site lock: until then its move may still be under way.
fn recover_moves(site: &Site) -> Result<(), u8> {
    let Some(journals) = site.path("moves") else {
        return Ok(());
    };
    if fs::read_dir(&journals).map_or(true, |mut e| e.next().is_none()) {
        return Ok(());
    }
    let _held = move_lock(site)?;
    match folder_move::recover(&journals) {
        Ok(done) => {
            for r in done {
                match r {
                    folder_move::Recovered::Finished(to) => {
                        ok(&format!(
                            "move finished the interrupted move into {}",
                            to.display()
                        ));
                    }
                    folder_move::Recovered::RolledBack(from) => ok(&format!(
                        "move rolled back the interrupted move; the plan stays at {}",
                        from.display()
                    )),
                    folder_move::Recovered::Conflict { from, to } => {
                        return Err(crate::verbs::refuse(
                            &format!(
                                "move an interrupted move left two different copies: {} and {}",
                                from.display(),
                                to.display()
                            ),
                            Some("compare them, keep the one to start and move the other aside, then run this again"),
                        ));
                    }
                }
            }
            Ok(())
        }
        Err(e) => Err(crate::verbs::refuse(
            &format!("move an interrupted move could not be settled: {e}"),
            Some(&crate::verbs::write_again(site)),
        )),
    }
}

/// The plan `o.plan` names: waiting in `plans/`, else the live shift it already became, found by
/// its identity, or by its name when only one live shift has it.
fn locate(site: &Site, o: &Opts) -> Result<Located, u8> {
    recover_moves(site)?;
    if let Some(w) = plans::find(site, &o.plan) {
        return Ok(Located::Waiting(w));
    }
    if let Some(shift) = plans::started(site, &o.plan) {
        return Ok(Located::Started(shift));
    }
    match live_copies(site, &o.plan).as_slice() {
        [] => Err(crate::verbs::refuse(
            &format!("plan {}", plans::no_plan(site, &o.plan)),
            Some("name one of them, or write one in the plan room"),
        )),
        [only] => Ok(Located::Started(only.clone())),
        // A title is no identity: which of them goes on is for the owner to say.
        several => Err(crate::verbs::refuse(
            &format!(
                "plan {} names several live shifts: {}",
                o.plan,
                several.join(", ")
            ),
            Some("name the one to go on with: ns start-shift --shift NAME"),
        )),
    }
}

/// The live shifts started from the plan `name`, else those that may be: those with
/// work left, else the finished ones.
pub(super) fn live_copies(site: &Site, name: &str) -> Vec<String> {
    let (mut started, mut maybe) = (Vec::new(), Vec::new());
    for r in nightshift_domain::layout::shifts(site.state()) {
        // An agent works from the list of its shift and keeps none of its own.
        if site.layout().agent_field(&r, "parent").is_some() {
            continue;
        }
        let list = site.for_shift(&r).path("punch-list");
        let Some(f) = list.filter(|f| is_plain_file(f)) else {
            continue;
        };
        let title = shift_name(&crate::shift::punch_file::read(&f).unwrap_or_default());
        match plans::was(site, &r, &title, name) {
            Some(plans::Was::ThatPlan) => started.push(r),
            Some(plans::Was::MaybeThatPlan) => maybe.push(r),
            None => {}
        }
    }
    let found = if started.is_empty() { maybe } else { started };
    let (left, done): (Vec<String>, Vec<String>) = found
        .into_iter()
        .partition(|r| !shift_history::done(&site.for_shift(r)));
    if left.is_empty() {
        done
    } else {
        left
    }
}

/// The live shift in the folder `name`, as the disk writes it.
pub(super) fn live_shift(site: &Site, name: &str) -> Option<String> {
    nightshift_domain::layout::shifts(site.state())
        .into_iter()
        .find(|s| composed(s) == composed(name))
}

/// The live shift `--shift` names.
fn named(site: &Site, o: &Opts) -> Result<Located, u8> {
    recover_moves(site)?;
    let is_shift = |s: &String| site.layout().agent_field(s, "parent").is_none();
    if let Some(shift) = live_shift(site, &o.shift).filter(is_shift) {
        return Ok(Located::Started(shift));
    }
    let live = nightshift_domain::layout::shifts(site.state());
    Err(crate::verbs::refuse(
        &format!(
            "shift {}",
            fits::LIVE_SHIFT.refusal(&o.shift, live.into_iter().filter(is_shift))
        ),
        Some("name one of them with --shift, or a waiting plan with --plan"),
    ))
}

/// A finished shift is done: nothing starts it again, and its plan worked afresh is another shift.
pub(super) fn not_finished(site: &Site, shift: &str) -> Result<(), u8> {
    if !shift_history::done(&site.for_shift(shift)) {
        return Ok(());
    }
    Err(crate::verbs::refuse(
        &format!("shift {shift} is finished, every item of it done"),
        Some("to do the work again, write a plan for it: it starts as a shift of its own. File this one with Archive"),
    ))
}

/// The plan or the shift the command names.
pub(super) fn find(site: &Site, o: &Opts) -> Result<Located, u8> {
    if o.shift.is_empty() {
        locate(site, o)
    } else {
        named(site, o)
    }
}
