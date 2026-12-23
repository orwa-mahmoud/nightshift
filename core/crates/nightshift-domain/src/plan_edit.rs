//! Edits to a waiting plan, one at a time: an item written, changed, moved or taken out, and a
//! section of its contract. Each leaves every other line as it was, and keeps what an item waits
//! for pointing at the same item.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::agent_edit;
use crate::competition;
use crate::competition_edit;
use crate::draft::Draft;
use crate::line_ends;
use crate::plan_records::PlanItem;
use crate::punch::{self, ItemState};
use crate::worker_seats::Role;
use crate::{item_order, plan, plan_records, repositories, shift_choices, side_by_side};

const INDENT: &str = "  ";
pub(crate) const ITEMS: &str = "Items";
/// What opens and closes a code block.
const FENCES: [&str; 2] = ["```", "~~~"];

/// A line of an item that says how it is checked, what shows it, or how it is committed, by its
/// name and a colon.
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^[-*] (?:\*\*)?(?:(Verify|Verification|How to verify)|(Evidence)|(Commit))(?:\*\*)?:(?:\*\*)?[ \t]*(.*)$",
    )
    .expect("compiles")
});
/// A line of an item that says how it is checked as a sentence: `Verify by running the tests`.
static VERIFY_BY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[-*] (?:\*\*)?Verify(?:\*\*)? (by(?:\*\*)?(?::|[ \t]|$).*)$")
        .expect("compiles")
});
/// What a check says when it opens with `by`, as `VERIFY_BY` reads it.
static BY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^by(?:\*\*)?(?::|[ \t]+|$)[ \t]*").expect("compiles"));
/// What a field can hold and still say nothing: a comment, or a template's `<placeholder>`.
static SAYS_NOTHING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->|<[^<>:]*>").expect("compiles"));
/// The words a person leaves where the text is still to come.
const TO_COME: [&str; 2] = ["tbd", "todo"];
/// A line the screens show and change on its own.
static KEPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- (?:Builder|Worker|Review|Fallback|Priority|Repositories):").expect("compiles")
});
/// A part a plan item template lists under its `Parts` heading, by its name in bold.
static TEMPLATE_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[-*] \*\*([^*]+?)\*\*").expect("compiles"));
/// The heading a plan item template lists its parts under.
const PARTS_HEADING: &str = "Parts";
static LIST_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*[-*] `[^`]+`[ \t]*$").expect("compiles"));
/// What a plan says instead of its gates when it has none.
const NO_GATES: &str = "_None configured._";
static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]+)([.)] )").expect("compiles"));

/// The parts of an item a person writes: what to build, how it is checked, what shows it and how
/// it is committed. As a change, a part left out stays and an empty one is taken off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub what: Option<String>,
    pub verify: Option<String>,
    pub evidence: Option<String>,
    pub commit: Option<String>,
}

impl Parts {
    fn field(&self, name: Field) -> Option<&String> {
        match name {
            Field::Verify => self.verify.as_ref(),
            Field::Evidence => self.evidence.as_ref(),
            Field::Commit => self.commit.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Verify,
    Evidence,
    Commit,
}

impl Field {
    const ALL: [Self; 3] = [Self::Verify, Self::Evidence, Self::Commit];

    fn word(self) -> &'static str {
        match self {
            Self::Verify => "Verify",
            Self::Evidence => "Evidence",
            Self::Commit => "Commit",
        }
    }

    /// The field's name in the parts of an item the screens send and read.
    fn key(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::Evidence => "evidence",
            Self::Commit => "commit",
        }
    }
}

/// What one top-level line of an item is, with the lines that continue it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    What,
    Kept,
    Field(Field),
}

#[derive(Debug, Clone)]
struct Bullet {
    kind: Kind,
    lines: Vec<String>,
    /// The same lines as they stand in the plan; none for a bullet that is written now.
    written: Vec<String>,
}

impl Bullet {
    /// The bullet as the plan holds it, a new one behind `lead`.
    fn in_plan(&self, lead: &str) -> Vec<String> {
        if !self.written.is_empty() {
            return self.written.clone();
        }
        self.lines
            .iter()
            .map(|l| {
                if l.trim().is_empty() {
                    String::new()
                } else {
                    format!("{lead}{l}")
                }
            })
            .collect()
    }
}

/// The spaces an item's own lines open with.
fn lead_of(body: &[String]) -> &str {
    body.iter()
        .find(|l| !l.trim().is_empty())
        .map_or(INDENT, |l| &l[..l.len() - l.trim_start().len()])
}

/// An item's lines without the indentation they share.
fn dedented(body: &[String]) -> Vec<String> {
    let shared = body
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    body.iter()
        .map(|l| l.get(shared..).unwrap_or(l.trim_start()).to_owned())
        .collect()
}

/// The field a bullet's first line opens and what that line says of it; `None` for any other line.
fn field_on(line: &str) -> Option<(Field, String)> {
    if let Some(c) = VERIFY_BY.captures(line) {
        let rest = BY.replace(&c[1], "");
        return Some((Field::Verify, format!("by {rest}").trim().to_owned()));
    }
    let c = FIELD.captures(line)?;
    let field = Field::ALL
        .into_iter()
        .zip(1..)
        .find_map(|(field, group)| c.get(group).map(|_| field))?;
    Some((field, c[4].to_owned()))
}

/// The parts of an item a form writes on lines of their own that the plan item `template` lists
/// under its `Parts` heading, in its order, by the keys of [`Parts`]: `verify`, `evidence`,
/// `commit`. A part named as an item writes its line (`Verify`, `Verification`, `How to verify`,
/// `Evidence`, `Commit`) counts; title, what to build and any other part do not.
#[must_use]
pub fn template_fields(template: &str) -> Vec<&'static str> {
    let listed = section_text(template, PARTS_HEADING).unwrap_or_default();
    let mut out = Vec::new();
    for line in listed.lines() {
        let Some(name) = TEMPLATE_PART.captures(line).map(|c| c[1].trim().to_owned()) else {
            continue;
        };
        let field = field_on(&format!("- {name}:")).map(|(field, _)| field.key());
        if let Some(key) = field.filter(|key| !out.contains(key)) {
            out.push(key);
        }
    }
    out
}

/// Whether what a field says tells a person anything: a comment, a placeholder, a lone `by` or a
/// mark that the text is still to come does not.
fn tells(text: &str) -> bool {
    let text = SAYS_NOTHING.replace_all(text, "");
    let said = BY.replace(text.trim(), "");
    let words = said.trim_matches(|c: char| !c.is_alphanumeric());
    !words.is_empty() && !TO_COME.iter().any(|w| words.eq_ignore_ascii_case(w))
}

/// Whether a line, with or without its bullet, is an instruction that says how work is checked.
#[must_use]
pub fn names_a_check(line: &str) -> bool {
    let text = line.trim_start();
    let text = text
        .strip_prefix("- ")
        .or_else(|| text.strip_prefix("* "))
        .unwrap_or(text);
    field_on(&format!("- {}", text.trim_start()))
        .is_some_and(|(field, says)| field == Field::Verify && tells(&says))
}

/// An item's lines as its bullets, each with the lines under it; a code block is never taken apart.
fn bullets(body: &[String]) -> Vec<Bullet> {
    let mut out: Vec<Bullet> = Vec::new();
    let mut fence: Option<&str> = None;
    let lines: Vec<&str> = body.iter().map(String::as_str).collect();
    let competes = competition::in_body(&lines).is_some();
    for (line, written) in dedented(body).into_iter().zip(body) {
        let opens = (line.starts_with("- ") || line.starts_with("* ")) && fence.is_none();
        let marks = FENCES
            .into_iter()
            .find(|f| line.trim_start().starts_with(f));
        match fence {
            None => fence = marks,
            Some(_) if marks == fence => fence = None,
            Some(_) => {}
        }
        if !opens {
            match out.last_mut() {
                Some(last) => {
                    last.lines.push(line);
                    last.written.push(written.clone());
                }
                None => out.push(Bullet {
                    kind: Kind::What,
                    lines: vec![line],
                    written: vec![written.clone()],
                }),
            }
            continue;
        }
        let kind = if KEPT.is_match(&line) || (competes && competition::is_line(&line)) {
            Kind::Kept
        } else {
            field_on(&line).map_or(Kind::What, |(field, _)| Kind::Field(field))
        };
        out.push(Bullet {
            kind,
            lines: vec![line],
            written: vec![written.clone()],
        });
    }
    out
}

fn joined(bullets: &[&Bullet]) -> String {
    bullets
        .iter()
        .flat_map(|b| b.lines.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// What a field's bullet says, its first line without the field's name.
fn said(bullet: &Bullet) -> String {
    let first = field_on(&bullet.lines[0]).map_or_default(|(_, says)| says);
    std::iter::once(first.as_str())
        .chain(
            bullet.lines[1..]
                .iter()
                .map(|l| l.strip_prefix(INDENT).unwrap_or(l)),
        )
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// What every bullet of `field` says, in order: an item can name two checks on two lines.
fn said_of(all: &[Bullet], field: Field) -> Option<String> {
    let said: Vec<String> = all
        .iter()
        .filter(|b| b.kind == Kind::Field(field))
        .map(said)
        .filter(|s| !s.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join("\n"))
}

/// What an item says under its line, without the lines the screens show on their own.
#[must_use]
pub fn body_text(body: &[String]) -> String {
    let all = bullets(body);
    joined(
        &all.iter()
            .filter(|b| b.kind != Kind::Kept)
            .collect::<Vec<_>>(),
    )
}

/// The parts of an item, each `None` where the item has none.
#[must_use]
pub fn parts(body: &[String]) -> Parts {
    let all = bullets(body);
    let what = joined(
        &all.iter()
            .filter(|b| b.kind == Kind::What)
            .collect::<Vec<_>>(),
    );
    Parts {
        what: (!what.is_empty()).then_some(what),
        verify: said_of(&all, Field::Verify),
        evidence: said_of(&all, Field::Evidence),
        commit: said_of(&all, Field::Commit),
    }
}

/// A field as its bullet: the name, then what it says, its further lines under it. A check that
/// opens with `by` is written as the sentence it is.
fn field_bullet(field: Field, text: &str) -> Bullet {
    let mut lines = text.trim().lines();
    let first = lines.next().unwrap_or_default();
    let mut all = vec![if field == Field::Verify && BY.is_match(first) {
        format!("- {} by {}", field.word(), BY.replace(first, ""))
            .trim_end()
            .to_owned()
    } else {
        format!("- {}: {first}", field.word())
    }];
    all.extend(lines.map(|l| {
        if l.trim().is_empty() {
            String::new()
        } else {
            format!("{INDENT}{l}")
        }
    }));
    Bullet {
        kind: Kind::Field(field),
        lines: all,
        written: Vec::new(),
    }
}

/// An item's lines with `to` written over them: a part that stays keeps its place and its words.
fn rewritten(body: &[String], to: &Parts) -> Vec<String> {
    let mut all = bullets(body);
    let now = parts(body).what.unwrap_or_default();
    // The same words leave the lines as their author wrote them.
    if let Some(what) = to.what.as_ref().filter(|what| what.trim() != now) {
        let at = all
            .iter()
            .position(|b| b.kind == Kind::What)
            .unwrap_or_default();
        all.retain(|b| b.kind != Kind::What);
        // The same rules as a draft's: a paragraph becomes a line of the item, so a box written in
        // it never opens another item.
        let lines = Draft::under_an_item(what);
        if !lines.is_empty() {
            all.insert(
                at.min(all.len()),
                Bullet {
                    kind: Kind::What,
                    lines: dedented(&lines),
                    written: Vec::new(),
                },
            );
        }
    }
    for field in Field::ALL {
        let Some(text) = to.field(field) else {
            continue;
        };
        // The same words leave the line as its author wrote it.
        if said_of(&all, field).is_some_and(|now| now == text.trim()) {
            continue;
        }
        let had = all.iter().position(|b| b.kind == Kind::Field(field));
        all.retain(|b| b.kind != Kind::Field(field));
        if text.trim().is_empty() {
            continue;
        }
        // Where it was, or before the first field that comes after it, or after everything else.
        let at = had.unwrap_or_else(|| {
            all.iter()
                .position(|b| matches!(b.kind, Kind::Field(f) if f > field))
                .unwrap_or_else(|| {
                    all.iter()
                        .rposition(|b| b.kind != Kind::Kept)
                        .map_or(0, |i| i + 1)
                })
        });
        all.insert(at.min(all.len()), field_bullet(field, text));
    }
    let lead = lead_of(body);
    all.iter().flat_map(|b| b.in_plan(lead)).collect()
}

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
            if let Some((_, id, title)) = punch::item_line(line) {
                *line = retitled(
                    line,
                    &title,
                    &format!("{number}. {title}"),
                    &id.unwrap_or_default(),
                );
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
    /// The new places whose item gets a number in its title, and the number: another item's title
    /// carries the number of that place, so the place names the other one.
    numbered: BTreeMap<usize, u64>,
}

/// What the items of the plan `text` are called once each is at the place `to` gives, or gone. A
/// number in a title stays its item's name wherever it goes; an item without one is called by its
/// place.
fn renaming(text: &str, to: impl Fn(usize) -> Option<usize>) -> Renamed {
    let items = plan_records::plan("", text, None).items;
    let place = |n: usize| u64::try_from(n + 1).unwrap_or(u64::MAX);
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
    /// Who builds, reviews and takes over every item that names nobody, as the contract's own
    /// lines say it; empty words take a line off.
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
    /// The text under one heading of its contract; an empty one takes the section out.
    Section {
        heading: String,
        text: String,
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
        Edit::Section { heading, text: to } => section(text, heading, to),
    }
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
    for line in rewritten(&[], parts) {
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
    block.extend(rewritten(&lines.all[range.start + 1..range.end], parts));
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
        if files.iter().any(|f| !side_by_side::is_path(f)) {
            return Err(Refused::Invalid(
                "each file an item touches is a path in the project, such as src/app.ts or docs/"
                    .into(),
            ));
        }
        let line = (!files.is_empty()).then(|| side_by_side::line(files));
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

/// Whether the line is the heading `name`.
fn is_heading(line: &str, name: &str) -> bool {
    heading(line).is_some_and(|h| h.eq_ignore_ascii_case(name))
}

/// Where the section `name` of the contract is: its heading's line and the lines under it. The
/// section about the shift itself is found under its earlier heading too.
pub(crate) fn section_at(lines: &[String], name: &str) -> Option<Range<usize>> {
    let at = |name: &str| lines.iter().position(|l| is_heading(l, name));
    let start = at(name).or_else(|| {
        name.eq_ignore_ascii_case(shift_choices::HEADING)
            .then(|| at(shift_choices::EARLIER_HEADING))?
    })?;
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |n| start + 1 + n);
    Some(start..end)
}

/// Write `to` over the words of the section at `range`; whether it had any.
fn words_replaced(all: &mut Vec<String>, range: Range<usize>, name: &str, to: &str) -> bool {
    // The words alone are written over, so the space around them stays.
    let words = range.start + 1..range.end;
    let first = words.clone().find(|at| !all[*at].trim().is_empty());
    let last = words.rev().find(|at| !all[*at].trim().is_empty());
    if let (Some(first), Some(last)) = (first, last) {
        let now = all[first..=last].join("\n");
        if now.trim() != to.trim() {
            all.splice(first..=last, to.trim().lines().map(str::to_owned));
        }
        if !is_heading(&all[range.start], name) {
            all[range.start] = format!("## {name}");
        }
        return true;
    }
    false
}

fn section(text: &str, name: &str, to: &str) -> Result<String, Refused> {
    let name = name.trim();
    if name.is_empty() || name.contains('\n') || name.eq_ignore_ascii_case(ITEMS) {
        return Err(Refused::Invalid(
            "a section needs a heading on one line, other than Items".into(),
        ));
    }
    if to
        .lines()
        .any(|l| l.starts_with("## ") || l.starts_with("# "))
    {
        return Err(Refused::Invalid(
            "a section's text holds no heading of its own level; write each section apart".into(),
        ));
    }
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut block: Vec<String> = Vec::new();
    if !to.trim().is_empty() {
        block.extend([format!("## {name}"), String::new()]);
        block.extend(to.trim().lines().map(str::to_owned));
        block.push(String::new());
    }
    if let Some(range) = section_at(&all, name).filter(|_| !block.is_empty()) {
        if words_replaced(&mut all, range, name, to) {
            return Ok(all.join("\n") + "\n");
        }
    }
    if let Some(range) = section_at(&all, name) {
        let there = &all[range.start];
        if let Some(first) = block.first_mut().filter(|_| is_heading(there, name)) {
            first.clone_from(there);
        }
        all.splice(range, block);
    } else if !block.is_empty() {
        // Before the gates, which are the last thing the contract says.
        let at = section_at(&all, "Gates")
            .or_else(|| section_at(&all, ITEMS))
            .map_or(all.len(), |r| r.start);
        all.splice(at..at, block);
    }
    Ok(all.join("\n") + "\n")
}

/// The text under one heading of the contract, trimmed; `None` when the contract has no such
/// section.
#[must_use]
pub fn section_text(text: &str, name: &str) -> Option<String> {
    let all: Vec<String> = text.lines().map(str::to_owned).collect();
    section_at(&all, name).map(|r| all[r.start + 1..r.end].join("\n").trim().to_owned())
}

/// The headings of the contract, in order, without the one its items are under.
#[must_use]
pub fn section_names(text: &str) -> Vec<String> {
    text.lines()
        .map_while(|l| (heading(l) != Some(ITEMS)).then_some(l))
        .filter_map(heading)
        .map(str::to_owned)
        .collect()
}

fn gates(text: &str, commands: &[String]) -> Result<String, Refused> {
    if let Some(bad) = commands
        .iter()
        .find(|c| c.trim().is_empty() || c.contains(['`', '\n']))
    {
        return Err(Refused::Invalid(format!(
            "a gate is one command on one line, without backticks: {bad}"
        )));
    }
    let now = section_text(text, "Gates").unwrap_or_default();
    let mut lines: Vec<String> = now.lines().map(str::to_owned).collect();
    let of_line = |l: &str| {
        LIST_ONLY.is_match(l).then(|| {
            l.trim_start()
                .trim_start_matches(['-', '*', ' ', '\t'])
                .trim()
                .trim_matches('`')
                .trim()
                .to_owned()
        })
    };
    let wanted: Vec<String> = commands.iter().map(|c| c.trim().to_owned()).collect();
    lines.retain(|l| {
        of_line(l).is_none_or(|c| wanted.contains(&c))
            && (wanted.is_empty() || l.trim() != NO_GATES)
    });
    let listed = |lines: &[String]| -> Vec<usize> {
        (0..lines.len())
            .filter(|at| of_line(&lines[*at]).is_some())
            .collect()
    };
    let slots = listed(&lines);
    for (at, command) in slots.iter().zip(&wanted) {
        if of_line(&lines[*at]).as_ref() != Some(command) {
            lines[*at] = format!("- `{command}`");
        }
    }
    for at in slots.iter().skip(wanted.len()).rev() {
        lines.remove(*at);
    }
    let mut fresh: Vec<String> = wanted
        .iter()
        .skip(slots.len())
        .map(|c| format!("- `{c}`"))
        .collect();
    if wanted.is_empty() && !lines.iter().any(|l| l.trim() == NO_GATES) {
        fresh.push(NO_GATES.to_owned());
    }
    let after = listed(&lines).last().copied();
    if let (None, false) = (after, fresh.is_empty()) {
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        if !lines.is_empty() {
            fresh.insert(0, String::new());
        }
    }
    let at = after.map_or(lines.len(), |at| at + 1);
    lines.splice(at..at, fresh);
    section(text, "Gates", &lines.join("\n"))
}

/// What a plan lacks, for a person to read; nothing here keeps it from starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lack {
    /// The open items that name nothing that shows the work.
    Evidence(Vec<usize>),
    /// The contract names no command to run.
    Gates,
    /// An open item waits for one the plan does not hold.
    Missing { place: usize, waits_for: u64 },
    /// An open item waits for one that comes after it.
    Later { place: usize, waits_for: u64 },
}

/// What the plan `text` lacks, the gravest first.
#[must_use]
pub fn lacks(text: &str) -> Vec<Lack> {
    let items = plan_records::plan("", text, None).items;
    let open: Vec<_> = items
        .iter()
        .filter(|i| i.state == ItemState::Open)
        .collect();
    let mut out = Vec::new();
    for item in &open {
        let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
        for waits_for in item_order::in_body(&body) {
            let place = item.number;
            match called(&items, waits_for) {
                None => out.push(Lack::Missing { place, waits_for }),
                Some(i) if i.state == ItemState::Open && i.number >= place => {
                    out.push(Lack::Later { place, waits_for });
                }
                Some(_) => {}
            }
        }
    }
    let without = |part: fn(Parts) -> Option<String>| -> Vec<usize> {
        open.iter()
            .filter(|i| !part(parts(&i.body)).is_some_and(|says| tells(&says)))
            .map(|i| i.number)
            .collect()
    };
    if crate::morning_read::gate_commands(text).is_empty() {
        out.push(Lack::Gates);
    }
    let unshown = without(|p| p.evidence);
    if !unshown.is_empty() {
        out.push(Lack::Evidence(unshown));
    }
    out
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
                commit: None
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
    fn a_number_in_a_title_stays_its_name_wherever_the_item_goes() {
        let plan = PLAN
            .replace("**Light", "**1. Light")
            .replace("**Ring", "**2. Ring")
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
        assert!(item(&renamed, "be2l").starts_with("- [ ] **2. Ring both bells.**"));
        assert!(
            item(&done(&plan, &Edit::Remove { id: "be2l".into() }), "bu3y")
                .contains("- After item 1.")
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
    fn a_template_offers_the_parts_it_lists_and_no_others() {
        let plain = "# Plain\n\n## Parts\n\n- **Title** — the line.\n- **What to build** — the words.\n\n## Example\n\n- Verify: `npm test`\n";
        assert_eq!(template_fields(plain), Vec::<&str>::new());
        let more = "# More\n\n## When to use\n\n- **Commit** is not a part here.\n\n## Parts\n\n- **Title** — the line.\n- **Commit** — the subject.\n- **How to verify** — the commands.\n  - **Evidence** — under a part, not a part.\n- **Risk** — what could break.\n- **Verification** — again.\n";
        assert_eq!(template_fields(more), ["commit", "verify"]);
        assert_eq!(template_fields("no headings at all"), Vec::<&str>::new());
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
            plan_records::contract_lines(&text),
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
}
