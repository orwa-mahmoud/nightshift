//! Which character each agent of a shift acts as, as its punch list names it: the character's id and
//! the name it had when it was chosen, for whoever shows the shift. Nothing else of a character is
//! in a punch list.

use crate::assignment::{Assignment, Chosen};
use crate::assignment_places::{self, Place, Placed};
use crate::plan_records;
use crate::punch::ItemState;
use crate::shift_records::AgentRole;
use crate::worker_choice::name_ok;

/// A character as a line names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterName {
    pub id: String,
    pub name: String,
}

/// What opens the shift log's line about who the Coordinator acts as, from then on.
pub const COORDINATOR_WORKS: &str = "the Coordinator works ";

/// What line `message` of the shift log says the Coordinator works as; `None` for any other line.
pub(crate) fn coordinator(message: &str) -> Option<Assignment> {
    let said = message.strip_prefix(COORDINATOR_WORKS)?;
    Assignment::read(said, &|_| true, &|_| true).ok()
}

/// What the lines of a punch list say about the agents of every item, those already closed too.
pub struct Named(Vec<Placed>);

/// The agent a place runs on, as its narrowest line that names one says.
fn host(placed: &Placed) -> Option<&str> {
    let mut seats = placed.lines.iter().filter_map(|(_, a)| a.seat.as_ref());
    seats.next().map(|seat| seat.host.as_str())
}

/// The character `said` names.
pub(crate) fn named(said: &Assignment) -> Option<CharacterName> {
    match said.character.clone()? {
        Chosen::NoCharacter => None,
        Chosen::Character { id, name } => Some(CharacterName { id, name }),
    }
}

fn character(placed: &Placed) -> Option<CharacterName> {
    let mut lines = placed.lines.iter().map(|(_, a)| a);
    named(lines.find(|a| a.character.is_some())?)
}

impl Named {
    #[must_use]
    pub fn of(punch_list: &str) -> Self {
        let mut plan = plan_records::plan("", punch_list, None);
        for item in &mut plan.items {
            item.state = ItemState::Open;
        }
        // Whether an agent is still offered changes nothing about who worked.
        Self(assignment_places::of(&plan, &|_| true, &name_ok).0)
    }

    fn places<'a>(&'a self, item_id: &'a str) -> impl Iterator<Item = &'a Placed> {
        self.0.iter().filter(move |p| {
            let item = p.item.as_ref().and_then(|i| i.id.as_deref());
            item == Some(item_id)
        })
    }

    /// The character of the agent that worked on item `item_id` as `role`, or of the Coordinator for
    /// no role, on the agent `on`.
    #[must_use]
    pub fn character(
        &self,
        role: Option<AgentRole>,
        item_id: &str,
        on: &str,
    ) -> Option<CharacterName> {
        let number = |n: u32| usize::try_from(n).ok();
        let place = match role {
            None => Place::Coordinator,
            Some(AgentRole::Builder) => return self.builder(item_id, on),
            Some(AgentRole::Review(_)) => return self.reviewer(item_id, on),
            Some(AgentRole::Candidate(n)) => Place::Candidate(number(n)?),
            Some(AgentRole::Judge(n)) => Place::Judge(number(n)?),
        };
        let is_shifts = place == Place::Coordinator;
        let found = if is_shifts {
            self.0.iter().find(|p| p.place == place)
        } else {
            self.places(item_id).find(|p| p.place == place)
        };
        character(found?)
    }

    /// The character of an item's one Reviewer; of several, when all of them on that agent act as one.
    fn reviewer(&self, item_id: &str, on: &str) -> Option<CharacterName> {
        let all: Vec<&Placed> = self
            .places(item_id)
            .filter(|p| matches!(p.place, Place::Reviewer(_)))
            .collect();
        if let [one] = all[..] {
            return character(one);
        }
        shared(all.into_iter().filter(|p| host(p) == Some(on)))
    }

    /// A Builder on another agent than its item's line names is the fallback that took over. An item
    /// that names nobody goes to any of the shift's Builders: theirs is known when those on that
    /// agent all act as one.
    fn builder(&self, item_id: &str, on: &str) -> Option<CharacterName> {
        let own = self.places(item_id).find(|p| p.place == Place::Builder);
        if own.is_some_and(|p| host(p).is_none_or(|h| h == on)) {
            return character(own?);
        }
        let mut fallbacks = self.places(item_id);
        if let Some(took) =
            fallbacks.find(|p| matches!(p.place, Place::Fallback(_)) && host(p) == Some(on))
        {
            return character(took);
        }
        if let Some(own) = own {
            return character(own);
        }
        shared(
            self.0
                .iter()
                .filter(|p| matches!(p.place, Place::AnyBuilder { .. }) && host(p) == Some(on)),
        )
    }
}

/// The character that every one of `places` acts as.
fn shared<'a>(places: impl Iterator<Item = &'a Placed>) -> Option<CharacterName> {
    let mut all = places.map(character);
    let first = all.next()?;
    all.all(|c| c == first).then_some(first)?
}

#[cfg(test)]
mod tests {
    use super::{AgentRole, Named};

    const LIST: &str = r#"# Punch List — Tides

## Run

- Main: claude as "Grace" (g1g1)
- Builders: at most 2 at once: cursor as "Lin" (l1l1); codex

## Items

- [x] **1. One.** <!-- id: aa11 -->
  - Builder: claude model opus as "Ada" (k3x9) with personal/pdf
  - Review: codex as no character
  - Fallback: codex; cursor as "Bo; then" (b2b2)
- [ ] **2. Two.** <!-- id: bb22 -->
  - Candidates: 2
    - claude as "Ada" (k3x9)
    - codex
  - Judge: claude as "Vera" (v1v1); claude
- [ ] **3. Three.** <!-- id: cc33 -->
"#;

    #[test]
    fn each_agent_has_the_character_its_own_line_names() {
        let named = Named::of(LIST);
        let name = |role, item, on| named.character(role, item, on).map(|c| c.name);
        let told = |name: &str| Some(name.to_owned());
        assert_eq!(name(None, "aa11", "claude"), told("Grace"));
        let builder = Some(AgentRole::Builder);
        assert_eq!(name(builder, "aa11", "claude"), told("Ada"));
        assert_eq!(name(builder, "aa11", "codex"), told("Ada"), "its Builder's");
        assert_eq!(name(builder, "aa11", "cursor"), told("Bo; then"));
        assert_eq!(name(Some(AgentRole::Review(2)), "aa11", "codex"), None);
        let candidate = |n| Some(AgentRole::Candidate(n));
        assert_eq!(name(candidate(1), "bb22", "claude"), told("Ada"));
        assert_eq!(name(candidate(2), "bb22", "codex"), None);
        let judge = |n| Some(AgentRole::Judge(n));
        assert_eq!(name(judge(1), "bb22", "claude"), told("Vera"));
        assert_eq!(name(judge(2), "bb22", "claude"), None);
        assert_eq!(name(builder, "cc33", "cursor"), told("Lin"));
        assert_eq!(name(builder, "cc33", "codex"), None);
    }
}
