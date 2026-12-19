//! Every place a plan assigns an agent to, with what its lines say about that agent, the narrowest
//! line first: what [`crate::assignment_resolve`] turns into who works there.
//!
//! | Place | Its own line | Then |
//! | --- | --- | --- |
//! | Coordinator | `Main:` | |
//! | Helper | its entry in `Helpers:` | |
//! | Builder | the item's `Worker:` | the plan's `Worker:` |
//! | Reviewer | the item's `Review:` | the plan's `Review:` |
//! | Candidate | its lane under `Attempts:` | the item's `Worker:`, the plan's `Worker:` |
//! | Judge | its entry in `Judge:` | |
//! | Fallback | its entry in `Fallback:` | the item's `Worker:`, the plan's `Worker:` |
//!
//! A fallback always names its own agent, and works with the Builder's character and skills unless
//! it names others.

use std::fmt;

use crate::assignment::{Assignment, Unreadable};
use crate::assignment_resolve::Origin;
use crate::plan_edit;
use crate::plan_records::{Plan, PlanItem, ITEM_FIELD, PLAN_FIELD};
use crate::punch::ItemState;
use crate::run_choices::{said, HEADING};
use crate::team::{Helpers, HELPERS, MAIN};
use crate::worker_seats;

const WORKER: &str = "Worker";
const REVIEW: &str = "Review";
const FALLBACK: &str = "Fallback";
const ATTEMPTS: &str = "Attempts";
const JUDGE: &str = "Judge";

/// One place an agent works in. Numbers count from 1, in the order written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Coordinator,
    /// One entry of the helpers, and how many work as it.
    Helper {
        entry: usize,
        count: u64,
    },
    Builder,
    Reviewer,
    Candidate(usize),
    Judge(usize),
    Fallback(usize),
}

/// An item of the plan, by its place in the list and its id once it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRef {
    pub number: usize,
    pub id: Option<String>,
}

/// One place and what the plan's lines say about its agent, the narrowest first. With no lines,
/// the project says who works there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub place: Place,
    /// `None` for the shift's own agents.
    pub item: Option<ItemRef>,
    pub lines: Vec<(Origin, Assignment)>,
}

/// A line whose agent cannot be read. The places it speaks for are not listed, so no wider line
/// stands in for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misread {
    /// `None` for a line of the contract.
    pub item: Option<ItemRef>,
    /// The line, by its word.
    pub line: &'static str,
    pub why: Unreadable,
}

impl fmt::Display for Misread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(item) = &self.item {
            write!(f, "item {}, ", item.number)?;
        }
        write!(f, "{}: {}", self.line, self.why)
    }
}

/// What one line says.
#[derive(Clone)]
enum Line {
    Silent,
    /// `none`: nobody works there.
    Nobody,
    Says(Assignment),
    Unread,
}

struct Reader<'a> {
    known: &'a dyn Fn(&str) -> bool,
    name_ok: &'a dyn Fn(&str) -> bool,
    placed: Vec<Placed>,
    misread: Vec<Misread>,
}

impl Reader<'_> {
    fn misread(&mut self, item: Option<&ItemRef>, line: &'static str, why: Unreadable) -> Line {
        self.misread.push(Misread {
            item: item.cloned(),
            line,
            why,
        });
        Line::Unread
    }

    fn read(&mut self, item: Option<&ItemRef>, line: &'static str, spec: &str) -> Line {
        let spec = spec.trim();
        if spec.is_empty() {
            return Line::Silent;
        }
        if line == REVIEW && spec == "none" {
            return Line::Nobody;
        }
        match Assignment::read(spec, self.known, self.name_ok) {
            Ok(said) => Line::Says(said),
            Err(why) => self.misread(item, line, why),
        }
    }

    /// Lists `place` with what `lines` say, unless one of them could not be read.
    fn place(&mut self, place: Place, item: Option<&ItemRef>, lines: &[(Origin, &Line)]) {
        if lines.iter().any(|(_, l)| matches!(l, Line::Unread)) {
            return;
        }
        self.placed.push(Placed {
            place,
            item: item.cloned(),
            lines: lines
                .iter()
                .filter_map(|(from, l)| match l {
                    Line::Says(said) => Some((*from, said.clone())),
                    _ => None,
                })
                .collect(),
        });
    }

    fn shift(&mut self, contract: &str) {
        let section = plan_edit::section_text(contract, HEADING).unwrap_or_default();
        let main = self.read(None, MAIN, said(&section, MAIN).unwrap_or_default());
        self.place(Place::Coordinator, None, &[(Origin::Assignment, &main)]);
        let named = said(&section, HELPERS)
            .and_then(|words| Helpers::read(words, self.known, self.name_ok));
        for (entry, said) in (1..).zip(named.into_iter().flat_map(|(_, entries)| entries)) {
            let (count, line) = match said {
                Ok((count, said)) => (count, Line::Says(said)),
                Err(why) => (0, self.misread(None, HELPERS, why)),
            };
            self.place(
                Place::Helper { entry, count },
                None,
                &[(Origin::Assignment, &line)],
            );
        }
    }

    fn item(&mut self, item: &PlanItem, plan: &Defaults) {
        let at = ItemRef {
            number: item.number,
            id: item.id.clone(),
        };
        let at = Some(&at);
        let [worker, review, fallback] = fields(&ITEM_FIELD, item.body.iter().map(String::as_str));
        let worker = self.read(at, WORKER, worker);
        let review = self.read(at, REVIEW, review);
        match &item.attempts {
            None if matches!((&worker, &plan.worker), (Line::Silent, Line::Silent)) => {}
            None => self.place(
                Place::Builder,
                at,
                &[(Origin::Assignment, &worker), (Origin::Plan, &plan.worker)],
            ),
            Some(attempts) => {
                for (n, lane) in (1..).zip(&attempts.lanes) {
                    let own = self.read(at, ATTEMPTS, lane);
                    self.place(
                        Place::Candidate(n),
                        at,
                        &[
                            (Origin::Assignment, &own),
                            (Origin::Worker, &worker),
                            (Origin::Plan, &plan.worker),
                        ],
                    );
                }
                for (n, judge) in (1..).zip(&attempts.judge.models) {
                    let own = self.read(at, JUDGE, judge);
                    self.place(Place::Judge(n), at, &[(Origin::Assignment, &own)]);
                }
            }
        }
        match (&review, &plan.review) {
            (Line::Nobody, _) | (Line::Silent, Line::Silent | Line::Nobody) => {}
            _ => self.place(
                Place::Reviewer,
                at,
                &[(Origin::Assignment, &review), (Origin::Plan, &plan.review)],
            ),
        }
        let own = self.fallbacks(at, fallback);
        let (from, entries) = if own.is_empty() {
            (Origin::Plan, &plan.fallback)
        } else {
            (Origin::Assignment, &own)
        };
        for (n, entry) in (1..).zip(entries) {
            self.place(
                Place::Fallback(n),
                at,
                &[
                    (from, entry),
                    (Origin::Worker, &worker),
                    (Origin::Plan, &plan.worker),
                ],
            );
        }
    }

    fn fallbacks(&mut self, item: Option<&ItemRef>, spec: &str) -> Vec<Line> {
        worker_seats::fallbacks(spec, self.known, self.name_ok)
            .into_iter()
            .map(|entry| match entry {
                Ok(said) => Line::Says(said),
                Err(why) => self.misread(item, FALLBACK, why),
            })
            .collect()
    }
}

/// What the contract says for every item.
struct Defaults {
    worker: Line,
    review: Line,
    fallback: Vec<Line>,
}

/// What the `Worker`, `Review` and `Fallback` lines that `field` matches say; the last of each
/// counts, and one not there says nothing.
fn fields<'a>(field: &regex::Regex, lines: impl Iterator<Item = &'a str>) -> [&'a str; 3] {
    let mut out = [""; 3];
    for found in lines.filter_map(|l| field.captures(l.trim_end_matches('\r'))) {
        let (Some(word), Some(spec)) = (found.get(1), found.get(2)) else {
            continue;
        };
        if let Some(at) = [WORKER, REVIEW, FALLBACK]
            .iter()
            .position(|w| *w == word.as_str())
        {
            out[at] = spec.as_str();
        }
    }
    out
}

/// Every place the open work of `plan` assigns an agent to, and every line that cannot be read.
/// `known` says whether a word names an agent, a custom worker included, and `name_ok` whether a
/// model or effort is a name a host accepts. An item that names nobody is the Coordinator's or a
/// helper's, and is not listed.
#[must_use]
pub fn of(
    plan: &Plan,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> (Vec<Placed>, Vec<Misread>) {
    let mut reader = Reader {
        known,
        name_ok,
        placed: Vec::new(),
        misread: Vec::new(),
    };
    reader.shift(&plan.contract);
    let [worker, review, fallback] = fields(&PLAN_FIELD, plan.contract.lines());
    let defaults = Defaults {
        worker: reader.read(None, WORKER, worker),
        review: reader.read(None, REVIEW, review),
        fallback: reader.fallbacks(None, fallback),
    };
    for item in plan.items.iter().filter(|i| i.state == ItemState::Open) {
        reader.item(item, &defaults);
    }
    (reader.placed, reader.misread)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(host: &str) -> bool {
        matches!(host, "claude" | "codex" | "cursor")
    }

    fn read(text: &str) -> (Vec<Placed>, Vec<Misread>) {
        of(
            &crate::plan_records::plan("tides", text, None),
            &known,
            &crate::worker_choice::name_ok,
        )
    }

    /// A place, its item and the words of its lines.
    type Told = (Place, Option<usize>, Vec<(Origin, String)>);

    fn told(placed: &[Placed]) -> Vec<Told> {
        placed
            .iter()
            .map(|p| {
                let lines = p.lines.iter().map(|(from, a)| (*from, a.to_string()));
                (p.place, p.item.as_ref().map(|i| i.number), lines.collect())
            })
            .collect()
    }

    const PLAN: &str = r#"# Punch List — Tides

Worker: claude model opus as "Ada" (k3x9)
Review: codex as "Bo; then" (b2b2)
Fallback: codex; cursor as no character

## Run

- Main: claude model opus as "Ada" (k3x9) without personal/pdf
- Helpers: at most 3 at once: 2 × cursor model grok as "Ada" (k3x9); 1 × as "Bo; then" (b2b2) with lib/web

## Items

- [ ] **1. Read.** <!-- id: r1ad -->
  - Worker: as no character
  - Review: none
- [ ] **2. Draw.** <!-- id: d2aw -->
  - Attempts: 3
    - codex model gpt as "Ada" (k3x9) with lib/web
    - as "Bo; then" (b2b2)
  - Judge: person after claude model opus as "Ada" (k3x9); claude model opus as "Ada" (k3x9) with lib/web
  - Fallback: cursor model grok then codex as "Bo; then" (b2b2)
- [x] **3. Done.** <!-- id: d3ne -->
  - Worker: vim
"#;

    #[test]
    fn every_place_of_a_plan_names_its_character_with_the_lines_behind_it() {
        use Origin::{Assignment as Own, Plan, Worker};
        let (placed, misread) = read(PLAN);
        assert_eq!(misread, []);
        let says = |lines: &[(Origin, &str)]| {
            lines
                .iter()
                .map(|(from, words)| (*from, (*words).to_owned()))
                .collect::<Vec<_>>()
        };
        let plan = r#"claude model opus as "Ada" (k3x9)"#;
        assert_eq!(
            told(&placed),
            [
                (
                    Place::Coordinator,
                    None,
                    says(&[(
                        Own,
                        r#"claude model opus as "Ada" (k3x9) without personal/pdf"#
                    )])
                ),
                (
                    Place::Helper { entry: 1, count: 2 },
                    None,
                    says(&[(Own, r#"cursor model grok as "Ada" (k3x9)"#)])
                ),
                (
                    Place::Helper { entry: 2, count: 1 },
                    None,
                    says(&[(Own, r#"as "Bo; then" (b2b2) with lib/web"#)])
                ),
                (
                    Place::Builder,
                    Some(1),
                    says(&[(Own, "as no character"), (Plan, plan)])
                ),
                (
                    Place::Fallback(1),
                    Some(1),
                    says(&[(Plan, "codex"), (Worker, "as no character"), (Plan, plan)])
                ),
                (
                    Place::Fallback(2),
                    Some(1),
                    says(&[
                        (Plan, "cursor as no character"),
                        (Worker, "as no character"),
                        (Plan, plan)
                    ])
                ),
                (
                    Place::Candidate(1),
                    Some(2),
                    says(&[
                        (Own, r#"codex model gpt as "Ada" (k3x9) with lib/web"#),
                        (Plan, plan)
                    ])
                ),
                (
                    Place::Candidate(2),
                    Some(2),
                    says(&[(Own, r#"as "Bo; then" (b2b2)"#), (Plan, plan)])
                ),
                (Place::Candidate(3), Some(2), says(&[(Plan, plan)])),
                (Place::Judge(1), Some(2), says(&[(Own, plan)])),
                (
                    Place::Judge(2),
                    Some(2),
                    says(&[(Own, r#"claude model opus as "Ada" (k3x9) with lib/web"#)])
                ),
                (
                    Place::Reviewer,
                    Some(2),
                    says(&[(Plan, r#"codex as "Bo; then" (b2b2)"#)])
                ),
                (
                    Place::Fallback(1),
                    Some(2),
                    says(&[(Own, "cursor model grok"), (Plan, plan)])
                ),
                (
                    Place::Fallback(2),
                    Some(2),
                    says(&[(Own, r#"codex as "Bo; then" (b2b2)"#), (Plan, plan)])
                ),
            ]
        );
    }

    #[test]
    fn a_line_that_cannot_be_read_is_named_and_no_wider_line_stands_in_for_it() {
        let text = PLAN
            .replace("  - Worker: as no character\n", "  - Worker: as Ada\n")
            .replace("2 × cursor model grok", "2 × cursor modle grok");
        let (placed, misread) = read(&text);
        assert_eq!(
            misread
                .iter()
                .map(|m| (m.item.as_ref().map(|i| i.number), m.line, &m.why))
                .collect::<Vec<_>>(),
            [
                (None, "Helpers", &Unreadable::UnknownWord("modle".into())),
                (Some(1), "Worker", &Unreadable::NotACharacter("Ada".into())),
            ]
        );
        assert!(misread[1].to_string().starts_with("item 1, Worker: "));
        let item_1 = |p: &&Placed| p.item.as_ref().is_some_and(|i| i.number == 1);
        assert_eq!(placed.iter().filter(item_1).count(), 0);
    }

    #[test]
    fn a_plan_that_names_nobody_lists_only_its_coordinator() {
        let (placed, misread) =
            read("# Punch List — Old\n\n## Items\n\n- [ ] **1. Read.**\n- [ ] **2. Draw.**\n");
        assert_eq!(told(&placed), [(Place::Coordinator, None, Vec::new())]);
        assert_eq!(misread, []);
    }
}
