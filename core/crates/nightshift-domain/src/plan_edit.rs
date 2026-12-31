//! Edits to a waiting plan, one at a time: an item written, changed, moved or taken out, and a
//! section of its contract. Each leaves every other line as it was, and keeps what an item waits
//! for pointing at the same item.

mod item_body;
mod sections;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::plan_records::PlanItem;
use crate::worker_seats::Role;
use crate::{
    agent_edit,
    budget::{self, BudgetError},
    competition, competition_edit, evidence, item_order, line_ends, plan, plan_records, punch,
    repositories, shift_choices, side_by_side,
};
use item_body::{lead_of, rewritten};
use sections::{gates, move_section, opening, rename_section, section};

pub use item_body::{
    body_text, item_sections, names_a_check, parts, template_fields, template_own_parts, Part,
    Parts, Section,
};
pub(crate) use sections::section_at;
pub use sections::{
    lacks, opening_text, reads_by_shift, section_names, section_text, Lack, GATES, NO_GATES,
};

const INDENT: &str = "  ";

pub(crate) const ITEMS: &str = "Items";

static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]+)([.)] )").expect("compiles"));

/// A plan's text as lines, with where its items are.
pub(crate) struct Lines {
    pub all: Vec<String>,
    /// Each item by its id, its line and the lines under it.
    items: Vec<(String, Range<usize>)>,
}

impl Lines {
    pub fn of(text: &str) -> Self {
        let all: Vec<String> = text.lines().map(str::to_owned).collect();
        let mut items: Vec<(String, Range<usize>)> = Vec::new();
        let mut open = false;
        let section = all
            .iter()
            .enumerate()
            .skip_while(|(_, line)| heading(line) != Some(ITEMS))
            .skip(1)
            .take_while(|(_, line)| !line.starts_with("## "));
        for (at, line) in section {
            if punch::box_state(line).is_some() {
                items.push((punch::item_id(line), at..at + 1));
                open = true;
            } else if !line.is_empty() && !line.starts_with(char::is_whitespace) {
                open = false;
            } else if open && !line.trim().is_empty() {
                if let Some((_, range)) = items.last_mut() {
                    range.end = at + 1;
                }
            }
        }
        Self { all, items }
    }

    /// The place of the item `id`, from 0.
    fn place(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|(i, _)| i == id)
    }

    pub fn find(&self, id: &str) -> Option<Range<usize>> {
        self.place(id).map(|at| self.items[at].1.clone())
    }

    fn text(&self) -> String {
        let mut out = self.all.join("\n");
        out.push('\n');
        out
    }

    /// Writes what each item waits for by its new name, and the numbers titles get; one that waits
    /// for an item taken out no longer does.
    fn renamed(&mut self, Renamed { names, numbered }: &Renamed) {
        for (&at, number) in numbered {
            let line = &mut self.all[self.items[at].1.start];
            let Some((_, id, title)) = punch::item_line(line) else {
                continue;
            };
            if written_number(&title) != Some(*number) {
                let mark = NUMBERED
                    .captures(&title)
                    .map_or_else(|| ". ".to_owned(), |c| c[2].to_owned());
                let new = format!("{number}{mark}{}", NUMBERED.replace(&title, ""));
                *line = retitled(line, &title, &new, &id.unwrap_or_default());
            }
        }
        let mut gone = Vec::new();
        for (_, range) in &self.items {
            let says = (range.start + 1..range.end)
                .find(|at| item_order::on_line(&self.all[*at]).is_some());
            let Some(at) = says else { continue };
            let next = item_order::renamed(&self.all[at], &|n| {
                names.get(&n).copied().unwrap_or(Some(n))
            });
            match next {
                Some(line) => self.all[at] = line,
                None => gone.push(at),
            }
        }
        for at in gone.into_iter().rev() {
            self.all.remove(at);
        }
    }
}

/// The name of the `## ` heading `line` is.
fn heading(line: &str) -> Option<&str> {
    line.strip_prefix("## ").map(str::trim)
}

/// The number an item's title opens with, which other items call it by.
pub(crate) fn written_number(title: &str) -> Option<u64> {
    NUMBERED.captures(title).and_then(|c| c[1].parse().ok())
}

/// The item other items call `number`: the one whose title carries it, else the one at that place
/// when its title carries none.
pub(crate) fn called(items: &[PlanItem], number: u64) -> Option<&PlanItem> {
    items
        .iter()
        .find(|i| written_number(&i.title) == Some(number))
        .or_else(|| {
            items.iter().find(|i| {
                u64::try_from(i.number) == Ok(number) && written_number(&i.title).is_none()
            })
        })
}

/// The number a new item's title opens with: one that no title and no place in the plan has yet, and
/// none in a plan whose titles carry none.
pub(crate) fn next_number(text: &str) -> Option<u64> {
    let items = plan_records::plan("", text, None).items;
    let highest = items
        .iter()
        .filter_map(|i| written_number(&i.title))
        .max()?;
    let places = u64::try_from(items.len()).unwrap_or(u64::MAX);
    Some(highest.max(places) + 1)
}

/// What a plan's items are called once some have moved or gone.
struct Renamed {
    /// Each item by the number it was called by, with the one it is called by now; none for one gone.
    names: BTreeMap<u64, Option<u64>>,
    /// The new places whose item gets a number in its title, and the number: the titles count the
    /// places, or another item's title carries the number of that place, which names the other one.
    numbered: BTreeMap<usize, u64>,
}

/// What the items of the plan `text` are called once each is at the place `to` gives, or gone.
/// Titles that count the places, 1, 2, 3, go on counting them. Any other number in a title stays its
/// item's name wherever it goes; an item without one is called by its place.
fn renaming(text: &str, to: impl Fn(usize) -> Option<usize>) -> Renamed {
    let items = plan_records::plan("", text, None).items;
    let place = |n: usize| u64::try_from(n + 1).unwrap_or(u64::MAX);
    let counted = (0..items.len()).all(|n| written_number(&items[n].title) == Some(place(n)));
    if counted {
        let now = |n: usize| to(n).map(|at| (at, place(at)));
        return Renamed {
            names: (0..items.len())
                .map(|n| (place(n), now(n).map(|(_, number)| number)))
                .collect(),
            numbered: (0..items.len()).filter_map(now).collect(),
        };
    }
    let carried: BTreeSet<u64> = (0..items.len())
        .filter(|&n| to(n).is_some())
        .filter_map(|n| written_number(&items[n].title))
        .collect();
    let waited_for: BTreeSet<u64> = items
        .iter()
        .flat_map(|i| item_order::in_body(&i.body.iter().map(String::as_str).collect::<Vec<_>>()))
        .collect();
    let mut free = next_number(text).into_iter().flat_map(|n| n..);
    let mut out = Renamed {
        names: BTreeMap::new(),
        numbered: BTreeMap::new(),
    };
    for (n, item) in items.iter().enumerate() {
        let written = written_number(&item.title);
        let was = written.unwrap_or_else(|| place(n));
        // Another item's title may carry the number of this one's place.
        if called(&items, was) != Some(item) {
            continue;
        }
        let now = to(n).map(|at| {
            let by_place = written.unwrap_or_else(|| place(at));
            if written.is_some() || !carried.contains(&by_place) || !waited_for.contains(&was) {
                return by_place;
            }
            free.next().map_or(by_place, |number| {
                out.numbered.insert(at, number);
                number
            })
        });
        out.names.insert(was, now);
    }
    out
}

/// The plan with its items in `order`, each named by the place it has now, from 0, and what they
/// wait for following them.
pub(crate) fn ordered(text: &str, order: &[usize]) -> String {
    let lines = Lines::of(text);
    // The same places in the file, filled again: what stands between two items stays there.
    let mut all = Vec::with_capacity(lines.all.len());
    let mut at = 0;
    for ((_, slot), &from) in lines.items.iter().zip(order) {
        all.extend_from_slice(&lines.all[at..slot.start]);
        all.extend_from_slice(&lines.all[lines.items[from].1.clone()]);
        at = slot.end;
    }
    all.extend_from_slice(&lines.all[at..]);
    let mut lines = Lines::of(&(all.join("\n") + "\n"));
    lines.renamed(&renaming(text, |n| order.iter().position(|&o| o == n)));
    lines.text()
}

/// Why an edit could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The plan has no such item.
    NoItem,
    /// What was given cannot be written, in words a person reads.
    Invalid(String),
}

/// One edit to a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A new item, at a place counted from 1, or last.
    Add {
        id: String,
        title: String,
        parts: Parts,
        place: Option<usize>,
    },
    /// An item's title or parts.
    Change {
        id: String,
        title: Option<String>,
        parts: Parts,
    },
    /// An item to another place, counted from 1.
    Move {
        id: String,
        place: usize,
    },
    Remove {
        id: String,
    },
    /// The files an item touches, in place of the ones its line names; none takes the line off.
    Touches {
        id: String,
        files: Vec<String>,
    },
    /// The repositories an item works in, by name; none takes the line off, for all of them.
    Repositories {
        id: String,
        names: Vec<String>,
    },
    /// One agent, where its own line or entry says it; empty words take it off.
    Agent {
        line: agent_edit::Line,
        words: String,
    },
    /// An item's competition: its candidates, who judges them and how the winner is found; a part
    /// left out stays.
    Competition {
        id: String,
        to: competition_edit::Change,
    },
    /// An item built once, with no competition.
    NoCompetition {
        id: String,
    },
    /// Who builds, reviews and takes over every item that names nobody, and how its Reviewers agree,
    /// as the contract's own lines say it; empty words take a line off.
    Roles {
        set: Vec<(Role, String)>,
    },
    /// Lines of the section about the shift itself, each said by its name.
    Shift {
        set: Vec<ShiftLine>,
    },
    /// The commands its gates run, in place of the ones listed now.
    Gates {
        commands: Vec<String>,
    },
    /// The text under one heading of its contract; an empty one takes the section out. `rename`
    /// gives it another heading.
    Section {
        heading: String,
        text: String,
        rename: Option<String>,
    },
    /// The text above the first section of its contract.
    Opening {
        text: String,
    },
    /// A section of its contract to another place, counted from 1.
    MoveSection {
        heading: String,
        place: usize,
    },
}

/// One line of the section about the shift: its name, the name an earlier plan gives it, and what it
/// says; empty words take it off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftLine {
    pub name: &'static str,
    pub earlier: Option<&'static str>,
    pub words: String,
}

/// A title on an item's line, with the full stop and the number the plan's other items carry.
pub(crate) fn titled(title: &str, number: Option<u64>) -> Result<String, String> {
    let title = title
        .trim()
        .trim_start_matches("**")
        .trim_end_matches("**")
        .trim();
    if title.is_empty() || title.contains('\n') {
        return Err("an item needs a title on one line".to_owned());
    }
    let bare = NUMBERED.replace(title, "").into_owned();
    let ended = crate::draft::ended(&bare);
    Ok(number.map_or(ended.clone(), |n| format!("{n}. {ended}")))
}

/// Makes `edit` in the plan `text`. A line the edit is not about stays as it is, its end included.
///
/// # Errors
/// The item is not there, or what was given cannot be written.
pub fn apply(text: &str, edit: &Edit) -> Result<String, Refused> {
    let next = applied(&text.replace("\r\n", "\n"), edit)?;
    Ok(line_ends::kept(text, &next))
}

/// Makes `edit` in a plan whose lines all end with a line feed.
fn applied(text: &str, edit: &Edit) -> Result<String, Refused> {
    match edit {
        Edit::Add {
            id,
            title,
            parts,
            place,
        } => add(text, id, title, parts, *place),
        Edit::Change { id, title, parts } => change(text, id, title.as_deref(), parts),
        Edit::Move { id, place } => {
            let lines = Lines::of(text);
            let at = lines.place(id).ok_or(Refused::NoItem)?;
            let mut order: Vec<usize> = (0..lines.items.len()).filter(|n| *n != at).collect();
            order.insert(place.saturating_sub(1).min(order.len()), at);
            Ok(ordered(text, &order))
        }
        Edit::Remove { id } => remove(text, id),
        Edit::Touches { id, files } => touches(text, id, files),
        Edit::Repositories { id, names } => repositories_of(text, id, names),
        Edit::Agent { line, words } => agent(text, line, words),
        Edit::Competition { id, to } => compete(text, id, to),
        Edit::NoCompetition { id } => with_body(text, id, |body| {
            competition_edit::without(body).map_err(Refused::Invalid)
        }),
        Edit::Roles { set } => set.iter().try_fold(text.to_owned(), |text, (role, words)| {
            agent_edit::set_role(&text, None, *role, words)
        }),
        Edit::Shift { set } => change_shift_lines(text, set),
        Edit::Gates { commands } => gates(text, commands),
        Edit::Section {
            heading,
            text: to,
            rename,
        } => {
            let written = match rename {
                Some(to_heading) => rename_section(text, heading, to_heading)?,
                None => text.to_owned(),
            };
            let name = rename.as_deref().unwrap_or(heading);
            section(&written, name, to)
        }
        Edit::Opening { text: to } => opening(text, to),
        Edit::MoveSection { heading, place } => move_section(text, heading, *place),
    }
}

/// `parts` as the plan's lines hold them: the files it touches each as a path, a budget that can
/// be measured, and Evidence written from its parts when those are given.
fn written_parts(parts: &Parts, body: &[String]) -> Result<Parts, Refused> {
    if parts.budget.is_some() && parts.limits.is_some() {
        return Err(Refused::Invalid(
            "Give the budget as words or as limits, not both.".to_owned(),
        ));
    }
    if parts.evidence.is_some() && parts.shows.is_some() {
        return Err(Refused::Invalid(
            "Give what shows the item as words or as its parts, not both.".to_owned(),
        ));
    }
    let touches = parts.touches.as_ref();
    let budget = match &parts.limits {
        Some(None) => Some(String::new()),
        Some(Some(limits)) => Some(limits.checked().map_err(Refused::Invalid)?.words()),
        None => parts.budget.as_ref().map(|said| line_ends::one_line(said)),
    };
    if budget
        .as_ref()
        .is_some_and(|said| !said.is_empty() && budget::parse(said) == Err(BudgetError::Invalid))
    {
        return Err(Refused::Invalid(budget::SHAPE.to_owned()));
    }
    if let Some(said) = budget.as_ref().filter(|said| !said.is_empty()) {
        if let Ok(parsed) = budget::parse(said) {
            parsed.checked().map_err(Refused::Invalid)?;
        }
    }
    let evidence = match &parts.shows {
        Some(None) => Some(String::new()),
        Some(Some(shows)) => Some(shows_written(body, shows)?),
        None => parts.evidence.clone(),
    };
    Ok(Parts {
        touches: touches
            .map(|said| side_by_side::words(&side_by_side::typed(said)))
            .transpose()
            .map_err(Refused::Invalid)?,
        budget,
        evidence,
        shows: None,
        limits: None,
        receipt: parts.receipt.as_ref().map(|said| line_ends::one_line(said)),
        priority: parts
            .priority
            .as_ref()
            .map(|said| line_ends::one_line(said)),
        ..parts.clone()
    })
}

/// The Evidence line for `shows`: the line as it stands when the parts are unchanged, else the
/// words as they stand when those are unchanged, then each kind as `kind: <key>`.
fn shows_written(body: &[String], shows: &evidence::Shows) -> Result<String, Refused> {
    if shows.kinds.is_empty() && shows.words.trim().is_empty() {
        return Ok(String::new());
    }
    for key in &shows.kinds {
        if !crate::catalog::key_valid(key) {
            return Err(Refused::Invalid(format!(
                "{key} is not a key of the evidence catalog."
            )));
        }
    }
    let now = parts(body).evidence;
    if now
        .as_ref()
        .is_some_and(|said| evidence::shows(said) == *shows)
    {
        return Ok(now.unwrap_or_default());
    }
    Ok(evidence::shows_kept(now.as_deref(), shows))
}

/// The lines under an item with Receipt and Priority as `parts` asks; a part left out stays.
fn with_named(body: Vec<String>, parts: &Parts) -> Vec<String> {
    let mut body = body;
    if let Some(receipt) = &parts.receipt {
        let line = (!receipt.trim().is_empty()).then(|| format!("- Receipt: {}", receipt.trim()));
        body = with_line(&body, "Receipt", line);
    }
    if let Some(priority) = &parts.priority {
        let line =
            (!priority.trim().is_empty()).then(|| format!("- Priority: {}", priority.trim()));
        body = with_line(&body, "Priority", line);
    }
    body
}

fn add(
    text: &str,
    id: &str,
    title: &str,
    parts: &Parts,
    place: Option<usize>,
) -> Result<String, Refused> {
    let title = titled(title, next_number(text)).map_err(Refused::Invalid)?;
    let mut block = format!("\n- [ ] **{title}** <!-- id: {id} -->\n");
    let written = written_parts(parts, &[])?;
    for line in with_named(rewritten(&[], &written), &written) {
        block.push_str(&line);
        block.push('\n');
    }
    let next = plan::insert_items(text, &block);
    match place {
        Some(place) if place <= Lines::of(text).items.len() => applied(
            &next,
            &Edit::Move {
                id: id.to_owned(),
                place,
            },
        ),
        _ => Ok(next),
    }
}

fn change(text: &str, id: &str, title: Option<&str>, parts: &Parts) -> Result<String, Refused> {
    let mut lines = Lines::of(text);
    let range = lines.find(id).ok_or(Refused::NoItem)?;
    let mut block = vec![lines.all[range.start].clone()];
    if let Some(title) = title {
        let now = punch::item_line(&block[0]).map_or_default(|(_, _, t)| t);
        let new = titled(title, written_number(&now)).map_err(Refused::Invalid)?;
        if title.trim() != now && title.trim() != NUMBERED.replace(&now, "") {
            block[0] = retitled(&block[0], &now, &new, id);
        }
    }
    let body = &lines.all[range.start + 1..range.end];
    let written = written_parts(parts, body)?;
    block.extend(with_named(rewritten(body, &written), &written));
    lines.all.splice(range, block);
    Ok(lines.text())
}

/// An item's line with its title `now` written as `new`; what else the line holds stays.
fn retitled(line: &str, now: &str, new: &str, id: &str) -> String {
    match line.find(now).filter(|_| !now.is_empty()) {
        Some(at) if line[..at].ends_with("**") => {
            format!("{}{new}{}", &line[..at], &line[at + now.len()..])
        }
        Some(at) => format!("{}**{new}**{}", &line[..at], &line[at + now.len()..]),
        None => format!("{} **{new}** <!-- id: {id} -->", &line[..5]),
    }
}

/// The plan with the lines under the item `id` as `next` makes them.
pub(crate) fn with_body(
    text: &str,
    id: &str,
    next: impl FnOnce(&[String]) -> Result<Vec<String>, Refused>,
) -> Result<String, Refused> {
    let mut lines = Lines::of(text);
    let range = lines.find(id).ok_or(Refused::NoItem)?;
    let body = range.start + 1..range.end;
    let to = next(&lines.all[body.clone()])?;
    lines.all.splice(body, to);
    Ok(lines.text())
}

/// The lines under an item with the one called `name` as given: where it stands, or first of them;
/// `None` takes it off.
fn with_line(body: &[String], name: &str, line: Option<String>) -> Vec<String> {
    let opens = format!("- {name}:");
    let is_one = |l: &String| l.trim_start().starts_with(&opens);
    let at = body.iter().position(is_one);
    let lead = at.map_or_else(|| lead_of(body), |at| lead_of(&body[at..]));
    let line = line.map(|l| format!("{lead}{l}"));
    let mut out: Vec<String> = body.iter().filter(|l| !is_one(l)).cloned().collect();
    if let Some(line) = line {
        out.insert(at.unwrap_or(0), line);
    }
    out
}

fn touches(text: &str, id: &str, files: &[String]) -> Result<String, Refused> {
    with_body(text, id, |body| {
        let words = side_by_side::words(files).map_err(Refused::Invalid)?;
        let line = (!files.is_empty()).then(|| format!("- {}: {words}", side_by_side::TOUCHES));
        Ok(with_line(body, side_by_side::TOUCHES, line))
    })
}

fn repositories_of(text: &str, id: &str, names: &[String]) -> Result<String, Refused> {
    with_body(text, id, |body| {
        if let Some(bad) = names.iter().find(|n| !repositories::is_name(n)) {
            return Err(Refused::Invalid(format!("{bad:?} names no repository")));
        }
        let line = (!names.is_empty()).then(|| repositories::line(names));
        Ok(with_line(body, repositories::LINE_NAME, line))
    })
}

/// What keeps the item's way of finding the winner from working, in its lines `body`.
fn unworkable(body: &[String]) -> Option<crate::judging::Unworkable> {
    let said: Vec<&str> = body.iter().map(String::as_str).collect();
    competition::in_body(&said)?.strategy().err()
}

/// The lines under an item after a change to its competition. One that leaves nobody to cast a vote,
/// or the Coordinator casting one, is refused; what could not work before is no reason to.
fn checked(was: &[String], now: Vec<String>) -> Result<Vec<String>, Refused> {
    match unworkable(&now) {
        Some(why) if unworkable(was).as_ref() != Some(&why) => {
            Err(Refused::Invalid(why.to_string()))
        }
        _ => Ok(now),
    }
}

fn compete(text: &str, id: &str, to: &competition_edit::Change) -> Result<String, Refused> {
    with_body(text, id, |body| {
        checked(
            body,
            competition_edit::changed(body, to).map_err(Refused::Invalid)?,
        )
    })
}

fn agent(text: &str, line: &agent_edit::Line, words: &str) -> Result<String, Refused> {
    let next = agent_edit::set(text, line, words)?;
    if let agent_edit::Line::Judge { item, .. } = line {
        let body = |text: &str| {
            let lines = Lines::of(text);
            lines
                .find(item)
                .map_or_default(|r| lines.all[r.start + 1..r.end].to_vec())
        };
        checked(&body(text), body(&next))?;
    }
    Ok(next)
}

/// The plan with the lines of `set` said in the section about the shift: one it has is said in
/// place, a new one goes last, and empty words take it off.
pub(crate) fn change_shift_lines(text: &str, set: &[ShiftLine]) -> Result<String, Refused> {
    let mut text = text.to_owned();
    for line in set {
        let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
        let found = section_at(&all, shift_choices::HEADING).and_then(|range| {
            let names = [Some(line.name), line.earlier];
            names.into_iter().flatten().find_map(|name| {
                let at = (range.start + 1..range.end)
                    .find(|at| shift_choices::said(&all[*at], name).is_some())?;
                Some((at, name))
            })
        });
        let Some((at, name)) = found else {
            if !line.words.is_empty() {
                text = add_to_shift(&text, &[format!("- {}: {}", line.name, line.words)])?;
            }
            continue;
        };
        if line.words.is_empty() {
            all.remove(at);
            text = without_empty_shift(&(all.join("\n") + "\n"));
            continue;
        }
        let was = &all[at];
        let words = shift_choices::said(was, name).unwrap_or_default();
        if words != line.words {
            let end = was.trim_end().len();
            let said = if words.is_empty() {
                end..end
            } else {
                crate::written_list::within(was, words)
            };
            let next = competition_edit::said_as(was, said, &line.words);
            all[at] = if name == line.name {
                next
            } else {
                next.replacen(name, line.name, 1)
            };
            text = all.join("\n") + "\n";
        }
    }
    Ok(text)
}

/// The plan with `lines` at the end of the section about the shift, which is added when there is
/// none.
pub(crate) fn add_to_shift(text: &str, lines: &[String]) -> Result<String, Refused> {
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let Some(range) = section_at(&all, shift_choices::HEADING) else {
        return section(text, shift_choices::HEADING, lines.join("\n").trim());
    };
    let last = range
        .clone()
        .rev()
        .find(|at| !all[*at].trim().is_empty())
        .unwrap_or(range.start);
    let mut lines = lines.to_vec();
    if last == range.start && lines.first().is_some_and(|l| !l.is_empty()) {
        lines.insert(0, String::new());
    }
    all.splice(last + 1..=last, lines);
    Ok(all.join("\n") + "\n")
}

/// The plan without a section about the shift that says nothing any more.
pub(crate) fn without_empty_shift(text: &str) -> String {
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let empty = section_at(&all, shift_choices::HEADING)
        .filter(|r| all[r.start + 1..r.end].iter().all(|l| l.trim().is_empty()));
    let Some(range) = empty else {
        return text.to_owned();
    };
    all.drain(range);
    all.join("\n") + "\n"
}

fn remove(text: &str, id: &str) -> Result<String, Refused> {
    let mut lines = Lines::of(text);
    let at = lines.place(id).ok_or(Refused::NoItem)?;
    let range = lines.items[at].1.clone();
    // The blank line that led to it goes with it.
    let start = if range.start > 0 && lines.all[range.start - 1].trim().is_empty() {
        range.start - 1
    } else {
        range.start
    };
    lines.all.drain(start..range.end);
    let mut lines = Lines::of(&lines.text());
    lines.renamed(&renaming(text, |n| match n.cmp(&at) {
        Ordering::Less => Some(n),
        Ordering::Equal => None,
        Ordering::Greater => Some(n - 1),
    }));
    Ok(lines.text())
}

/// An item's line and the lines under it, as written; `None` when the plan has no such item.
#[must_use]
pub fn item_written(text: &str, id: &str) -> Option<String> {
    let lines = Lines::of(text);
    let range = lines.find(id)?;
    Some(lines.all[range].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::item_body::{tells, template_fields};
    use super::sections::{lacks, opening_text, reads_by_shift, section_names, section_text, Lack};
    use super::*;
    use crate::judging::Strategy;

    const PLAN: &str = "# Punch List — Harbour\n\nThe contract.\n\n## Site\n\n- Stay in the harbour.\n\n## Gates\n\n<!-- Item gate. -->\n\n_None configured._\n\n## Items\n\n<!-- work goes here -->\n\n- [ ] **Light the lamp.** <!-- id: la1p -->\n  - Make it shine\n    all night.\n  - Verify: it shines.\n  - Worker: cursor\n\n- [ ] **Ring the bell.** <!-- id: be2l -->\n  - After item 1.\n  - Commit: `feat: ring`\n\n- [ ] **Paint the buoy.** <!-- id: bu3y -->\n  - After items 1 to 2.\n\n## After\n\nNotes.\n";

    fn item(text: &str, id: &str) -> String {
        item_written(text, id).expect("the item is there")
    }

    fn done(text: &str, edit: &Edit) -> String {
        apply(text, edit).expect("the edit is made")
    }

    #[test]
    fn the_files_and_the_budget_of_an_item_are_written_so_they_can_be_read_and_wrong_ones_are_not()
    {
        let change = |touches: &str, budget: &str| Edit::Change {
            id: "la1p".into(),
            title: None,
            parts: Parts {
                touches: Some(touches.to_owned()),
                budget: Some(budget.to_owned()),
                ..Parts::default()
            },
        };
        let changed = done(PLAN, &change("src/lamp.rs, docs/", "soft 30m, hard 45m"));
        let back = plan_records::plan("", &changed, None);
        assert_eq!(
            side_by_side::files(&back.items[0]),
            ["src/lamp.rs", "docs/"]
        );
        assert!(budget::parse(&punch::item_budget(&changed, "Light the lamp.")).is_ok());
        let said = parts(&back.items[0].body);
        assert_eq!(said.touches.as_deref(), Some("src/lamp.rs, docs/"));
        assert_eq!(said.budget.as_deref(), Some("soft 30m, hard 45m"));
        assert_eq!(
            said.what,
            parts(&plan_records::plan("", PLAN, None).items[0].body).what
        );
        assert_eq!(done(&changed, &change("", "")), PLAN);
        for (touches, budget) in [("the lamp", ""), ("", "about an hour")] {
            let refused = apply(PLAN, &change(touches, budget));
            assert!(
                matches!(refused, Err(Refused::Invalid(_))),
                "{touches}{budget}"
            );
        }
    }

    #[test]
    fn a_part_is_written_where_it_belongs_and_the_rest_stays_as_it_was() {
        let changed = done(
            PLAN,
            &Edit::Change {
                id: "la1p".into(),
                title: None,
                parts: Parts {
                    verify: Some("it shines\nfrom the pier".to_owned()),
                    evidence: Some("`lamp.png`".to_owned()),
                    ..Parts::default()
                },
            },
        );
        assert_eq!(item(&changed, "la1p"), "- [ ] **Light the lamp.** <!-- id: la1p -->\n  - Make it shine\n    all night.\n  - Verify: it shines\n    from the pier\n  - Evidence: `lamp.png`\n  - Worker: cursor");
        assert_eq!(
            changed.replace(&item(&changed, "la1p"), &item(PLAN, "la1p")),
            PLAN
        );
        let back = plan_records::plan("", &changed, None);
        assert_eq!(
            parts(&back.items[0].body),
            Parts {
                what: Some("- Make it shine\n  all night.".to_owned()),
                verify: Some("it shines\nfrom the pier".to_owned()),
                evidence: Some("`lamp.png`".to_owned()),
                ..Parts::default()
            }
        );

        let off = done(
            &changed,
            &Edit::Change {
                id: "la1p".into(),
                title: Some("Light both lamps".to_owned()),
                parts: Parts {
                    what: Some("Two lamps.\n- [ ] not an item".to_owned()),
                    evidence: Some(String::new()),
                    ..Parts::default()
                },
            },
        );
        assert_eq!(item(&off, "la1p"), "- [ ] **Light both lamps.** <!-- id: la1p -->\n  - Two lamps.\n  - [ ] not an item\n  - Verify: it shines\n    from the pier\n  - Worker: cursor");
        assert_eq!(plan_records::plan("", &off, None).items.len(), 3);
    }

    const CHECKED: &str = "# Punch List — Harbour\n\n## Items\n\n- [ ] **Light the lamp.** <!-- id: la1p -->\n  - Trim the wick.\n  - LINE\n  - Commit: `feat: light`\n";

    fn checked(line: &str) -> (String, Parts, bool) {
        let text = CHECKED.replace("LINE", line);
        let item = plan_records::plan("", &text, None).items.remove(0);
        let found = parts(&item.body);
        let lacking = !found.verify.as_deref().is_some_and(tells);
        (text, found, lacking)
    }

    #[test]
    fn every_way_to_say_how_an_item_is_checked_is_its_verification() {
        for (line, says) in [
            ("Verify: look from the pier.", "look from the pier."),
            ("Verification: look from the pier.", "look from the pier."),
            (
                "**Verification:** look from the pier.",
                "look from the pier.",
            ),
            ("How to verify: look from the pier.", "look from the pier."),
            (
                "Verify by looking from the pier.",
                "by looking from the pier.",
            ),
            (
                "**Verify by** looking from the pier.",
                "by looking from the pier.",
            ),
            ("Verify by:\n    - looking", "by\n- looking"),
            (
                "Verification:\n\n    ```sh\n    npm test\n    ```",
                "```sh\nnpm test\n```",
            ),
        ] {
            let (text, found, lacking) = checked(line);
            assert_eq!(found.verify.as_deref(), Some(says), "{line}");
            assert_eq!(found.what.as_deref(), Some("- Trim the wick."), "{line}");
            assert!(!lacking, "{line}");
            assert!(lacks(&text).contains(&Lack::Evidence(vec![1])), "{line}");
        }
    }

    #[test]
    fn an_empty_check_prose_and_code_leave_an_item_unchecked() {
        for line in [
            "Verify:",
            "Verify: <!-- how -->",
            "Verify: <the command>",
            "Verification: TBD",
            "Verification: —",
            "Verify by",
            "Verify by: ...",
            "Verify the owner's address on sign-up.",
            "Verification comes with the next release.",
            "The lamp says `Verify: yes` when it is lit.",
            "`Verify by hand` is the button's label.",
            "Write this:\n\n  ```text\n  - Verify: it shines\n  ```",
            "Write this:\n\n  ~~~\n  ```\n  - Verify by looking\n  ~~~",
        ] {
            assert!(checked(line).2, "{line}");
        }
    }

    #[test]
    fn a_check_keeps_its_words_and_its_one_place_when_the_item_changes() {
        let change = |text: &str, parts: Parts| {
            done(
                text,
                &Edit::Change {
                    id: "la1p".into(),
                    title: None,
                    parts,
                },
            )
        };
        let verify = |says: &str| Parts {
            verify: Some(says.to_owned()),
            ..Parts::default()
        };
        for line in [
            "Verification: look from the pier.",
            "Verify by looking from the pier.",
            "Verify: look.\n  - Verify by asking the keeper.",
        ] {
            let (text, found, _) = checked(line);
            let evidence = Parts {
                evidence: Some("`lamp.png`".to_owned()),
                ..Parts::default()
            };
            let shown = change(&text, evidence);
            assert!(shown.contains(&format!("  - {line}\n")), "{shown}");
            // Saved again as it was read, every line stays as written.
            assert_eq!(change(&text, found), text);
        }
        let (text, ..) = checked("Verify by looking from the pier.");
        assert_eq!(
            change(&text, verify("by asking\nthe keeper")),
            CHECKED.replace("LINE", "Verify by asking\n    the keeper")
        );
        assert_eq!(
            change(&text, verify("the keeper agrees")),
            CHECKED.replace("LINE", "Verify: the keeper agrees")
        );
        // Two checks read as one part, so a change to it leaves neither behind.
        let (two, found, _) = checked("Verify: look.\n  - Verify by asking the keeper.");
        assert_eq!(
            found.verify.as_deref(),
            Some("look.\nby asking the keeper.")
        );
        let one = change(&two, verify("look.\nby asking the keeper twice."));
        assert_eq!(
            one,
            CHECKED.replace("LINE", "Verify: look.\n    by asking the keeper twice.")
        );
        assert_eq!(change(&one, verify("")), CHECKED.replace("  - LINE\n", ""));
    }

    #[test]
    fn items_move_and_go_and_what_waits_for_them_follows() {
        let moved = done(
            PLAN,
            &Edit::Move {
                id: "la1p".into(),
                place: 3,
            },
        );
        let order: Vec<String> = punch::item_ids(&moved);
        assert_eq!(order, ["be2l", "bu3y", "la1p"]);
        assert!(item(&moved, "be2l").contains("- After item 3."));
        assert!(item(&moved, "bu3y").contains("- After items 3 and 1."));
        assert!(
            moved.ends_with("\n## After\n\nNotes.\n") && moved.contains("<!-- work goes here -->")
        );

        let gone = done(PLAN, &Edit::Remove { id: "la1p".into() });
        assert_eq!(
            item(&gone, "be2l"),
            "- [ ] **Ring the bell.** <!-- id: be2l -->\n  - Commit: `feat: ring`"
        );
        assert!(item(&gone, "bu3y").contains("- After item 1."));
        assert_eq!(
            apply(PLAN, &Edit::Remove { id: "none".into() }),
            Err(Refused::NoItem)
        );
    }

    #[test]
    fn titles_that_count_the_places_go_on_counting_them() {
        let plan = PLAN
            .replace("**Light", "**1. Light")
            .replace("**Ring", "**2. Ring")
            .replace("**Paint", "**3. Paint");
        let numbers = |text: &str| -> Vec<Option<u64>> {
            plan_records::plan("", text, None)
                .items
                .iter()
                .map(|i| written_number(&i.title))
                .collect()
        };
        let moved = done(
            &plan,
            &Edit::Move {
                id: "bu3y".into(),
                place: 1,
            },
        );
        assert_eq!(punch::item_ids(&moved), ["bu3y", "la1p", "be2l"]);
        assert_eq!(numbers(&moved), [Some(1), Some(2), Some(3)]);
        assert!(item(&moved, "bu3y").contains("- After items 2 and 3."));
        let added = done(
            &plan,
            &Edit::Add {
                id: "ne4w".into(),
                title: "Sweep the pier".into(),
                parts: Parts::default(),
                place: Some(2),
            },
        );
        assert_eq!(punch::item_ids(&added), ["la1p", "ne4w", "be2l", "bu3y"]);
        assert_eq!(numbers(&added), [Some(1), Some(2), Some(3), Some(4)]);
        assert!(item(&added, "bu3y").contains("- After items 1 and 3."));
        let gone = done(&plan, &Edit::Remove { id: "la1p".into() });
        assert_eq!(numbers(&gone), [Some(1), Some(2)]);
        assert!(item(&gone, "bu3y").contains("- After item 1."));
    }

    #[test]
    fn a_number_in_a_title_that_is_no_place_stays_its_name_wherever_the_item_goes() {
        let plan = PLAN
            .replace("**Light", "**2. Light")
            .replace("**Ring", "**1. Ring")
            .replace("**Paint", "**3. Paint");
        let moved = done(
            &plan,
            &Edit::Move {
                id: "bu3y".into(),
                place: 1,
            },
        );
        assert!(item(&moved, "bu3y").contains("- After items 1 to 2."));
        let added = done(
            &plan,
            &Edit::Add {
                id: "ne4w".into(),
                title: "Sweep the pier".into(),
                parts: Parts {
                    verify: Some("it is clean".to_owned()),
                    ..Parts::default()
                },
                place: Some(1),
            },
        );
        assert_eq!(punch::item_ids(&added)[0], "ne4w");
        assert_eq!(
            item(&added, "ne4w"),
            "- [ ] **4. Sweep the pier.** <!-- id: ne4w -->\n  - Verify: it is clean"
        );
        let renamed = done(
            &plan,
            &Edit::Change {
                id: "be2l".into(),
                title: Some("Ring both bells".to_owned()),
                parts: Parts::default(),
            },
        );
        assert!(item(&renamed, "be2l").starts_with("- [ ] **1. Ring both bells.**"));
        assert!(
            item(&done(&plan, &Edit::Remove { id: "be2l".into() }), "bu3y")
                .contains("- After item 2.")
        );
    }

    #[test]
    fn where_only_some_titles_carry_a_number_what_waits_for_the_rest_follows() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **Fetch.** <!-- id: fe1h -->\n\n- [ ] **Build.** <!-- id: bu2d -->\n\n- [ ] **3. Print it.** <!-- id: pr3t -->\n\n- [ ] **Ship.** <!-- id: sh4p -->\n  - After item 2.\n";
        let to = |id: &str, place| {
            done(
                plan,
                &Edit::Move {
                    id: id.into(),
                    place,
                },
            )
        };
        let first = to("bu2d", 1);
        assert_eq!(punch::item_ids(&first), ["bu2d", "fe1h", "pr3t", "sh4p"]);
        assert!(item(&first, "sh4p").contains("- After item 1."));
        // The third place is called by the title that carries 3, so Build gets a number to be
        // waited for by; the place no other item waits for leaves its title as it is.
        let third = to("bu2d", 3);
        assert!(item(&third, "bu2d").contains("**5. Build.**"));
        assert!(item(&third, "sh4p").contains("- After item 5."));
        assert!(item(&to("fe1h", 3), "fe1h").contains("**Fetch.**"));
        let gone = done(plan, &Edit::Remove { id: "fe1h".into() });
        assert!(item(&gone, "sh4p").contains("- After item 1."));
        // A new item takes neither a title's number nor a place's.
        let added = done(
            plan,
            &Edit::Add {
                id: "ne5w".into(),
                title: "Sweep".into(),
                parts: Parts::default(),
                place: None,
            },
        );
        assert!(item(&added, "ne5w").contains("**5. Sweep.**"));
    }

    #[test]
    fn gates_and_sections_change_on_their_own() {
        let set = |text: &str, commands: &[&str]| {
            done(
                text,
                &Edit::Gates {
                    commands: commands.iter().map(|c| (*c).to_owned()).collect(),
                },
            )
        };
        let gated = set(PLAN, &["npm test", "npm run lint"]);
        assert_eq!(
            section_text(&gated, "Gates").unwrap(),
            "<!-- Item gate. -->\n\n- `npm test`\n- `npm run lint`"
        );
        assert_eq!(set(&gated, &[]), PLAN);
        let edit = |heading: &str, text: &str| Edit::Section {
            heading: heading.into(),
            text: text.into(),
            rename: None,
        };
        let site = done(PLAN, &edit("site", "- Stay ashore."));
        assert_eq!(site, PLAN.replace("Stay in the harbour", "Stay ashore"));
        let added = done(PLAN, &edit("Tides", "- Watch them."));
        assert_eq!(section_names(&added), ["Site", "Tides", "Gates"]);
        assert_eq!(done(&added, &edit("Tides", "")), PLAN);
        assert!(matches!(
            apply(PLAN, &edit("Items", "x")),
            Err(Refused::Invalid(_))
        ));
        assert!(matches!(
            apply(PLAN, &edit("Site", "## Items")),
            Err(Refused::Invalid(_))
        ));
    }

    #[test]
    fn a_section_is_renamed_moved_and_the_opening_changed_and_the_rest_stays() {
        let edit = |heading: &str, text: &str| Edit::Section {
            heading: heading.into(),
            text: text.into(),
            rename: None,
        };
        let opened = done(
            PLAN,
            &Edit::Opening {
                text: "The harbour at night.".into(),
            },
        );
        assert_eq!(opening_text(&opened), "The harbour at night.");
        assert_eq!(opened.lines().next(), PLAN.lines().next());
        assert_eq!(
            section_text(&opened, "Site").as_deref(),
            Some("- Stay in the harbour.")
        );
        assert_eq!(
            opened.replace("The harbour at night.", "The contract."),
            PLAN
        );
        let renamed = done(
            PLAN,
            &Edit::Section {
                heading: "Site".into(),
                text: "- Stay in the harbour.".into(),
                rename: Some("Harbour".into()),
            },
        );
        assert_eq!(section_names(&renamed), ["Harbour", "Gates"]);
        assert_eq!(
            section_text(&renamed, "Harbour").as_deref(),
            Some("- Stay in the harbour.")
        );
        assert!(renamed.contains("## After\n\nNotes.\n"));
        let moved = done(
            PLAN,
            &Edit::MoveSection {
                heading: "Gates".into(),
                place: 1,
            },
        );
        assert_eq!(section_names(&moved), ["Gates", "Site"]);
        let back = done(
            &moved,
            &Edit::MoveSection {
                heading: "Gates".into(),
                place: 2,
            },
        );
        assert_eq!(back, PLAN);
        let apart = "# Harbour\n\n## Site\n\nStay.\n\n## Gates\n\n- `true`\n";
        assert_eq!(
            apply(
                apart,
                &Edit::MoveSection {
                    heading: "Gates".into(),
                    place: 1,
                }
            )
            .ok(),
            Some("# Harbour\n\n## Gates\n\n- `true`\n\n## Site\n\nStay.\n\n".to_owned())
        );
        assert_eq!(section_text(&moved, "Site"), section_text(PLAN, "Site"));
        assert_eq!(section_text(&moved, "Gates"), section_text(PLAN, "Gates"));
        assert!(matches!(
            apply(PLAN, &edit("Items", "x")),
            Err(Refused::Invalid(_))
        ));
        assert!(matches!(
            apply(
                PLAN,
                &Edit::Section {
                    heading: "Site".into(),
                    text: "- Stay in the harbour.".into(),
                    rename: Some("Gates".into()),
                }
            ),
            Err(Refused::Invalid(_))
        ));
        assert!(reads_by_shift("Gates") && reads_by_shift("Shift") && reads_by_shift("Run"));
        assert!(!reads_by_shift("Site"));
        assert!(matches!(
            apply(
                PLAN,
                &Edit::Opening {
                    text: "## Site".into()
                }
            ),
            Err(Refused::Invalid(_))
        ));
        let gone = done(PLAN, &edit("Site", ""));
        assert_eq!(section_names(&gone), ["Gates"]);
        assert_eq!(section_text(&gone, "Gates"), section_text(PLAN, "Gates"));
    }

    #[test]
    fn a_template_offers_the_parts_it_lists_and_no_others() {
        let plain = "# Plain\n\n## Parts\n\n- **Title** — the line.\n- **What to build** — the words.\n\n## Example\n\n- Verify: `npm test`\n";
        assert_eq!(template_fields(plain), Vec::<&str>::new());
        let more = "# More\n\n## When to use\n\n- **Commit** is not a part here.\n\n## Parts\n\n- **Title** — the line.\n- **Commit** — the subject.\n- **How to verify** — the commands.\n  - **Evidence** — under a part, not a part.\n- **Risk** — what could break.\n- **Verification** — again.\n";
        assert_eq!(template_fields(more), ["commit", "verify"]);
        assert_eq!(template_fields("no headings at all"), Vec::<&str>::new());
    }

    #[test]
    fn an_item_is_read_as_its_sections_with_those_its_template_adds() {
        let template = "# Ours\n\n## Parts\n\n- **Title** — the line.\n- **What to build** — the words.\n- **Risk** — what could break.\n- **Verify** — the commands.\n";
        let own = template_own_parts(template);
        assert_eq!(own, ["Risk"]);
        let body: Vec<String> = [
            "  - Keep the heading.",
            "  - Cause: the export drops it.",
            "  - Builder: codex",
            "  - Repositories: api",
            "  - **risk:** an old reader",
            "    - still looks for it",
            "  - Done when:",
            "    1. The heading stays.",
            "  - Verify: `npm test`",
            "  - Rename nothing.",
        ]
        .map(str::to_owned)
        .to_vec();
        let read: Vec<(Part, String)> = item_sections(&body, &own)
            .into_iter()
            .map(|s| (s.part, s.text))
            .collect();
        assert_eq!(
            read,
            [
                (
                    Part::What,
                    "- Keep the heading.\n- Cause: the export drops it.\n- Rename nothing."
                        .to_owned()
                ),
                (
                    Part::Own("Risk".to_owned()),
                    "an old reader\n- still looks for it".to_owned()
                ),
                (Part::Verify, "`npm test`".to_owned()),
                (Part::Setup, "- Repositories: api".to_owned()),
            ]
        );
        assert_eq!(item_sections(&[], &own), []);
    }

    #[test]
    fn what_a_plan_lacks_is_named_until_it_is_there() {
        let late = PLAN.replace("After item 1.", "After items 3 and 9.");
        assert_eq!(
            lacks(&late),
            [
                Lack::Later {
                    place: 2,
                    waits_for: 3
                },
                Lack::Missing {
                    place: 2,
                    waits_for: 9
                },
                Lack::Gates,
                Lack::Evidence(vec![1, 2, 3]),
            ]
        );
        let mut whole = PLAN.to_owned();
        for id in ["la1p", "be2l", "bu3y"] {
            whole = done(
                &whole,
                &Edit::Change {
                    id: id.into(),
                    title: None,
                    parts: Parts {
                        evidence: Some("a picture".to_owned()),
                        ..Parts::default()
                    },
                },
            );
        }
        assert_eq!(
            lacks(&done(
                &whole,
                &Edit::Gates {
                    commands: vec!["npm test".into()]
                }
            )),
            []
        );
    }

    const TEAM: &str = "# Punch List — Tides\n\nWorker: claude\n\n## Shift\n\n- Checks: never\n\n## Items\n\n- [ ] **1. Read.** <!-- id: r1ad -->\n  - Read the gauges.\n  - Verify: look\n\n- [ ] **2. Plot.** <!-- id: p2lt -->\n  - Judge the colours by eye.\n";

    fn nth(text: &str, at: usize) -> plan_records::PlanItem {
        plan_records::plan("", text, None).items.remove(at)
    }

    #[test]
    fn a_competition_is_written_changed_and_taken_off_and_the_item_keeps_its_words() {
        let compete = |count, seats: &[&str], judge: Option<&str>, strategy| {
            let to = competition_edit::Change {
                strategy,
                ..competition_edit::Change::default()
            }
            .candidates(competition::Candidates {
                count,
                pace: competition::Pace::Sequential,
                seats: seats.iter().map(|s| (*s).to_owned()).collect(),
            });
            Edit::Competition {
                id: "r1ad".into(),
                to: match judge {
                    Some(words) => to.judge(competition::judge_of(words)),
                    None => to,
                },
            }
        };
        let ada = "codex as \"Ada; B\" (k3x9) without personal/pdf";
        let first = compete(
            3,
            &["", ada, ""],
            Some("claude; codex"),
            Some(Strategy::Ranked),
        );
        let text = apply(TEAM, &first).expect("written");
        let asked = nth(&text, 0).competition.expect("a competition");
        assert_eq!(asked.seats, ["", ada, ""]);
        assert_eq!(asked.pace, competition::Pace::Sequential);
        assert_eq!(asked.strategy(), Ok(Strategy::Ranked));
        assert_eq!(asked.judge.models, ["claude", "codex"]);
        let body = nth(&text, 0).body;
        assert_eq!(parts(&body).what.as_deref(), Some("- Read the gauges."));
        assert_eq!(parts(&body).verify.as_deref(), Some("look"));
        // Another number of candidates leaves the Judges and the strategy.
        let text = apply(&text, &compete(2, &["", ada], None, None)).expect("written");
        let asked = nth(&text, 0).competition.expect("a competition");
        assert_eq!((asked.count, asked.strategy()), (2, Ok(Strategy::Ranked)));
        assert!(matches!(
            apply(&text, &compete(2, &[], Some("person"), None)),
            Err(Refused::Invalid(_))
        ));
        let text = apply(&text, &Edit::NoCompetition { id: "r1ad".into() }).expect("written");
        assert_eq!(text, TEAM);
        // Words that only look like a Judge line stay the item's own.
        assert_eq!(
            parts(&nth(TEAM, 1).body).what.as_deref(),
            Some("- Judge the colours by eye.")
        );
    }

    #[test]
    fn the_plans_own_roles_are_set_and_cleared_beside_everything_else_it_says() {
        let set = |set: &[(Role, &str)]| Edit::Roles {
            set: set.iter().map(|(r, w)| (*r, (*w).to_owned())).collect(),
        };
        let ada = "cursor as \"Ada\" (k3x9)";
        let text =
            apply(TEAM, &set(&[(Role::Builder, ada), (Role::Review, "none")])).expect("written");
        assert_eq!(
            plan_records::contract_lines(&text)[..3],
            [ada.to_owned(), "none".to_owned(), String::new()]
        );
        assert!(!text.contains("Worker:"));
        let back = apply(&text, &set(&[(Role::Builder, ""), (Role::Review, "")])).expect("written");
        let text = apply(&back, &set(&[(Role::Fallback, "codex; claude")])).expect("written");
        assert_eq!(plan_records::contract_lines(&text)[2], "codex; claude");
        let shift = crate::team::Change::from_json(
            &serde_json::json!({ "coordinator": { "host": "claude" } }),
        )
        .expect("a change");
        let text = apply(&text, &shift.edit()).expect("written");
        assert_eq!(plan_records::contract_lines(&text)[2], "codex; claude");
        assert!(text.contains("- Checks: never\n"));
        assert_eq!(plan_records::plan("", &text, None).items.len(), 2);
    }

    #[test]
    fn an_item_names_the_repositories_it_works_in_or_none_for_all() {
        let to = |names: &[&str]| Edit::Repositories {
            id: "r1ad".into(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        };
        let text = apply(TEAM, &to(&["api", "web"])).expect("written");
        let body = nth(&text, 0).body;
        assert_eq!(
            repositories::named(&body),
            Some(vec!["api".to_owned(), "web".to_owned()])
        );
        assert_eq!(parts(&body).what.as_deref(), Some("- Read the gauges."));
        assert_eq!(apply(&text, &to(&[])).expect("written"), TEAM);
        assert!(matches!(
            apply(TEAM, &to(&["a b"])),
            Err(Refused::Invalid(_))
        ));
    }

    #[test]
    fn limits_shows_receipt_and_priority_are_written_and_the_rest_of_the_item_stays() {
        let plan = PLAN.replace(
            "  - Worker: cursor\n",
            "  - Evidence: `lamp.png` kind: ui\n  - Budget: soft 45m / 2M tokens, hard 1h 30m\n  - Worker: cursor\n  - Receipt: item\n  - Priority: high\n",
        );
        let change = |parts: Parts| Edit::Change {
            id: "la1p".into(),
            title: None,
            parts,
        };
        let limits = budget::parse("soft 45m / 2M tokens, hard 1h 30m").expect("reads");
        let written = done(
            &plan,
            &change(Parts {
                limits: Some(Some(limits)),
                shows: Some(Some(evidence::shows("`lamp.png` kind: ui"))),
                receipt: Some("item".into()),
                priority: Some("high".into()),
                ..Parts::default()
            }),
        );
        assert_eq!(item(&written, "la1p"), item(&plan, "la1p"));
        let changed = done(
            &plan,
            &change(Parts {
                limits: Some(Some(
                    budget::parse("soft 91s / 1501 tokens, hard 1h 1m 1s").expect("reads"),
                )),
                shows: Some(Some(evidence::Shows {
                    kinds: vec!["docs".into()],
                    words: "the log".into(),
                })),
                receipt: Some("release/notes".into()),
                priority: Some("low".into()),
                verify: Some("it shines.".into()),
                ..Parts::default()
            }),
        );
        let body = nth(&changed, 0);
        assert_eq!(
            budget::parse(&parts(&body.body).budget.expect("a budget")).map(|b| b.line()),
            Ok("91 1501 3661 -".into())
        );
        assert_eq!(
            evidence::shows(&parts(&body.body).evidence.expect("evidence")),
            evidence::Shows {
                kinds: vec!["docs".into()],
                words: "the log".into(),
            }
        );
        assert_eq!(body.receipt, "release/notes");
        assert_eq!(body.priority, "low");
        assert!(item(&changed, "la1p").contains("  - Make it shine\n    all night.\n"));
        assert!(item(&changed, "la1p").contains("  - Worker: cursor\n"));
        let cleared = done(
            &changed,
            &change(Parts {
                limits: Some(None),
                shows: Some(None),
                receipt: Some(String::new()),
                priority: Some(String::new()),
                ..Parts::default()
            }),
        );
        let gone = nth(&cleared, 0);
        assert_eq!(parts(&gone.body).budget, None);
        assert_eq!(parts(&gone.body).evidence, None);
        assert_eq!(gone.receipt, "");
        assert_eq!(gone.priority, "");
        assert!(item(&cleared, "la1p").contains("  - Worker: cursor"));
    }

    #[test]
    fn a_part_said_twice_and_limits_out_of_order_are_refused() {
        let change = |parts: Parts| Edit::Change {
            id: "la1p".into(),
            title: None,
            parts,
        };
        for parts in [
            Parts {
                budget: Some("soft 30m".into()),
                limits: Some(None),
                ..Parts::default()
            },
            Parts {
                evidence: Some("a picture".into()),
                shows: Some(None),
                ..Parts::default()
            },
            Parts {
                limits: Some(Some(budget::Budget {
                    soft: budget::Limit {
                        seconds: Some(3600),
                        tokens: None,
                    },
                    hard: budget::Limit {
                        seconds: Some(60),
                        tokens: None,
                    },
                })),
                ..Parts::default()
            },
        ] {
            assert!(matches!(
                apply(PLAN, &change(parts)),
                Err(Refused::Invalid(_))
            ));
        }
    }

    #[test]
    fn an_added_item_takes_its_limits_evidence_receipt_and_priority() {
        let limits = budget::parse("soft 45m / 2M tokens, hard 1h 30m").expect("reads");
        let added = done(
            PLAN,
            &Edit::Add {
                id: "ne4w".into(),
                title: "Sweep the pier".into(),
                parts: Parts {
                    limits: Some(Some(limits)),
                    shows: Some(Some(evidence::Shows {
                        kinds: vec!["ui".into()],
                        words: "the pier".into(),
                    })),
                    receipt: Some("item".into()),
                    priority: Some("high".into()),
                    ..Parts::default()
                },
                place: None,
            },
        );
        let new = nth(&added, 3);
        assert_eq!(new.receipt, "item");
        assert_eq!(new.priority, "high");
        assert_eq!(
            parts(&new.body).budget.as_deref(),
            Some("soft 45m / 2M tokens, hard 1h 30m")
        );
        assert_eq!(item(&added, "la1p"), item(PLAN, "la1p"));
        assert_eq!(item(&added, "be2l"), item(PLAN, "be2l"));
    }

    #[test]
    fn adding_or_taking_out_a_kind_keeps_handwritten_evidence() {
        let plan = PLAN.replace(
            "  - Verify: it shines.\n",
            "  - Verify: it shines.\n  - Evidence: see  the  lamp\n",
        );
        let change = |shows: evidence::Shows| Edit::Change {
            id: "la1p".into(),
            title: None,
            parts: Parts {
                shows: Some(Some(shows)),
                ..Parts::default()
            },
        };
        let same = done(&plan, &change(evidence::shows("see  the  lamp")));
        assert_eq!(item(&same, "la1p"), item(&plan, "la1p"));
        let both = done(
            &plan,
            &change(evidence::Shows {
                kinds: vec!["ui".into(), "docs".into()],
                words: "see  the  lamp".into(),
            }),
        );
        assert!(
            item(&both, "la1p").contains("  - Evidence: see  the  lamp kind: ui kind: docs\n"),
            "{}",
            item(&both, "la1p")
        );
        let one = done(
            &both,
            &change(evidence::Shows {
                kinds: vec!["ui".into()],
                words: "see  the  lamp".into(),
            }),
        );
        assert!(
            item(&one, "la1p").contains("  - Evidence: see  the  lamp kind: ui\n"),
            "{}",
            item(&one, "la1p")
        );
        let beside = PLAN.replace(
            "  - Verify: it shines.\n",
            "  - Verify: it shines.\n  - Evidence: see  the  lamp kind: ui\n",
        );
        let kept = done(&beside, &change(evidence::shows("see  the  lamp kind: ui")));
        assert_eq!(item(&kept, "la1p"), item(&beside, "la1p"));
        let blank = PLAN.replace(
            "  - Verify: it shines.\n",
            "  - Verify: it shines.\n  - Evidence: first line\n\n    second line\n",
        );
        let with_kind = done(
            &blank,
            &change(evidence::Shows {
                kinds: vec!["ui".into()],
                words: evidence::shows("first line\n\nsecond line").words,
            }),
        );
        assert!(
            item(&with_kind, "la1p")
                .contains("  - Evidence: first line\n\n    second line kind: ui\n"),
            "{}",
            item(&with_kind, "la1p")
        );
    }
}
