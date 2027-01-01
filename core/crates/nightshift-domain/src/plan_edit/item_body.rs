//! The body of a plan's item as its parts: what it says, its fields and when it is done.

use std::sync::LazyLock;

use regex::Regex;

use super::sections::section_text;
use super::INDENT;
use crate::budget::{self, Budget};
use crate::competition;
use crate::done_criteria;
use crate::draft::Draft;
use crate::evidence::Shows;
use crate::punch::FENCES;
use crate::side_by_side;
use crate::worker_seats::Role;

/// A line of an item that says how it is checked, what shows it, how it is committed, which files it
/// touches or how much it may use, by its name and a colon. The last two are read as they are
/// written, capital letter included.
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^[-*] (?:\*\*)?(?:(Verify|Verification|How to verify)|(Evidence)|(Commit)|(?-i:(Touches))|(?-i:(Budget)))(?:\*\*)?:(?:\*\*)?[ \t]*(.*)$",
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
    let roles = Role::any_label();
    Regex::new(&format!("^- (?:{roles}|Priority|Receipt|Repositories):")).expect("compiles")
});

/// A line that says who works an item.
static WHO_WORKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^- (?:{}):", Role::any_label())).expect("compiles"));

/// A part a plan item template lists under its `Parts` heading, by its name in bold.
static TEMPLATE_PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[-*] \*\*([^*]+?)\*\*").expect("compiles"));

/// A top-level line of an item that opens a part of its own: the part's name, in bold or not, and
/// a colon.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[-*] (?:\*\*)?([^:*]+?)(?:\*\*)?:(?:\*\*)?[ \t]*(.*)$").expect("compiles")
});

/// The parts every template lists that an item writes with no name of their own.
const UNNAMED_PARTS: [&str; 2] = ["Title", "What to build"];

/// The heading a plan item template lists its parts under.
const PARTS_HEADING: &str = "Parts";

pub(super) static LIST_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[ \t]*[-*] `[^`]+`[ \t]*$").expect("compiles"));

/// The parts of an item a person writes: what to build, how it is checked, what shows it, how it is
/// committed, the files it touches and how much it may use. As a change, a part left out stays and an empty one is taken off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub what: Option<String>,
    pub verify: Option<String>,
    pub evidence: Option<String>,
    /// The Evidence line by its parts, in place of `evidence`; `Some(None)` takes the line off.
    pub shows: Option<Option<Shows>>,
    pub commit: Option<String>,
    pub touches: Option<String>,
    pub budget: Option<String>,
    /// The Budget line as numbers, in place of `budget`; `Some(None)` takes the line off.
    pub limits: Option<Option<Budget>>,
    /// A key of the receipts catalog; empty takes the line off.
    pub receipt: Option<String>,
    /// A key of the priorities catalog; empty takes the line off.
    pub priority: Option<String>,
}

impl Parts {
    fn field(&self, name: Field) -> Option<&String> {
        match name {
            Field::Verify => self.verify.as_ref(),
            Field::Evidence => self.evidence.as_ref(),
            Field::Commit => self.commit.as_ref(),
            Field::Touches => self.touches.as_ref(),
            Field::Budget => self.budget.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Field {
    Verify,
    Evidence,
    Commit,
    Touches,
    Budget,
}

impl Field {
    const ALL: [Self; 5] = [
        Self::Verify,
        Self::Evidence,
        Self::Commit,
        Self::Touches,
        Self::Budget,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::Verify => "Verify",
            Self::Evidence => "Evidence",
            Self::Commit => "Commit",
            Self::Touches => side_by_side::TOUCHES,
            Self::Budget => budget::LINE_NAME,
        }
    }

    /// The field's name in the parts of an item the screens send and read.
    fn key(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::Evidence => "evidence",
            Self::Commit => "commit",
            Self::Touches => "touches",
            Self::Budget => "budget",
        }
    }
}

/// What one top-level line of an item is, with the lines that continue it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    What,
    Kept,
    Field(Field),
}

#[derive(Debug, Clone)]
pub(super) struct Bullet {
    kind: Kind,
    pub(super) lines: Vec<String>,
    /// The same lines as they stand in the plan; none for a bullet that is written now.
    pub(super) written: Vec<String>,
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
pub(super) fn lead_of(body: &[String]) -> &str {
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
    Some((field, c[6].to_owned()))
}

/// The parts of an item a form writes on lines of their own that the plan item `template` lists
/// under its `Parts` heading, in its order, by the keys of [`Parts`]: `verify`, `evidence`,
/// `commit`, `touches`, `budget`. A part named as an item writes its line (`Verify`, `Verification`,
/// `How to verify`, `Evidence`, `Commit`, `Touches`, `Budget`) counts; title, what to build and any other part do not.
#[must_use]
pub fn template_fields(template: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for name in listed_parts(template) {
        if let Some(key) = field_named(&name)
            .map(Field::key)
            .filter(|key| !out.contains(key))
        {
            out.push(key);
        }
    }
    out
}

/// The names of the parts the plan item `template` lists under its `Parts` heading, in its order.
fn listed_parts(template: &str) -> Vec<String> {
    section_text(template, PARTS_HEADING)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| TEMPLATE_PART.captures(line).map(|c| c[1].trim().to_owned()))
        .collect()
}

/// The field a part of this name is.
fn field_named(name: &str) -> Option<Field> {
    field_on(&format!("- {name}:")).map(|(field, _)| field)
}

/// The parts the plan item `template` adds of its own, by the names its author gave them.
#[must_use]
pub fn template_own_parts(template: &str) -> Vec<String> {
    listed_parts(template)
        .into_iter()
        .filter(|name| {
            field_named(name).is_none()
                && !UNNAMED_PARTS.iter().any(|u| name.eq_ignore_ascii_case(u))
        })
        .collect()
}

/// Whether what a field says tells a person anything: a comment, a placeholder, a lone `by` or a
/// mark that the text is still to come does not.
pub(super) fn tells(text: &str) -> bool {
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
pub(super) fn said(bullet: &Bullet) -> String {
    let first = field_on(&bullet.lines[0]).map_or_default(|(_, says)| says);
    said_after(&first, bullet)
}

/// What a bullet says: `first`, what its first line says after its name, then the lines under it.
fn said_after(first: &str, bullet: &Bullet) -> String {
    std::iter::once(first)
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
        // A person reads and types paths; the marks around them are the plan's.
        touches: said_of(&all, Field::Touches).map(|said| said.replace('`', "")),
        budget: said_of(&all, Field::Budget),
        ..Parts::default()
    }
}

/// What one section of an item is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    What,
    /// A part its template adds, by the name the template gives it.
    Own(String),
    Verify,
    Evidence,
    Commit,
    /// The lines that say where it is worked and how urgent it is.
    Setup,
}

impl Part {
    /// The part's name as the screens read it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::What => "what",
            Self::Own(_) => "own",
            Self::Verify => Field::Verify.key(),
            Self::Evidence => Field::Evidence.key(),
            Self::Commit => Field::Commit.key(),
            Self::Setup => "setup",
        }
    }
}

/// One section of an item: which it is, and what it says, as Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub part: Part,
    pub text: String,
}

/// Whether a bullet says who builds, reviews, judges or takes over.
fn names_who_works(bullet: &Bullet) -> bool {
    let line = &bullet.lines[0];
    bullet.kind == Kind::Kept && (WHO_WORKS.is_match(line) || competition::is_line(line))
}

/// Which section a bullet belongs to and what it adds there; `own` are the names of the parts the
/// item's template adds.
fn sectioned(bullet: &Bullet, own: &[String]) -> (Part, String) {
    match bullet.kind {
        Kind::Kept | Kind::Field(Field::Touches | Field::Budget) => {
            (Part::Setup, bullet.lines.join("\n"))
        }
        Kind::Field(Field::Verify) => (Part::Verify, said(bullet)),
        Kind::Field(Field::Evidence) => (Part::Evidence, said(bullet)),
        Kind::Field(Field::Commit) => (Part::Commit, said(bullet)),
        Kind::What => NAMED
            .captures(&bullet.lines[0])
            .and_then(|c| {
                let name = own.iter().find(|n| n.eq_ignore_ascii_case(c[1].trim()))?;
                Some((Part::Own(name.clone()), said_after(&c[2], bullet)))
            })
            .unwrap_or_else(|| (Part::What, bullet.lines.join("\n"))),
    }
}

/// An item as its sections, in the order it writes them, each once, with what to build first and
/// where it is worked last. `own` are the names of the parts its template adds; a line under any other
/// name is part of what to build. Numbered `Done when:` criteria are left out: they are read on
/// their own, and so are the lines that say who works it.
#[must_use]
pub fn item_sections(body: &[String], own: &[String]) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for bullet in bullets(body) {
        let lines: Vec<&str> = bullet.lines.iter().map(String::as_str).collect();
        if !done_criteria::in_body(&lines).is_empty() || names_who_works(&bullet) {
            continue;
        }
        let (part, text) = sectioned(&bullet, own);
        let text = text.trim_end();
        if text.trim().is_empty() {
            continue;
        }
        match out.iter_mut().find(|s| s.part == part) {
            Some(section) => {
                section.text.push('\n');
                section.text.push_str(text);
            }
            None => out.push(Section {
                part,
                text: text.to_owned(),
            }),
        }
    }
    out.sort_by_key(|s| match s.part {
        Part::What => 0,
        Part::Setup => 2,
        _ => 1,
    });
    out
}

/// A part of an item that can change: one of its sections, or what stands beside them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemPart {
    /// The item's own line.
    Title,
    Section(Part),
    /// The numbered criteria under `Done when:`.
    Done,
    /// The lines that say who works it.
    Who,
}

/// A part of an item as it was and as it became.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPart {
    pub part: ItemPart,
    pub before: String,
    pub after: String,
}

/// How an item's own line opens in a view of the list, whatever its box.
const OPEN_BOX: &str = "- [ ]";

/// Every part of the item written as `text`, its own line first, each once.
fn all_parts(text: &str, own: &[String]) -> Vec<(ItemPart, String)> {
    let mut lines = text.lines().map(str::to_owned);
    let line = lines.next().unwrap_or_default();
    let title = line
        .strip_prefix(OPEN_BOX)
        .unwrap_or(&line)
        .replace("**", "");
    let body: Vec<String> = lines.collect();
    let mut out = vec![(ItemPart::Title, title.trim().to_owned())];
    for bullet in bullets(&body) {
        let lines: Vec<&str> = bullet.lines.iter().map(String::as_str).collect();
        let (part, text) = if !done_criteria::in_body(&lines).is_empty() {
            (ItemPart::Done, bullet.lines.join("\n"))
        } else if names_who_works(&bullet) {
            (ItemPart::Who, bullet.lines.join("\n"))
        } else {
            let (part, text) = sectioned(&bullet, own);
            (ItemPart::Section(part), text)
        };
        let text = text.trim_end();
        if text.trim().is_empty() {
            continue;
        }
        match out.iter_mut().find(|(known, _)| *known == part) {
            Some((_, said)) => {
                said.push('\n');
                said.push_str(text);
            }
            None => out.push((part, text.to_owned())),
        }
    }
    out
}

/// The parts that differ between the texts `before` and `after` of one item, in the order it has them
/// now, then those it lost. `own` are the names of the parts its template adds. None when only the
/// order of its lines or the space between them is another one.
#[must_use]
pub fn changed_parts(before: &str, after: &str, own: &[String]) -> Vec<ChangedPart> {
    let (was, is) = (all_parts(before, own), all_parts(after, own));
    let said = |all: &[(ItemPart, String)], part: &ItemPart| {
        all.iter()
            .find(|(known, _)| known == part)
            .map_or_default(|(_, text)| text.clone())
    };
    let lost = was
        .iter()
        .filter(|(part, _)| !is.iter().any(|(p, _)| p == part));
    is.iter()
        .chain(lost)
        .map(|(part, _)| ChangedPart {
            part: part.clone(),
            before: said(&was, part),
            after: said(&is, part),
        })
        .filter(|changed| changed.before != changed.after)
        .collect()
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
pub(super) fn rewritten(body: &[String], to: &Parts) -> Vec<String> {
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
