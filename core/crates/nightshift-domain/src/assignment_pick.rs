//! Which place of a plan an agent takes when it is started on an item: the place its role names,
//! and for a Builder the item's own, a fallback's, or one of the shift's Builders, by the agent
//! the command starts.

use crate::assignment::Assignment;
use crate::assignment_places::{Place, Placed};
use crate::plan_records::HostSeat;
use crate::shift_records::AgentRole;

/// What a start asks for, and what is known beside the plan.
pub struct Asked<'a> {
    pub role: AgentRole,
    /// The item's id.
    pub item: &'a str,
    /// The agent the command names; `None` leaves it to the plan.
    pub seat: Option<&'a HostSeat>,
    /// What the same agent was started as before.
    pub before: Option<&'a Assignment>,
    /// How many of the shift's Builders are at work as the character this entry names.
    pub at_work: &'a dyn Fn(&Placed) -> u64,
    /// The agent a place runs on with nothing said by the command.
    pub seat_of: &'a dyn Fn(&Placed) -> Option<HostSeat>,
}

/// The character a place's narrowest line names.
#[must_use]
pub fn character_id(placed: &Placed) -> Option<&str> {
    let mut lines = placed.lines.iter().map(|(_, said)| said);
    lines
        .find(|said| said.character.is_some())
        .and_then(Assignment::character_id)
}

impl Asked<'_> {
    /// Whether `placed` runs on the agent asked for; with `whole`, on its model too.
    fn fits(&self, placed: &Placed, whole: bool) -> bool {
        let Some(asked) = self.seat else {
            return true;
        };
        (self.seat_of)(placed).is_some_and(|seat| {
            seat.host == asked.host
                && (!whole || asked.model.is_none() || seat.model == asked.model)
        })
    }

    /// One of the shift's Builders: the one this agent was before, else the first entry with a
    /// Builder still to start, else the first.
    fn any<'p>(&self, entries: &[&'p Placed], whole: bool) -> Option<&'p Placed> {
        let fit = || entries.iter().copied().filter(|p| self.fits(p, whole));
        let before = self
            .before
            .and_then(|b| fit().find(|p| character_id(p) == b.character_id()));
        let has_room = |p: &&Placed| matches!(p.place, Place::AnyBuilder { count, .. } if (self.at_work)(p) < count);
        before
            .or_else(|| fit().find(has_room))
            .or_else(|| fit().next())
    }

    /// The place among `placed` the agent takes; `None` when the plan names nobody for it.
    #[must_use]
    pub fn pick<'p>(&self, placed: &'p [Placed]) -> Option<&'p Placed> {
        let number = |n: u32| usize::try_from(n).ok();
        let of_item = || {
            placed
                .iter()
                .filter(|p| p.item.as_ref().and_then(|i| i.id.as_deref()) == Some(self.item))
        };
        let at = |place: Place| of_item().find(|p| p.place == place);
        match self.role {
            AgentRole::Review(_) => return at(Place::Reviewer),
            AgentRole::Candidate(n) => return at(Place::Candidate(number(n)?)),
            AgentRole::Judge(n) => return at(Place::Judge(number(n)?)),
            AgentRole::Builder => {}
        }
        let own = at(Place::Builder);
        let takes: Vec<&Placed> = own
            .into_iter()
            .chain(of_item().filter(|p| matches!(p.place, Place::Fallback(_))))
            .collect();
        let pool: Vec<&Placed> = if own.is_some() {
            Vec::new()
        } else {
            placed
                .iter()
                .filter(|p| matches!(p.place, Place::AnyBuilder { .. }))
                .collect()
        };
        let one = |whole| {
            let of_the_item = takes.iter().copied().find(|p| self.fits(p, whole));
            if self.seat.is_none() && own.is_none() {
                // A fallback takes over; it never builds an item first.
                return self.any(&pool, whole);
            }
            of_the_item.or_else(|| self.any(&pool, whole))
        };
        one(true).or_else(|| one(false)).or(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assignment_places;
    use crate::worker_choice::name_ok;

    const LIST: &str = r#"# Punch List — Tides

## Shift

- Builders: at most 3 at once: 2 × claude as "Lin" (l1l1); 1 × claude as "Bo" (b2b2); codex

## Items

- [ ] **1. One.** <!-- id: aa11 -->
  - Builder: claude model opus as "Ada" (k3x9)
  - Review: codex as "Rae" (r1r1)
  - Fallback: claude model sonnet; codex as "Bo" (b2b2)
- [ ] **2. Two.** <!-- id: bb22 -->
"#;

    fn picked(item: &str, role: AgentRole, seat: &str, before: &str, busy: u64) -> String {
        let any = |_: &str| true;
        let read = |s: &str| Assignment::read(s, &any, &name_ok).ok();
        let (placed, misread) =
            assignment_places::of(&crate::plan_records::plan("", LIST, None), &any, &name_ok);
        assert_eq!(misread, []);
        let seat = read(seat).and_then(|a| a.seat);
        let before = read(before);
        let asked = Asked {
            role,
            item,
            seat: seat.as_ref(),
            before: before.as_ref(),
            at_work: &|_| busy,
            seat_of: &|p| p.lines.iter().find_map(|(_, a)| a.seat.clone()),
        };
        asked
            .pick(&placed)
            .map_or_default(|p| format!("{:?} {}", p.place, character_id(p).unwrap_or("-")))
    }

    #[test]
    fn a_builder_is_the_items_own_until_the_command_names_its_fallback() {
        let pick = |seat| picked("aa11", AgentRole::Builder, seat, "", 0);
        assert_eq!(pick(""), "Builder k3x9");
        assert_eq!(pick("claude"), "Builder k3x9");
        assert_eq!(pick("claude model sonnet"), "Fallback(1) k3x9");
        assert_eq!(pick("codex"), "Fallback(2) b2b2");
        // Another model on the same agent, or an agent the item does not name, is its Builder still.
        assert_eq!(pick("claude model haiku"), "Builder k3x9");
        assert_eq!(pick("cursor"), "Builder k3x9");
        assert_eq!(
            picked("aa11", AgentRole::Review(2), "claude", "", 0),
            "Reviewer r1r1"
        );
        assert_eq!(picked("aa11", AgentRole::Judge(1), "", "", 0), "");
    }

    #[test]
    fn an_item_that_names_nobody_goes_to_a_builder_of_the_shift_and_stays_with_it() {
        let lin = "AnyBuilder { entry: 1, count: 2 } l1l1";
        let bo = "AnyBuilder { entry: 2, count: 1 } b2b2";
        let pick = |seat, before, busy| picked("bb22", AgentRole::Builder, seat, before, busy);
        assert_eq!(pick("claude", "", 0), lin);
        assert_eq!(pick("", "", 0), lin);
        assert_eq!(pick("claude", "as \"Bo\" (b2b2)", 0), bo);
        assert_eq!(pick("claude", "", 5), lin, "all taken: the first");
        assert_eq!(pick("codex", "", 0), "AnyBuilder { entry: 3, count: 1 } -");
        assert_eq!(pick("cursor", "", 0), "");
    }
}
