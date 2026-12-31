//! Every place a plan assigns an agent to, with what its lines say about that agent, the narrowest
//! line first: what [`crate::assignment_resolve`] turns into who works there.
//!
//! | Place | Its own line | Then |
//! | --- | --- | --- |
//! | Coordinator | `Main:` | |
//! | Any Builder | its entry in `Builders:` | |
//! | Builder | the item's `Builder:` | the plan's `Builder:` |
//! | Reviewer | its entry in the item's `Review:` | the same entry in the plan's `Review:` |
//! | Candidate | its line under `Candidates:` | the item's `Builder:`, the plan's `Builder:` |
//! | Judge | its entry in `Judge:` | |
//! | Fallback | its entry in `Fallback:` | the item's `Builder:`, the plan's `Builder:` |
//!
//! A fallback always names its own agent, and works with the Builder's character and skills unless
//! it names others.

use std::fmt;

use serde_json::{json, Value};

use crate::assignment::{Assignment, Unreadable};
use crate::assignment_resolve::Origin;
use crate::plan_edit;
use crate::plan_records::{Plan, PlanItem, ITEM_FIELD, PLAN_FIELD};
use crate::review_limits::Limits;
use crate::reviewers::Agreement;
use crate::shift_choices::{said, HEADING};
use crate::team::{at_once, builder_entries, builders_said, counted, BUILDERS, MAIN};
use crate::worker_seats::{self, fallback_entries, review_entries, Role, Specs, NOBODY};

const BUILDER: &str = "Builder";
const REVIEW: &str = "Review";
const FALLBACK: &str = "Fallback";
const CANDIDATES: &str = "Candidates";
const JUDGE: &str = "Judge";

/// One place an agent works in. Numbers count from 1, in the order written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Coordinator,
    /// One entry of the plan's `Builders` line, for whichever item it takes, and how many work as
    /// it.
    AnyBuilder {
        entry: usize,
        count: u64,
    },
    Builder,
    Reviewer(usize),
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
    /// Which entry of it, counted from 1 as every list of it counts; `None` for a line that names
    /// one agent.
    pub entry: Option<usize>,
    /// What it says, as written.
    pub words: String,
    pub why: Unreadable,
}

impl Misread {
    /// Whether it is the line that names who coordinates.
    #[must_use]
    pub fn is_coordinators(&self) -> bool {
        self.line == MAIN
    }
}

impl fmt::Display for Misread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(item) = &self.item {
            write!(f, "item {}, ", item.number)?;
        }
        write!(f, "{}", self.line)?;
        if let Some(entry) = self.entry {
            write!(f, " {entry}")?;
        }
        write!(f, ": {}", self.why)
    }
}

/// What one line says.
#[derive(Clone)]
enum Line {
    Silent,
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
    fn misread(
        &mut self,
        item: Option<&ItemRef>,
        (line, entry): (&'static str, Option<usize>),
        words: &str,
        why: Unreadable,
    ) -> Line {
        self.misread.push(Misread {
            item: item.cloned(),
            line,
            entry,
            words: words.to_owned(),
            why,
        });
        Line::Unread
    }

    fn read(&mut self, item: Option<&ItemRef>, line: &'static str, spec: &str) -> Line {
        self.read_entry(item, (line, None), spec)
    }

    fn read_entry(
        &mut self,
        item: Option<&ItemRef>,
        (line, entry): (&'static str, Option<usize>),
        spec: &str,
    ) -> Line {
        let spec = spec.trim();
        if spec.is_empty() {
            return Line::Silent;
        }
        match Assignment::read(spec, self.known, self.name_ok) {
            Ok(said) => Line::Says(said),
            Err(why) => self.misread(item, (line, entry), spec, why),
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
        let words = builders_said(&section).unwrap_or_default();
        for (entry, at) in (1..).zip(builder_entries(words)) {
            let (count, said) = counted(&words[at]);
            let line = self.read_entry(None, (BUILDERS, Some(entry)), said);
            self.place(
                Place::AnyBuilder { entry, count },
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
        let own = fields(&ITEM_FIELD, item.body.iter().map(String::as_str));
        let builder = self.read(at, BUILDER, &own[Role::Builder as usize]);
        match &item.competition {
            None if matches!((&builder, &plan.builder), (Line::Silent, Line::Silent)) => {}
            None => self.place(
                Place::Builder,
                at,
                &[
                    (Origin::Assignment, &builder),
                    (Origin::Plan, &plan.builder),
                ],
            ),
            Some(competition) => {
                for (n, seat) in (1..).zip(&competition.seats) {
                    let own = self.read_entry(at, (CANDIDATES, Some(n)), seat);
                    self.place(
                        Place::Candidate(n),
                        at,
                        &[
                            (Origin::Assignment, &own),
                            (Origin::Builder, &builder),
                            (Origin::Plan, &plan.builder),
                        ],
                    );
                }
                for (n, judge) in (1..).zip(&competition.judge.models) {
                    let own = self.read_entry(at, (JUDGE, Some(n)), judge);
                    self.place(Place::Judge(n), at, &[(Origin::Assignment, &own)]);
                }
            }
        }
        let review = &own[Role::Review as usize];
        let reviewers = self.reviewers(at, review);
        self.how_reviewed(at, &own);
        // An item that says who reviews says how many do; each leans on the plan's one of its number.
        let count = if review.trim().is_empty() {
            plan.review.len()
        } else {
            reviewers.len()
        };
        for n in 1..=count {
            let line = |of: &[Line]| of.get(n - 1).cloned().unwrap_or(Line::Silent);
            self.place(
                Place::Reviewer(n),
                at,
                &[
                    (Origin::Assignment, &line(&reviewers)),
                    (Origin::Plan, &line(&plan.review)),
                ],
            );
        }
        let own = self.fallbacks(at, &own[Role::Fallback as usize]);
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
                    (Origin::Builder, &builder),
                    (Origin::Plan, &plan.builder),
                ],
            );
        }
    }

    /// The Reviewers a line names, in order; none for `none`.
    fn reviewers(&mut self, item: Option<&ItemRef>, spec: &str) -> Vec<Line> {
        if spec.trim() == NOBODY {
            return Vec::new();
        }
        let entries = review_entries(spec);
        let are_several = entries.len() > 1;
        (1..)
            .zip(entries)
            .map(|(n, at)| self.read_entry(item, (REVIEW, are_several.then_some(n)), &spec[at]))
            .collect()
    }

    /// Looks at the lines that say how several Reviewers agree and how many rounds they read.
    fn how_reviewed(&mut self, item: Option<&ItemRef>, said: &Specs) {
        let agreement = Agreement::parse(&said[Role::Reviewing as usize]);
        let limits = Limits::parse(&said[Role::ReviewRounds as usize]);
        let wrong = [
            (Role::Reviewing, agreement.err().map(Unreadable::Agreement)),
            (Role::ReviewRounds, limits.err().map(Unreadable::Limits)),
        ];
        for (role, why) in wrong {
            if let Some(why) = why {
                self.misread(item, (role.label(), None), &said[role as usize], why);
            }
        }
    }

    fn fallbacks(&mut self, item: Option<&ItemRef>, spec: &str) -> Vec<Line> {
        let words = fallback_entries(spec);
        let read = worker_seats::fallbacks(spec, self.known, self.name_ok);
        (1..)
            .zip(words.into_iter().zip(read))
            .map(|(entry, (at, said))| match said {
                Ok(said) => Line::Says(said),
                Err(why) => self.misread(item, (FALLBACK, Some(entry)), &spec[at], why),
            })
            .collect()
    }
}

/// What the contract says for every item.
struct Defaults {
    builder: Line,
    review: Vec<Line>,
    fallback: Vec<Line>,
}

/// What the lines of the roles that `field` matches say; the last of each counts, and one not there
/// says nothing.
fn fields<'a>(field: &regex::Regex, lines: impl Iterator<Item = &'a str>) -> Specs {
    let mut out = Specs::default();
    let said = lines.filter(|l| !crate::own_parts::is_words(l));
    for found in said.filter_map(|l| field.captures(l.trim_end_matches('\r'))) {
        let (Some(word), Some(spec)) = (found.get(1), found.get(2)) else {
            continue;
        };
        if let Some(role) = Role::named(word.as_str()) {
            spec.as_str().trim().clone_into(&mut out[role as usize]);
        }
    }
    out
}

/// The words of the lines that say who builds, who reviews and how, and what takes over, as
/// written: empty where there is no line, and each Reviewer and fallback on its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    pub builder: String,
    pub review: Vec<String>,
    pub fallback: Vec<String>,
    pub reviewing: String,
    pub review_rounds: String,
    pub review_message: String,
}

impl Written {
    fn of([builder, review, fallback, reviewing, review_rounds, review_message]: Specs) -> Self {
        let each = |spec: &str, entries: Vec<std::ops::Range<usize>>| {
            entries.into_iter().map(|at| spec[at].to_owned()).collect()
        };
        Self {
            builder,
            review: each(&review, review_entries(&review)),
            fallback: each(&fallback, fallback_entries(&fallback)),
            reviewing,
            review_rounds,
            review_message,
        }
    }

    /// What the contract says for every item.
    #[must_use]
    pub fn by_plan(plan: &Plan) -> Self {
        Self::of(fields(&PLAN_FIELD, plan.contract.lines()))
    }

    /// What an item's own lines say.
    #[must_use]
    pub fn by_item(item: &PlanItem) -> Self {
        Self::of(fields(&ITEM_FIELD, item.body.iter().map(String::as_str)))
    }

    /// Whether the line says that nobody reviews.
    #[must_use]
    pub fn is_unreviewed(&self) -> bool {
        self.review == [NOBODY]
    }

    /// How many review; `None` when no line says.
    fn reviews(&self) -> Option<usize> {
        let count = if self.is_unreviewed() {
            0
        } else {
            self.review.len()
        };
        (!self.review.is_empty()).then_some(count)
    }
}

fn any(_: &str) -> bool {
    true
}

/// What the words of one line or entry say; `None` when they say nothing or cannot be read.
#[must_use]
pub fn words(spec: &str) -> Option<Assignment> {
    Assignment::read(spec, &any, &any).ok()
}

/// One line or entry as the app reads it: what it says of its agent, or the words nobody can read
/// and why; null where nothing is written. `needs_agent` is for what takes over, which has no wider
/// line to leave the agent to.
#[must_use]
pub fn written_json(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
    needs_agent: bool,
) -> Value {
    let spec = spec.trim();
    if spec.is_empty() {
        return Value::Null;
    }
    let read = if needs_agent {
        worker_seats::fallback(spec, known, name_ok)
    } else {
        Assignment::read(spec, known, name_ok)
    };
    match read {
        Ok(said) => said.to_json(),
        Err(why) => json!({ "unread": { "words": spec, "why": why.to_string() } }),
    }
}

/// The words `v` stands for on its line, in the shape [`written_json`] gives them. What nobody could
/// read is written back as it was.
///
/// # Errors
/// It names no agent, character or skill, in words a person reads.
pub fn written_words(v: &Value) -> Result<String, String> {
    match v["unread"]["words"].as_str() {
        Some(words) if !words.contains(['\n', '\r']) => Ok(words.to_owned()),
        Some(_) => Err("a line of a plan is one line".to_owned()),
        None => Assignment::from_json(v).map(|said| said.to_string()),
    }
}

/// How many agents are assigned, by their role.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Assigned {
    pub coordinator: usize,
    pub builders: usize,
    pub reviewers: usize,
    pub judges: usize,
}

/// How many agents the open work of `plan` is assigned to: for the whole shift, and for each item
/// by its place. One Builder for each item or candidate that names one, and for the items that name
/// none as many of the shift's own Builders as may work at once. An item nobody else builds is the
/// Coordinator's, who counts once in the shift. A fallback counts when it takes over, not before.
#[must_use]
pub fn assigned(plan: &Plan) -> (Assigned, Vec<(usize, Assigned)>) {
    let section = plan_edit::section_text(&plan.contract, HEADING).unwrap_or_default();
    let at_once = builders_said(&section)
        .and_then(at_once)
        .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let all = Written::by_plan(plan);
    let mut shift = Assigned {
        coordinator: 1,
        ..Assigned::default()
    };
    let mut left = 0;
    let mut items = Vec::new();
    for item in plan.items.iter().filter(|i| i.is_open_work()) {
        let own = Written::by_item(item);
        let mut here = Assigned::default();
        if let Some(competition) = &item.competition {
            here.builders = competition.count;
            here.judges = competition.judge.models.len();
        } else if !own.builder.is_empty() || !all.builder.is_empty() {
            here.builders = 1;
        } else if at_once > 0 {
            left += 1;
        } else {
            here.coordinator = 1;
        }
        here.reviewers = own.reviews().or(all.reviews()).unwrap_or(0);
        shift.builders += here.builders;
        shift.reviewers += here.reviewers;
        shift.judges += here.judges;
        if here.builders == 0 && here.coordinator == 0 {
            here.builders = 1;
        }
        items.push((item.number, here));
    }
    shift.builders += at_once.min(left);
    (shift, items)
}

/// Every place the open work of `plan` assigns an agent to, and every line that cannot be read.
/// `known` says whether a word names an agent, a custom worker included, and `name_ok` whether a
/// model or effort is a name a host accepts. An item that names nobody is the Coordinator's or any
/// Builder's, and is not listed.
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
    let said = fields(&PLAN_FIELD, plan.contract.lines());
    reader.how_reviewed(None, &said);
    let [builder, review, fallback, ..] = said;
    let defaults = Defaults {
        builder: reader.read(None, BUILDER, &builder),
        review: reader.reviewers(None, &review),
        fallback: reader.fallbacks(None, &fallback),
    };
    for item in plan.items.iter().filter(|i| i.is_open_work()) {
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

Builder: claude model opus as "Ada" (k3x9)
Review: codex as "Bo; then" (b2b2)
Fallback: codex; cursor as no character

## Run

- Main: claude model opus as "Ada" (k3x9) without personal/pdf
- Builders: at most 3 at once: 2 × cursor model grok as "Ada" (k3x9); 1 × as "Bo; then" (b2b2) with lib/web

## Items

- [ ] **1. Read.** <!-- id: r1ad -->
  - Builder: as no character
  - Review: none
- [ ] **2. Draw.** <!-- id: d2aw -->
  - Candidates: 3
    - codex model gpt as "Ada" (k3x9) with lib/web
    - as "Bo; then" (b2b2)
  - Judge: person after claude model opus as "Ada" (k3x9); claude model opus as "Ada" (k3x9) with lib/web
  - Fallback: cursor model grok then codex as "Bo; then" (b2b2)
- [x] **3. Done.** <!-- id: d3ne -->
  - Builder: vim
"#;

    #[test]
    fn every_place_of_a_plan_names_its_character_with_the_lines_behind_it() {
        use Origin::{Assignment as Own, Builder, Plan};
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
                    Place::AnyBuilder { entry: 1, count: 2 },
                    None,
                    says(&[(Own, r#"cursor model grok as "Ada" (k3x9)"#)])
                ),
                (
                    Place::AnyBuilder { entry: 2, count: 1 },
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
                    says(&[(Plan, "codex"), (Builder, "as no character"), (Plan, plan)])
                ),
                (
                    Place::Fallback(2),
                    Some(1),
                    says(&[
                        (Plan, "cursor as no character"),
                        (Builder, "as no character"),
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
                    Place::Reviewer(1),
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
            .replace("  - Builder: as no character\n", "  - Builder: as Ada\n")
            .replace("2 × cursor model grok", "2 × cursor modle grok");
        let (placed, misread) = read(&text);
        assert_eq!(
            misread
                .iter()
                .map(|m| (m.item.as_ref().map(|i| i.number), m.line, &m.why))
                .collect::<Vec<_>>(),
            [
                (None, "Builders", &Unreadable::UnknownWord("modle".into())),
                (Some(1), "Builder", &Unreadable::NotACharacter("Ada".into())),
            ]
        );
        assert!(misread[1].to_string().starts_with("item 1, Builder: "));
        let item_1 = |p: &&Placed| p.item.as_ref().is_some_and(|i| i.number == 1);
        assert_eq!(placed.iter().filter(item_1).count(), 0);
    }

    #[test]
    fn each_of_an_items_reviewers_leans_on_the_plans_one_of_its_number() {
        use Origin::{Assignment as Own, Plan};
        let (placed, misread) = read("# P\n\nReview: codex; claude model opus\n\n## Items\n\n- [ ] **1. A.**\n- [ ] **2. B.**\n  - Review: cursor; as \"Ada\" (k3x9); codex\n- [ ] **3. C.**\n  - Review: none\n- [ ] **4. D.**\n  - Review: vim; codex\n");
        let of = |item: usize| -> Vec<(Place, Vec<(Origin, String)>)> {
            told(&placed)
                .into_iter()
                .filter(|(_, at, _)| *at == Some(item))
                .map(|(place, _, lines)| (place, lines))
                .collect()
        };
        let said = |from, words: &str| (from, words.to_owned());
        let opus = said(Plan, "claude model opus");
        assert_eq!(
            of(1),
            [
                (Place::Reviewer(1), vec![said(Plan, "codex")]),
                (Place::Reviewer(2), vec![opus.clone()]),
            ]
        );
        assert_eq!(
            of(2),
            [
                (
                    Place::Reviewer(1),
                    vec![said(Own, "cursor"), said(Plan, "codex")]
                ),
                (
                    Place::Reviewer(2),
                    vec![said(Own, "as \"Ada\" (k3x9)"), opus.clone()]
                ),
                (Place::Reviewer(3), vec![said(Own, "codex")]),
            ]
        );
        assert_eq!(of(3), []);
        // One that cannot be read leaves the others where they are.
        assert_eq!(
            of(4),
            [(Place::Reviewer(2), vec![said(Own, "codex"), opus])]
        );
        assert_eq!(misread.len(), 1);
        assert_eq!((misread[0].line, misread[0].entry), ("Review", Some(1)));
    }

    #[test]
    fn a_plan_that_names_nobody_lists_only_its_coordinator() {
        let (placed, misread) =
            read("# Punch List — Old\n\n## Items\n\n- [ ] **1. Read.**\n- [ ] **2. Draw.**\n");
        assert_eq!(told(&placed), [(Place::Coordinator, None, Vec::new())]);
        assert_eq!(misread, []);
    }

    #[test]
    fn every_assigned_agent_is_counted_once_by_its_role() {
        let plan = |shift: &str, contract: &str| {
            crate::plan_records::plan("tides", &format!("# Punch List — Tides\n\n{contract}\n\n## Shift\n\n{shift}\n\n## Items\n\n- [ ] **1. Alone.**\n- [ ] **2. Named.**\n  - Builder: codex\n  - Review: claude\n- [ ] **3. Compared.**\n  - Candidates: 2\n  - Judge: claude; codex; claude\n  - Review: none\n- [x] **4. Done.**\n  - Builder: codex\n- [ ] **5. Alone too.**\n"), None)
        };
        let of = |p: &Plan| {
            let (all, items) = assigned(p);
            let one = |a: Assigned| [a.coordinator, a.builders, a.reviewers, a.judges];
            (
                one(all),
                items
                    .into_iter()
                    .map(|(n, a)| (n, one(a)))
                    .collect::<Vec<_>>(),
            )
        };
        // Nobody else builds items 1 and 5: the Coordinator does, and counts once.
        assert_eq!(
            of(&plan("- Checks: never", "")),
            (
                [1, 3, 1, 3],
                vec![
                    (1, [1, 0, 0, 0]),
                    (2, [0, 1, 1, 0]),
                    (3, [0, 2, 0, 3]),
                    (5, [1, 0, 0, 0])
                ]
            )
        );
        // The shift's own Builders take them, never more than there are items left.
        assert_eq!(
            of(&plan("- Builders: at most 3 at once", "")).0,
            [1, 5, 1, 3]
        );
        assert_eq!(
            of(&plan("- Builders: at most 1 at once", "")).0,
            [1, 4, 1, 3]
        );
        assert_eq!(
            of(&plan("", "Builder: claude\nReview: codex")).0,
            [1, 5, 3, 3]
        );
    }
}
