//! Waiting plans, parked decisions and the role defaults, as the app shows them, read from the
//! text of their files.

use std::fmt;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::agent_identity::Seat;
use crate::fits::titled;
use crate::own_parts;
use crate::person::{Actor, COMPUTER};
use crate::punch::{item_line, ItemState};
use crate::review_limits::Limits;
use crate::reviewers::{Agreement, Reviewers};
use crate::worker_seats::{self, Role, Who, EARLIER_BUILDER, NOBODY};

static PLAN_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#\s+Punch List\s*[\u{2014}\u{2013}:-](.*)$").expect("compiles"));
pub(crate) static ITEM_FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\s*- ({}):(.*)$", Role::any_label())).expect("compiles")
});
/// The same lines written in the contract, where they name the roles of every item: as a bullet or
/// without one, like its other lines.
pub(crate) static PLAN_FIELD: LazyLock<Regex> = LazyLock::new(|| {
    let labels = Role::any_label();
    Regex::new(&format!(
        r"^ {{0,3}}(?:[-*+]\s+)?\**({labels})\**:\**(.*?)\**$"
    ))
    .expect("compiles")
});
/// The name and the words of the line of the contract about the roles of every item, when `line` is
/// one and not the person's own words.
pub(crate) fn plan_field(line: &str) -> Option<Captures<'_>> {
    PLAN_FIELD
        .captures(line.trim_end_matches('\r'))
        .filter(|_| !own_parts::is_words(line))
}
static ITEMS_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^##[ \t]*Items[ \t]*\r?$").expect("compiles"));
/// An item's own `- Priority: High` line, which it keeps from the draft it came from.
static PRIORITY_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+- Priority:\s*(.+)$").expect("compiles"));
/// An item's own `- Receipt: <key>` line, the receipts catalog entry it is written up with.
static RECEIPT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+- Receipt:\s*(.+)$").expect("compiles"));
static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z-]*):(.*)$").expect("compiles"));
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9]+$").expect("compiles"));

/// A review seat: a host, or `none` for no review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Review {
    None,
    Seat(Seat),
}

/// Who builds, who reviews and what takes over, as a plan's lines name them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roles {
    pub worker: Option<Seat>,
    pub review: Option<Review>,
    pub fallback: Vec<Seat>,
}

/// One item of a plan and who it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    /// None until Start, or a write that needs one, gives the item its id.
    pub id: Option<String>,
    /// Its place in the list, from 1.
    pub number: usize,
    pub title: String,
    pub state: ItemState,
    /// The roles its own lines name; the plan's roles stand for the rest.
    pub roles: Roles,
    /// Its priority as its own line says it; empty when it names none.
    pub priority: String,
    /// The key of the receipt its own line names; empty when it names none.
    pub receipt: String,
    /// The competition it asks for; `None` for an item built once.
    pub competition: Option<crate::competition::Plan>,
    /// The lines under its item line, as written.
    pub body: Vec<String>,
}

/// The item as a list of items names it: its id, else its place in the list, and its title.
impl fmt::Display for PlanItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = self.number.to_string();
        f.write_str(&titled(self.id.as_deref().unwrap_or(&place), &self.title))
    }
}

impl PlanItem {
    /// Whether it is still work to do: its box is open and nobody closed it.
    #[must_use]
    pub fn is_open_work(&self) -> bool {
        let body: Vec<&str> = self.body.iter().map(String::as_str).collect();
        self.state == ItemState::Open && crate::item_closing::in_body(&body).is_none()
    }
}

/// One waiting plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub key: String,
    pub name: String,
    /// The text above `## Items`.
    pub contract: String,
    /// The roles the contract names for every item.
    pub roles: Roles,
    pub items: Vec<PlanItem>,
    /// The plan's attribution record, when it has one.
    pub record: Option<String>,
    /// When the plan was made, in UTC; `None` for a plan read from its text alone.
    pub created: Option<String>,
    /// When its own files last changed, in UTC; `None` as for `created`.
    pub updated: Option<String>,
}

impl Roles {
    /// Whether the lines name an agent, rather than leave the work to the coordinator.
    fn name_someone(&self) -> bool {
        self.worker.is_some()
            || !self.fallback.is_empty()
            || matches!(self.review, Some(Review::Seat(_)))
    }
}

/// Whether the punch list names an agent for the work still open: for every item, or for one of
/// the open ones.
#[must_use]
pub fn names_workers(markdown: &str) -> bool {
    let plan = plan("", markdown, None);
    let listed = crate::punch::items(markdown);
    plan.items.iter().enumerate().any(|(nth, item)| {
        listed
            .get(nth)
            .is_some_and(|one| crate::punch::item_is_open_work(markdown, nth, one))
            && (plan.roles.name_someone() || item.roles.name_someone())
    })
}

fn any(_: &str) -> bool {
    true
}

fn seat(spec: &str) -> Option<Who> {
    worker_seats::parse(spec, &any, &any)
}

/// Reads one `Builder:`, `Review:` or `Fallback:` line that `field` matches into `roles`.
fn apply_field(roles: &mut Roles, field: &Regex, line: &str) {
    let Some(c) = field.captures(line) else {
        return;
    };
    let value = c[2].trim_start();
    // A sentence that only opens like the line says nothing of who, and takes back no line that does.
    if matches!(&c[1], "Builder" | EARLIER_BUILDER) && seat(value).is_none() {
        return;
    }
    match &c[1] {
        "Builder" | EARLIER_BUILDER => roles.worker = seat(value).and_then(Who::seat),
        "Review" => {
            let first = worker_seats::reviewers(value, &any, &any)
                .into_iter()
                .find_map(|one| one.ok()?.seat);
            if value.trim() == NOBODY {
                roles.review = Some(Review::None);
            } else if let Some(seat) = first {
                roles.review = Some(Review::Seat(seat));
            }
        }
        "Fallback" => {
            roles.fallback = worker_seats::fallbacks(value, &any, &any)
                .into_iter()
                .filter_map(|entry| entry.ok()?.seat)
                .collect();
        }
        _ => {}
    }
}

/// The roles a contract names for every item, from its lines that start with the field.
fn contract_roles(contract: &str) -> Roles {
    let mut roles = Roles::default();
    for line in contract.lines() {
        if !own_parts::is_words(line) {
            apply_field(&mut roles, &PLAN_FIELD, line.trim_end_matches('\r'));
        }
    }
    roles
}

/// The words of the contract's own `Builder`, `Review` and `Fallback` lines, each empty when it has
/// none, as [`worker_seats::read`] gives an item's.
#[must_use]
pub fn contract_lines(markdown: &str) -> worker_seats::Specs {
    let mut out: worker_seats::Specs = Default::default();
    for line in split(markdown).0.lines() {
        if let Some(c) = plan_field(line) {
            if let Some(role) = Role::named(&c[1]) {
                c[2].trim().clone_into(&mut out[role as usize]);
            }
        }
    }
    out
}

/// The Reviewers that the words of a review line name, by number; `None` when they say nothing
/// about who. One that names only a character leaves the agent to a wider line, and reviews all the
/// same.
fn reviewers_named(said: &str) -> Option<Vec<usize>> {
    if said.trim() == NOBODY {
        return Some(Vec::new());
    }
    let named: Vec<usize> = (1..)
        .zip(worker_seats::reviewers(said, &any, &any))
        .filter_map(|(n, one)| one.is_ok().then_some(n))
        .collect();
    (!named.is_empty()).then_some(named)
}

/// The words of the last line of `role` that `field` matches and `counts` takes.
fn last_said<'a, T>(
    field: &Regex,
    lines: impl Iterator<Item = &'a str>,
    role: Role,
    counts: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    lines
        .filter_map(|line| {
            let c = field.captures(line.trim_end_matches('\r'))?;
            (Role::named(&c[1]) == Some(role)).then(|| counts(c[2].trim()))?
        })
        .last()
}

/// Who reviews the item `id`, how they agree and for how many rounds: by the item's own lines, each
/// one it does not say by the contract's.
#[must_use]
pub fn reviewers_of(markdown: &str, id: &str) -> Reviewers {
    let plan = plan("", markdown, None);
    let item = plan.items.iter().find(|i| i.id.as_deref() == Some(id));
    let said = Lines {
        own: item.map_or(&[], |i| &i.body),
        contract: &plan.contract,
    };
    let mut who = Reviewers::numbered(said.last(Role::Review, reviewers_named).unwrap_or_default());
    if who.are_several() {
        who.agreement = Agreement::parse(&said.words(Role::Reviewing));
    }
    who.limits = Limits::parse(&said.words(Role::ReviewRounds));
    who.message = said.words(Role::ReviewMessage);
    who
}

/// The lines of an item, and those of the contract that stand for what it does not say.
struct Lines<'a> {
    own: &'a [String],
    contract: &'a str,
}

impl Lines<'_> {
    /// What the last line of `role` that `counts` takes says.
    fn last<T>(&self, role: Role, counts: impl Fn(&str) -> Option<T>) -> Option<T> {
        let own = self.own.iter().map(String::as_str);
        last_said(&ITEM_FIELD, own, role, &counts).or_else(|| {
            let lines = self.contract.lines().filter(|l| !own_parts::is_words(l));
            last_said(&PLAN_FIELD, lines, role, &counts)
        })
    }

    /// The words of the last line of `role`; empty when none has any.
    fn words(&self, role: Role) -> String {
        self.last(role, |said| (!said.is_empty()).then(|| said.to_owned()))
            .unwrap_or_default()
    }
}

/// Who the contract says builds every item, when it names someone.
#[must_use]
pub fn worker_of_all(markdown: &str) -> Option<Seat> {
    contract_roles(&split(markdown).0).worker
}

/// Who an item's own lines say builds it.
#[must_use]
pub fn worker_in(body: &[&str]) -> Option<Seat> {
    let mut roles = Roles::default();
    for line in body {
        apply_field(&mut roles, &ITEM_FIELD, line);
    }
    roles.worker
}

/// The contract above `## Items` and the lines of the Items section, when the list has one.
#[must_use]
pub fn split(markdown: &str) -> (String, Option<Vec<String>>) {
    let Some(heading) = ITEMS_HEADING.find(markdown) else {
        return (markdown.to_owned(), None);
    };
    let lines: Vec<String> = markdown[heading.end()..]
        .lines()
        .map(|l| crate::line_ends::bare(l).to_owned())
        .take_while(|l| !l.starts_with("## "))
        .collect();
    (markdown[..heading.start()].to_owned(), Some(lines))
}

fn plan_items(lines: &[String]) -> Vec<PlanItem> {
    let mut out = Vec::new();
    let mut current: Option<PlanItem> = None;
    // The lines under the item being read, which hold its competition when it asks for one.
    let mut body: Vec<&str> = Vec::new();
    let close = |current: &mut Option<PlanItem>, body: &mut Vec<&str>, out: &mut Vec<PlanItem>| {
        if let Some(mut item) = current.take() {
            item.competition = crate::competition::in_body(body);
            item.body = body.iter().map(|l| (*l).to_owned()).collect();
            out.push(item);
        }
        body.clear();
    };
    for line in lines {
        if let Some((state, id, title)) = item_line(line) {
            close(&mut current, &mut body, &mut out);
            current = Some(PlanItem {
                id,
                number: out.len() + 1,
                title,
                state,
                roles: Roles::default(),
                priority: String::new(),
                receipt: String::new(),
                competition: None,
                body: Vec::new(),
            });
        } else if !line.is_empty() && !line.starts_with(char::is_whitespace) {
            close(&mut current, &mut body, &mut out);
        } else if let Some(item) = current.as_mut() {
            apply_field(&mut item.roles, &ITEM_FIELD, line);
            if let Some(said) = PRIORITY_LINE.captures(line) {
                said[1].trim().clone_into(&mut item.priority);
            }
            // Two lines count as the first, as an agent is told it at the item's start.
            if let Some(said) = RECEIPT_LINE
                .captures(line)
                .filter(|_| item.receipt.is_empty())
            {
                said[1].trim().clone_into(&mut item.receipt);
            }
            body.push(line);
        }
    }
    close(&mut current, &mut body, &mut out);
    out
}

/// One plan file, with its record's text when it has one.
#[must_use]
pub fn plan(key: &str, markdown: &str, record: Option<String>) -> Plan {
    let (contract, lines) = split(markdown);
    let first = markdown.lines().next().unwrap_or("");
    let name = PLAN_TITLE
        .captures(first)
        .map(|c| c[1].trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| key.to_owned());
    Plan {
        key: key.to_owned(),
        name,
        roles: contract_roles(&contract),
        contract,
        items: plan_items(&lines.unwrap_or_default()),
        record,
        created: None,
        updated: None,
    }
}

/// One parked decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub shift: String,
    pub item: String,
    /// The number and the title of that item in its shift's list; `None` until it is looked up, and
    /// when the list holds no such item.
    pub item_title: Option<String>,
    /// Who answered.
    pub by: Actor,
    pub created: String,
    /// The `answered` field as written.
    pub answered: String,
    /// When it was answered, as written; empty when the record gives no time.
    pub answered_at: String,
    /// What was said with the answer, after its time.
    pub answer: String,
    /// How it stands, from its status.
    pub state: crate::decision::State,
    pub notice: bool,
    /// Whether it sits with a filed shift's records.
    pub archived: bool,
    /// The Markdown below its title.
    pub text: String,
    /// Relative to the records folder.
    pub path: String,
    pub receipt: Option<String>,
    /// Its live card, when a shift put it to the owner in the app.
    pub card: Option<crate::ask::Card>,
    /// Whether its answer came after the default had shipped.
    pub follow_up: bool,
    pub came: Came,
    /// The key of its priority; empty when none is set.
    pub priority: String,
    /// The keys of its tags.
    pub tags: Vec<String>,
    pub shift_stands: ShiftStands,
    /// Who decided; empty on a record from before this was kept.
    pub decided_by: String,
    /// How it was decided; empty when the record does not say.
    pub how: String,
    /// The agent that wrote the record; empty when none is named.
    pub recorded_by: String,
    /// The person a recorded decision was written down for; empty otherwise.
    pub for_person: String,
    /// The person who approved a decision an agent made; empty until they do.
    pub confirmed_by: String,
}

/// How a decision came to be a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    /// A question was parked for the person to answer.
    Parked,
    /// The person made it in a conversation, with no question parked before.
    Made,
}

impl Came {
    #[must_use]
    pub fn of(is_made: bool) -> Self {
        if is_made {
            Self::Made
        } else {
            Self::Parked
        }
    }

    #[must_use]
    pub fn is_made(self) -> bool {
        self == Self::Made
    }
}

/// How the shift of a decision stands. A reject of one whose shift has finished asks where the
/// correction goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftStands {
    /// Running or paused, so an answer reaches it.
    Open,
    /// Filed, ended, or its decisions held by the project after filing.
    Finished,
}

/// One decision file; `None` for one without front matter or an id.
#[must_use]
pub fn decision(path: &str, markdown: &str) -> Option<Decision> {
    let markdown = crate::line_ends::without_mark(markdown);
    let text = crate::nav::without(&markdown.replace("\r\n", "\n"));
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---\n")?;
    let fields: Vec<(String, String)> = rest[..end]
        .lines()
        .filter_map(|l| {
            FIELD
                .captures(l)
                .map(|c| (c[1].to_owned(), c[2].trim_start().to_owned()))
        })
        .collect();
    let field = |k: &str| {
        fields
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .map_or_default(|(_, v)| v.clone())
    };
    let id = Some(field("id"))
        .filter(|i| !i.is_empty())
        .or_else(|| crate::decision::file_id(path))?;
    if !ID.is_match(&id) {
        return None;
    }
    let body: Vec<&str> = rest[end + "\n---\n".len()..].split('\n').collect();
    let heading = body
        .iter()
        .position(|l| l.starts_with('#') && l[1..].starts_with(char::is_whitespace));
    let title = heading
        .map(|at| body[at].trim_start_matches('#').trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| id.clone());
    let kind = Some(field("kind"))
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| "decision".to_owned());
    let after = heading.map_or(0, |at| at + 1);
    let text = body[after.min(body.len())..].join("\n").trim().to_owned();
    let (answered_at, answer) = crate::decision::answered_parts(&field("answered"));
    let (written_by, written) = crate::decision::answered_in(markdown);
    let answer = [
        answer,
        crate::decision::said_in(&format!("\n{text}\n")),
        written,
    ]
    .into_iter()
    .find(|said| !said.is_empty())
    .unwrap_or_default();
    let notice = crate::decision::is_notice_record(&kind, &title);
    let (title, text) = crate::decision::headline(&title, &text);
    Some(Decision {
        notice,
        state: crate::decision::standing(markdown),
        archived: path.starts_with(FILED_PREFIX) || path.contains(&format!("/{FILED_PREFIX}")),
        title,
        answered_at,
        answer,
        text,
        status: field("status"),
        shift: Some(field("shift"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| field("run")),
        item: field("item"),
        by: Actor::new(
            Some(field("by"))
                .filter(|by| !by.is_empty())
                .unwrap_or(written_by),
            field(COMPUTER),
        ),
        created: field("created"),
        answered: field("answered"),
        path: path.to_owned(),
        receipt: None,
        item_title: None,
        card: field(crate::ask::UNTIL)
            .parse()
            .ok()
            .map(|until| crate::ask::Card {
                until,
                on_timeout: crate::ask::OnTimeout::parse(&field(crate::ask::ON_TIMEOUT))
                    .unwrap_or_default(),
                state: crate::ask::CardState::parse(&field(crate::ask::STATE)),
            }),
        follow_up: !field(crate::ask::FOLLOW_UP).is_empty(),
        came: Came::of(!field(crate::decision::MADE).is_empty()),
        priority: field(crate::decision::PRIORITY),
        tags: crate::decision::tags_of(&field(crate::decision::TAGS)),
        shift_stands: ShiftStands::Open,
        decided_by: field(crate::decision::DECIDED_BY),
        how: field(crate::decision::HOW),
        recorded_by: field(crate::decision::RECORDED_BY),
        for_person: field(crate::decision::FOR),
        confirmed_by: field(crate::decision::CONFIRMED_BY),
        id,
        kind,
    })
}

/// The id at the end of a receipt's file name, after its last hyphen.
#[must_use]
pub fn receipt_item_id(file_name: &str) -> Option<String> {
    let base = file_name.strip_suffix(".md").unwrap_or(file_name);
    let (_, id) = base.rsplit_once('-')?;
    (!id.is_empty() && ID.is_match(id)).then(|| id.to_owned())
}

/// Where filed shifts live, relative to the records folder.
const FILED_PREFIX: &str = "archive/";

/// The folders the shift of a decision may be in, relative to the records folder: the one the
/// decision is in, then the live one of its shift, then those of `filed` that had its name, each
/// `(name while it was live, folder)`.
#[must_use]
pub fn shift_folders(d: &Decision, filed: &[(String, String)]) -> Vec<String> {
    let own = d
        .path
        .split_once("/inbox/decisions/")
        .map(|(folder, _)| folder.to_owned());
    let named =
        (!d.shift.is_empty()).then(|| format!("{}/{}", crate::layout::SHIFTS_FOLDER, d.shift));
    let kept = filed
        .iter()
        .filter(|(name, _)| *name == d.shift)
        .map(|(_, folder)| folder.clone());
    own.into_iter().chain(named).chain(kept).collect()
}

/// The receipt that names the decision's item and belongs to its shift, a live one first;
/// `receipts` are `(item id, records-relative path)` pairs, and `filed` each filed shift's name
/// while it was live with its records-relative folder, whatever that folder is called.
#[must_use]
pub fn linked_receipt(
    d: &Decision,
    receipts: &[(String, String)],
    filed: &[(String, String)],
) -> Option<String> {
    if d.shift.is_empty() || d.item.is_empty() {
        return None;
    }
    // Each path is read with a leading `/`, so a folder at the top matches as any other. The
    // shift's receipts are in its own folder, live or filed under its name.
    let live = format!("/{}/{}/", crate::layout::SHIFTS_FOLDER, d.shift);
    let archive = format!("/{FILED_PREFIX}");
    let filed_here: Vec<String> = filed
        .iter()
        .filter(|(name, _)| *name == d.shift)
        .map(|(_, folder)| format!("/{folder}/"))
        .chain([format!("{archive}{}/", d.shift)])
        .collect();
    let mut matches: Vec<&String> = receipts
        .iter()
        .filter(|(item, path)| {
            let path = format!("/{path}");
            *item == d.item
                && (path.contains(&live) || filed_here.iter().any(|f| path.starts_with(f)))
        })
        .map(|(_, path)| path)
        .collect();
    matches.sort();
    matches
        .iter()
        .find(|p| !format!("/{p}").contains(&archive))
        .or_else(|| matches.first())
        .map(|p| (*p).clone())
}

/// The Coordinator's, Builder's and Reviewer's defaults from the rules' `agents`; a missing or
/// unreadable rules file gives three seats that name nothing. One without a host is for whichever
/// host runs.
#[must_use]
pub fn role_defaults(rules: Option<&str>) -> [Seat; 3] {
    let parsed: Option<serde_json::Value> = rules.and_then(|t| serde_json::from_str(t).ok());
    let workers = parsed
        .as_ref()
        .and_then(|v| v.get(crate::rules::AGENTS_BLOCK));
    ["coordinator", crate::shift_records::BUILDER, "reviewer"].map(|role| {
        let seat = workers.and_then(|w| w.get(role));
        Seat::of_parts(|part| {
            seat.and_then(|s| s.get(part))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{
        decision, linked_receipt, names_workers, plan, receipt_item_id, reviewers_of,
        role_defaults, Review, Seat,
    };
    use crate::reviewers::Agreement;

    #[test]
    fn a_staged_draft_shows_every_item_before_any_has_an_id() {
        let text = "# Punch List — Draft\n\n## Items\n\n- [ ] **1. Read the list.**\n  - Worker: cursor\n- [ ] **2. Read the list.**\n  - Review: none\n- [x] Third <!-- id: cc33 -->\n- [ ] **4. Read the list.**\n";
        let p = plan("draft", text, None);
        assert_eq!(
            p.items
                .iter()
                .map(|i| (i.number, i.id.as_deref(), i.title.as_str()))
                .collect::<Vec<_>>(),
            [
                (1, None, "1. Read the list."),
                (2, None, "2. Read the list."),
                (3, Some("cc33"), "Third"),
                (4, None, "4. Read the list."),
            ]
        );
        assert_eq!(
            p.items[0].roles.worker.as_ref().map(|w| w.host.as_str()),
            Some("cursor")
        );
        assert_eq!(p.items[1].roles.review, Some(Review::None));
        assert_eq!(p.items[1].roles.worker, None);
        assert_eq!(p.items[3].roles.review, None);
    }

    #[test]
    fn a_plan_reads_its_name_contract_items_and_seats() {
        let text = "# Punch List — Alpha\n\n## Contract\n\nKeep.\n\n## Items\n\n- [ ] **1. Keep.** <!-- id: aa11 -->\n  - Worker: cursor model grok effort xhigh\n  - Review: none\n  - Fallback: claude then cursor model gpt\n- [ ] Two <!-- id: bb22 -->\n\n## Notes\n- [ ] not an item <!-- id: cc33 -->\n";
        let p = plan("alpha", text, None);
        assert_eq!(p.name, "Alpha");
        assert!(!p.contract.contains("## Items"));
        assert_eq!(
            p.items.iter().map(|i| i.id.as_deref()).collect::<Vec<_>>(),
            [Some("aa11"), Some("bb22")]
        );
        assert_eq!(
            p.items[0].roles.worker,
            Some(Seat {
                connection: None,
                host: "cursor".into(),
                model: Some("grok".into()),
                effort: Some("xhigh".into())
            })
        );
        assert_eq!(p.items[0].roles.review, Some(Review::None));
        assert_eq!(p.items[0].roles.fallback.len(), 2);
    }

    #[test]
    fn an_item_with_two_receipt_lines_takes_the_first() {
        let text = "# Punch List — Alpha\n\n## Items\n\n- [ ] Keep. <!-- id: aa11 -->\n  - Receipt: short\n  - Receipt: long\n";
        let p = plan("alpha", text, None);
        assert_eq!(p.items[0].receipt, "short");
    }

    #[test]
    fn a_list_names_workers_only_for_work_still_open() {
        let list = |contract: &str, items: &str| {
            format!("# Punch List — n\n\n## Workers\n\n{contract}\n\n## Items\n\n{items}\n")
        };
        assert!(names_workers(&list("Worker: codex", "- [ ] **1. One.**")));
        assert!(names_workers(&list(
            "",
            "- [ ] **1. One.**\n  - Review: cursor"
        )));
        assert!(!names_workers(&list("Worker: codex", "- [x] **1. One.**")));
        assert!(!names_workers(&list("Review: none", "- [ ] **1. One.**")));
    }

    #[test]
    fn the_contracts_role_lines_name_who_works_every_item() {
        let text = "# Punch List — Word tools\n\n## Workers\n\nWorker: codex model gpt-6.2-sol\nFallback: cursor model composer-2.5; antigravity\nReview: cursor model composer-2.5\n\n## Items\n\n- [ ] **1. Add it.**\n  - Worker: claude\n";
        let p = plan("word-tools", text, None);
        let host = |s: Option<&Seat>| s.map(|s| s.host.clone());
        assert_eq!(host(p.roles.worker.as_ref()).as_deref(), Some("codex"));
        assert_eq!(
            p.roles.worker.as_ref().and_then(|s| s.model.as_deref()),
            Some("gpt-6.2-sol")
        );
        let fallback: Vec<_> = p.roles.fallback.iter().map(|s| s.host.as_str()).collect();
        assert_eq!(fallback, ["cursor", "antigravity"]);
        assert!(matches!(&p.roles.review, Some(Review::Seat(s)) if s.host == "cursor"));
        assert_eq!(
            host(p.items[0].roles.worker.as_ref()).as_deref(),
            Some("claude")
        );
    }

    #[test]
    fn a_decision_reads_its_front_matter_and_links_its_runs_receipt() {
        let d = decision("inbox/decisions/keep-the-name-k7qm.md", "---\nkind: decision\nrun: live\nitem: cc33\nstatus: open\n---\n# Keep the name\n\nLeave it.\n").unwrap();
        assert_eq!(
            (d.id.as_str(), d.title.as_str(), d.text.as_str(), d.notice),
            ("k7qm", "Keep the name", "Leave it.", false)
        );
        let receipts = vec![
            (
                "cc33".to_owned(),
                "archive/live/receipts/01-x-cc33.md".to_owned(),
            ),
            (
                "cc33".to_owned(),
                "archive/other/receipts/01-x-cc33.md".to_owned(),
            ),
            (
                "cc33".to_owned(),
                "shifts/live/receipts/01-x-cc33.md".to_owned(),
            ),
        ];
        assert_eq!(
            linked_receipt(&d, &receipts, &[]).as_deref(),
            Some("shifts/live/receipts/01-x-cc33.md")
        );
        // Once the shift is filed, its own archive folder holds the receipt, not another's.
        assert_eq!(
            linked_receipt(&d, &receipts[..2], &[]).as_deref(),
            Some("archive/live/receipts/01-x-cc33.md")
        );
        // A folder named by the day it was filed is the shift's all the same.
        let filed = [("live".to_owned(), "archive/2026-11-18".to_owned())];
        let by_day = [(
            "cc33".to_owned(),
            "archive/2026-11-18/receipts/01-x-cc33.md".to_owned(),
        )];
        assert_eq!(
            linked_receipt(&d, &by_day, &filed).as_deref(),
            Some("archive/2026-11-18/receipts/01-x-cc33.md")
        );
        assert_eq!(linked_receipt(&d, &by_day, &[]), None);
        assert_eq!(receipt_item_id("01-x-cc33.md").as_deref(), Some("cc33"));
        let older = decision(
            "inbox/decisions/keep-the-name-k7qm.md",
            "---\nkind: decision\nrun: live\nstatus: open\n---\n# Keep the name\n",
        )
        .unwrap();
        assert_eq!(older.decided_by, "");
        let named = decision(
            "inbox/decisions/keep-the-name-k7qm.md",
            "---\nkind: decision\nstatus: open\ndecided-by: agent\nhow: nobody-asked\nrecorded-by: Claude Code (Opus 5.6)\n---\n# Keep the name\n",
        )
        .unwrap();
        assert_eq!(
            (
                named.decided_by.as_str(),
                named.how.as_str(),
                named.recorded_by.as_str()
            ),
            ("agent", "nobody-asked", "Claude Code (Opus 5.6)")
        );
    }

    #[test]
    fn role_defaults_read_the_rules_or_stay_empty() {
        let [_, agent, _] = role_defaults(Some(
            r#"{"agents":{"builder":{"host":"cursor","model":"g"}}}"#,
        ));
        assert_eq!(agent, Seat::legacy("cursor", Some("g"), None));
        assert_eq!(role_defaults(None)[0], Seat::default());
    }

    #[test]
    fn a_review_line_counts_with_or_without_a_bullet() {
        let asks = |contract: &str, own: &str| {
            let text = format!("# Punch List — A\n\n{contract}\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n{own}");
            !reviewers_of(&text, "aa11").numbers.is_empty()
        };
        for line in [
            "Review: claude model opus",
            "- Review: claude model opus",
            "* **Review:** claude",
            "## Shift\n\n- Main: claude\n- Review: as \"Bo\" (b2b2)",
            "- Review: claude\n\n- Review: every finished item is read by somebody else.",
        ] {
            assert!(asks(line, ""), "{line}");
            assert!(!asks(line, "  - Review: none\n"), "{line}");
        }
        assert!(!asks("- Review: none", ""));
        assert!(!asks("Keep.", ""));
        assert!(asks("Keep.", "  - Review: codex\n"));
        let plan = plan("", "- Review: claude model opus\n\n## Items\n", None);
        assert!(matches!(plan.roles.review, Some(Review::Seat(s)) if s.host == "claude"));
    }

    #[test]
    fn an_item_with_reviewers_of_its_own_takes_them_and_the_way_they_agree_from_its_lines() {
        let who = |contract: &str, own: &str| {
            let text = format!("# Punch List — A\n\n{contract}\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n{own}");
            reviewers_of(&text, "aa11")
        };
        let three = "- Review: codex; claude model opus; as \"Bo; Jr\" (b2b2)";
        let plans = who(&format!("{three}\n- Reviewing: majority vote"), "");
        assert_eq!(plans.numbers, [1, 2, 3]);
        assert_eq!(plans.agreement, Ok(Agreement::Majority));
        let own = who(
            &format!("{three}\n- Reviewing: majority vote"),
            "  - Review: codex; claude\n  - Reviewing: everyone approves\n",
        );
        assert_eq!(own.numbers, [1, 2]);
        assert_eq!(own.agreement, Ok(Agreement::Everyone));
        assert_eq!(who(three, "").agreement, Ok(Agreement::Coordinator));
        assert!(who(three, "  - Reviewing: by feel\n").agreement.is_err());
        let one = who(three, "  - Review: codex\n  - Reviewing: by feel\n");
        assert_eq!(
            (one.numbers.len(), one.agreement),
            (1, Ok(Agreement::Coordinator)),
            "one has nobody to agree with"
        );
    }
}

#[cfg(test)]
mod card_tests {
    use super::decision;
    use crate::ask::{CardState, OnTimeout};

    #[test]
    fn a_decisions_text_leaves_out_the_links_around_it() {
        let file = "---\nstatus: open\n---\n# Item 25\n\nKeep both? · yes\n";
        let linked = crate::nav::set(file, "[Index](../../decisions.md)");
        let shown = |text: &str| {
            let one = decision("inbox/decisions/item-25-ab12.md", text).expect("a decision");
            (one.title, one.text)
        };
        assert_eq!(shown(&linked), shown(file));
    }

    #[test]
    fn a_decision_titled_only_by_its_item_shows_its_question() {
        let d = decision(
            "inbox/decisions/item-25-ajgp.md",
            "---\nkind: decision\nstatus: open\n---\n# Item 25\n\nWhere may a damaged record be recovered from? · default applied: only from Git\n",
        )
        .expect("a decision");
        assert_eq!(d.title, "Where may a damaged record be recovered from?");
    }

    #[test]
    fn what_was_said_is_read_from_the_answer_without_what_the_runtime_added() {
        let answered = |under: &str| {
            let text = format!("---\nkind: decision\nstatus: rejected\nby: Ana\nanswered: 2026-12-16 18:45 (UTC+04:00)\n---\n# Cap it?\n\nAt 500.\n\n## Answer\n\nrejected by Ana\n{under}");
            decision("inbox/decisions/cap-it-k1aa.md", &text)
                .unwrap()
                .answer
        };
        assert_eq!(
            answered("\nWarn when there are more.\n"),
            "Warn when there are more."
        );
        assert_eq!(answered("\nNot tonight.\n\nNext week.\n\nThe default stays in force: keep it.\n\nPut off into the draft [Cap it?](../../staging/drafts/cap-it-x1yy.md).\n"), "Not tonight.\n\nNext week.");
        assert_eq!(
            answered("\n[Harbour screens](../../staging/plans/harbour-screens.md#a1b2)\n"),
            ""
        );
        assert_eq!(answered(""), "");
    }

    #[test]
    fn the_condition_of_an_answer_is_read_from_a_file_saved_with_windows_line_ends() {
        let text = "# Cap it?\n\n## Answer\n\naccepted by Ana\n\nYes, but only at night.\n";
        assert_eq!(
            crate::decision::said_in(&text.replace('\n', "\r\n")),
            "Yes, but only at night."
        );
    }

    #[test]
    fn a_decision_reads_its_card_and_whether_its_answer_was_a_follow_up() {
        let asked = "---\nkind: decision\nstatus: answered\nby: Ana\nask-until: 1700000600\non-timeout: wait\nask-state: waiting\nfollow-up: after the default was applied\n---\n# Which store?\n";
        let d = decision("shifts/night/inbox/decisions/which-store-qq11.md", asked)
            .expect("a decision");
        let card = d.card.expect("it carries its card");
        assert_eq!(
            (card.until, card.on_timeout, card.state),
            (1_700_000_600, OnTimeout::Wait, CardState::Waiting)
        );
        assert!(d.follow_up);
        let parked = "---\nkind: decision\nstatus: open\n---\n# Which store?\n";
        let d = decision("shifts/night/inbox/decisions/which-store-qq11.md", parked)
            .expect("a decision");
        assert_eq!((d.card, d.follow_up), (None, false));
    }
}
