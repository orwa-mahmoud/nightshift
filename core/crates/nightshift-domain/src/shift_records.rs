//! A shift's records as the app shows them: its id, its items, tokens and models, time, snags,
//! messages, shift log and state, read from the text of its files.

use std::sync::LazyLock;

use regex::Regex;

use crate::agent_identity::Seat;
use crate::carry::{self, Reference};
use crate::item_closing::Closing;
use crate::plan_records::{worker_in, worker_of_all};
use crate::punch::{item_line, shift_name, ItemState};
use crate::shift_timeline::instant;

/// The mark between a filed shift's archive folder and its name, `2026-11-18~export-notes`. Neither
/// holds it, so the two come apart again without looking at the disk.
pub const FILED_SEPARATOR: char = '~';

/// A shift's own name as `naming` writes one, in any script, and an archive folder's.
const NAME: &str = r"[\p{L}\p{N}--[A-Z]][\p{L}\p{N}\p{Mn}\p{Mc}\-&&[^A-Z]]*";
const FOLDER: &str = r"[\p{L}\p{N}][\p{L}\p{N}\p{Mn}\p{Mc}._-]*";
static LIVE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{NAME}$")).expect("compiles"));
static FILED_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^({FOLDER})~({NAME})$")).expect("compiles"));
static AGENT_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+)-([a-z]+[0-9]*)-([a-z0-9]+)$").expect("compiles"));
static AGENT_DIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([a-z]+[0-9]*)-([a-z0-9]+)$").expect("compiles"));
static ARCHIVE_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{FOLDER}$")).expect("compiles"));
static LEADING_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{4}-[0-9]{2}-[0-9]{2})(-|$)").expect("compiles"));
static NUMBERED_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]+)\. (.+)$").expect("compiles"));
static RECEIPT_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-([a-z0-9]+)$").expect("compiles"));
static SESSION_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\S+)\s+([0-9]+)\s+([0-9]+)\s+([0-9]+)\s+").expect("compiles"));
static PAUSED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bpaused=([0-9]+)\b").expect("compiles"));
static SESSION_RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:shift|run)=(\S+)").expect("compiles"));
static MESSAGE_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^##\s+(Owner|Agent|Worker)\s+·\s(.+)$").expect("compiles"));

/// Where a shift is: in the live `shifts/` folder, or filed in its own folder under `archive/`. The
/// archive folder is named as the project's layout names it: a date, the shift's name, the date
/// and the name, or `shift-<id>`, each with `-shift-N` for a repeat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShiftId {
    Live { name: String },
    Filed { archive: String, name: String },
}

impl ShiftId {
    /// The shift's folder name, which `ns --shift` takes.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Live { name } | Self::Filed { name, .. } => name,
        }
    }
}

/// A shift id the app gave out; `None` for anything else.
#[must_use]
pub fn parse_shift_id(id: &str) -> Option<ShiftId> {
    if let Some(c) = FILED_ID.captures(id) {
        return Some(ShiftId::Filed {
            archive: c[1].to_owned(),
            name: c[2].to_owned(),
        });
    }
    LIVE_NAME.is_match(id).then(|| ShiftId::Live {
        name: id.to_owned(),
    })
}

/// Whether `name` can be a shift folder's name.
#[must_use]
pub fn is_shift_name(name: &str) -> bool {
    LIVE_NAME.is_match(name)
}

/// Whether `name` can be an archive folder's name, whatever layout named it.
#[must_use]
pub fn is_archive_folder(name: &str) -> bool {
    ARCHIVE_FOLDER.is_match(name)
}

/// The date an archive folder's name opens with, when it opens with one: `2026-11-28` for
/// `2026-11-28-review-history-shift-2`, none for `review-history` or `shift-a11ce001`.
#[must_use]
pub fn archive_date(folder: &str) -> Option<&str> {
    LEADING_DATE
        .captures(folder)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

/// The id of the shift `name`, filed in the archive folder `archive` when it was.
#[must_use]
pub fn listed_shift_id(archive: Option<&str>, name: &str) -> String {
    archive.map_or_else(
        || name.to_owned(),
        |a| format!("{a}{FILED_SEPARATOR}{name}"),
    )
}

/// The role word of an item's Builder; with a number, the Builder of that candidate.
pub const BUILDER: &str = "builder";
/// The role word of an item's Reviewer; with a number from 2, that of a later review.
pub const REVIEW: &str = "review";
/// The role word of a competition's Judge, always with its number.
pub const JUDGE: &str = "judge";
/// The word layout 3 gave an item's Builder.
const LAYOUT_3_BUILDER: &str = "helper";
/// The word layout 3 gave the Builder of one candidate, with its number.
const LAYOUT_3_CANDIDATE: &str = "attempt";

/// What an agent works as, beside its shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRole {
    Builder,
    /// The Reviewer of an item, by which of its reviews it makes, counted from 1.
    Review(u32),
    /// The Builder of one candidate in an item's competition, counted from 1.
    Candidate(u32),
    /// A Judge of an item's competition, counted from 1.
    Judge(u32),
}

impl AgentRole {
    /// The role as an agent's folder and name spell it: `builder` for the Builder of an item,
    /// `builder<n>` for the Builder of candidate `n`, `review` for the first review and `review<n>`
    /// for a later one, and `judge<n>`.
    #[must_use]
    pub fn word(self) -> String {
        match self {
            Self::Builder => BUILDER.to_owned(),
            Self::Review(1) => REVIEW.to_owned(),
            Self::Review(n) => format!("{REVIEW}{n}"),
            Self::Candidate(n) => format!("{BUILDER}{n}"),
            Self::Judge(n) => format!("{JUDGE}{n}"),
        }
    }

    /// The number of the candidate a Builder makes, or of a Judge; `None` for an item's only
    /// Builder and its Reviewer.
    #[must_use]
    pub fn number(self) -> Option<u32> {
        match self {
            Self::Candidate(n) | Self::Judge(n) => Some(n),
            Self::Builder | Self::Review(_) => None,
        }
    }

    /// Whether the role reads the work of others and changes none of it.
    #[must_use]
    pub fn reads_only(self) -> bool {
        matches!(self, Self::Review(_) | Self::Judge(_))
    }

    /// The role a folder or an agent's record names.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        if !crate::layout::agent_role_ok(word) {
            return None;
        }
        let number = |prefix: &str| word.strip_prefix(prefix).and_then(|n| n.parse().ok());
        match word {
            BUILDER => Some(Self::Builder),
            REVIEW => Some(Self::Review(1)),
            _ => number(BUILDER)
                .map(Self::Candidate)
                .or_else(|| number(REVIEW).map(Self::Review))
                .or_else(|| number(JUDGE).map(Self::Judge)),
        }
    }

    /// The role a layout-3 folder or record names: `helper`, `review`, `attempt<n>` or
    /// `judge<n>`. Read only to carry a project into the current layout.
    #[must_use]
    pub fn from_layout_3(word: &str) -> Option<Self> {
        let number = |prefix: &str| {
            word.strip_prefix(prefix)
                .filter(|n| crate::layout::agent_number_ok(n))
                .and_then(|n| n.parse().ok())
        };
        match word {
            LAYOUT_3_BUILDER => Some(Self::Builder),
            REVIEW => Some(Self::Review(1)),
            _ => number(LAYOUT_3_CANDIDATE)
                .map(Self::Candidate)
                .or_else(|| number(JUDGE).map(Self::Judge)),
        }
    }
}

/// The shift, the role and the item an agent's name is made of.
type AgentParts = (String, AgentRole, String);

/// An agent's name, `<shift>-<role>-<item>`, taken apart. A record or a link written before layout 4
/// names the role in that layout's word, and is the same agent.
#[must_use]
pub fn agent_name_parts(name: &str) -> Option<AgentParts> {
    let c = AGENT_NAME.captures(name)?;
    let role = AgentRole::from_word(&c[2]).or_else(|| AgentRole::from_layout_3(&c[2]))?;
    is_shift_name(&c[1]).then(|| (c[1].to_owned(), role, c[3].to_owned()))
}

/// An agent's folder name under the `helpers/` of a shift that stays as layout 3 filed it, taken
/// apart.
#[must_use]
pub fn layout_3_dir_parts(dir: &str) -> Option<(AgentRole, String)> {
    let c = AGENT_DIR.captures(dir)?;
    Some((AgentRole::from_layout_3(&c[1])?, c[2].to_owned()))
}

/// An agent's folder name under its shift's `agents/`, `<role>-<item>`, taken apart.
#[must_use]
pub fn agent_dir_parts(dir: &str) -> Option<(AgentRole, String)> {
    let c = AGENT_DIR.captures(dir)?;
    Some((AgentRole::from_word(&c[1])?, c[2].to_owned()))
}

/// An agent's name.
#[must_use]
pub fn agent_name(shift: &str, role: AgentRole, item: &str) -> String {
    format!("{shift}-{}-{item}", role.word())
}

/// An evidence file's id: its run-relative path in one URL segment.
#[must_use]
pub fn evidence_file_id(run_relative: &str) -> String {
    run_relative.replace('/', &FILED_SEPARATOR.to_string())
}

/// The name the records give Cursor.
const CURSOR: &str = "cursor";

/// Tokens as the usage segments record them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
    pub reasoning: u64,
}

impl Tokens {
    fn from_field(field: &str) -> Self {
        let mut t = Self::default();
        for part in field.split(',') {
            let Some((key, raw)) = part.split_once('=') else {
                continue;
            };
            let Ok(n) = raw.parse::<u64>() else { continue };
            match key {
                "input" => t.input = n,
                "cache_write" => t.cache_write = n,
                "cache_read" => t.cache_read = n,
                "output" => t.output = n,
                "reasoning" => t.reasoning = n,
                _ => {}
            }
        }
        t
    }

    /// What `host` recorded in `fields`, with the text read from the cache or written to it taken out
    /// of the input. Cursor's editor counts that text in its input, and reports no reasoning;
    /// its command line, like the other hosts, reports the input without it.
    #[must_use]
    pub fn recorded(host: &str, fields: &str) -> Self {
        let mut t = Self::from_field(fields);
        let cached = t.cache_read + t.cache_write;
        if host == CURSOR && crate::usage::field(fields, "reasoning").is_none() && t.input >= cached
        {
            t.input -= cached;
        }
        t
    }

    /// The figures as the records write them, `input=3,output=5` for one.
    #[must_use]
    pub fn text(self) -> String {
        let figures = self.named().map(|(name, n)| format!("{name}={n}"));
        figures.join(",")
    }

    /// The figures `text` names, one it leaves out as none; `None` when a part of it is no figure.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let known = Self::default().named().map(|(name, _)| name);
        let is_figure = |part: &str| {
            part.split_once('=')
                .is_some_and(|(name, n)| known.contains(&name) && n.parse::<u64>().is_ok())
        };
        text.split(',')
            .all(is_figure)
            .then(|| Self::from_field(text))
    }

    /// What is left of these once `start` is taken off, never below zero.
    #[must_use]
    pub fn spent_since(self, start: Self) -> Self {
        Self {
            input: self.input.saturating_sub(start.input),
            cache_write: self.cache_write.saturating_sub(start.cache_write),
            cache_read: self.cache_read.saturating_sub(start.cache_read),
            output: self.output.saturating_sub(start.output),
            reasoning: self.reasoning.saturating_sub(start.reasoning),
        }
    }

    /// Each figure by the name the records give it.
    #[must_use]
    pub fn named(self) -> [(&'static str, u64); 5] {
        [
            ("input", self.input),
            ("cache_write", self.cache_write),
            ("cache_read", self.cache_read),
            ("output", self.output),
            ("reasoning", self.reasoning),
        ]
    }

    /// The smaller of both, figure by figure.
    #[must_use]
    pub fn at_most(self, other: Self) -> Self {
        Self {
            input: self.input.min(other.input),
            cache_write: self.cache_write.min(other.cache_write),
            cache_read: self.cache_read.min(other.cache_read),
            output: self.output.min(other.output),
            reasoning: self.reasoning.min(other.reasoning),
        }
    }

    /// Everything the model read and wrote. What it thought is part of what it wrote.
    #[must_use]
    pub fn whole(self) -> u64 {
        self.input + self.cache_write + self.cache_read + self.output
    }

    /// Both added up.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            input: self.input + other.input,
            cache_write: self.cache_write + other.cache_write,
            cache_read: self.cache_read + other.cache_read,
            output: self.output + other.output,
            reasoning: self.reasoning + other.reasoning,
        }
    }
}

/// A host and the model it ran.
pub type Model = (String, String);

/// What each host and model spent by the usage segments, in the order they first appear: each
/// segment's spend after its start line.
#[must_use]
pub fn spent_by_model(text: Option<&str>) -> Vec<(Model, Tokens)> {
    let mut all = Vec::<(Model, Tokens)>::new();
    for line in text.unwrap_or("").lines().filter(|l| !l.is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let col = |i: usize| cols.get(i).copied().unwrap_or("");
        let spent = Tokens::recorded(col(1), &crate::usage::sub(col(6), col(5)));
        let model = (col(1).to_owned(), col(2).to_owned());
        match all.iter_mut().find(|(known, _)| *known == model) {
            Some((_, sum)) => *sum = sum.plus(spent),
            None => all.push((model, spent)),
        }
    }
    all
}

/// What the usage segments add up to, and every host and model they name.
#[must_use]
pub fn segments(text: Option<&str>) -> (Tokens, Vec<Model>) {
    let all = spent_by_model(text);
    let tokens = all
        .iter()
        .fold(Tokens::default(), |sum, (_, spent)| sum.plus(*spent));
    let models = all
        .into_iter()
        .map(|(model, _)| model)
        .filter(|(host, model)| !host.is_empty() && !model.is_empty())
        .collect();
    (tokens, models)
}

/// The host and model a worker's result names, when it names both.
#[must_use]
pub fn worker_model(text: Option<&str>) -> Vec<Model> {
    let (mut host, mut model) = (String::new(), String::new());
    for line in text.unwrap_or("").lines() {
        match line.split_once('=') {
            Some(("host", v)) => v.trim().clone_into(&mut host),
            Some(("model", v)) => v.trim().clone_into(&mut model),
            _ => {}
        }
    }
    if host.is_empty() || model.is_empty() {
        Vec::new()
    } else {
        vec![(host, model)]
    }
}

/// One item as the app lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftItem {
    pub number: u64,
    pub id: String,
    pub title: String,
    pub state: ItemState,
    /// The draft it became when its shift was filed; `None` for one that was ticked or
    /// closed, and for one still here.
    pub moved: Option<Reference>,
    /// How it was closed without being worked; `None` for one that was not.
    pub closing: Option<Closing>,
    /// The owner marked it already done on a paused shift, so the mark can be taken back until the
    /// shift is archived.
    pub owner_marked: bool,
    /// Its own file, relative to the project; `None` in a list that is one file.
    pub path: Option<String>,
    pub receipt_id: Option<String>,
    /// The lines under its own line, as the list writes them.
    pub body: Vec<String>,
    /// Its definition of done as numbered criteria; empty for an item written as prose.
    pub criteria: Vec<String>,
    /// The competition it asks for; `None` for an item built once.
    pub competition: Option<crate::competition::Plan>,
    /// The numbers of the items it comes after, as a line under it says; empty when none does.
    pub after: Vec<u64>,
    /// Who the list says builds it; `None` when it leaves that to the coordinator.
    pub worker: Option<Seat>,
}

impl ShiftItem {
    /// Whether it stands in `state` and nobody closed it.
    #[must_use]
    pub fn stands(&self, state: ItemState) -> bool {
        self.state == state && self.closing.is_none()
    }

    /// Whether it still has work: neither ticked nor closed.
    fn is_left(&self) -> bool {
        self.state != ItemState::Ticked && self.closing.is_none()
    }

    /// How it stands on its home page: `ticked` is the word that page uses for a ticked box.
    #[must_use]
    pub fn home_state(&self, ticked: &'static str) -> &'static str {
        home_state(self.state, self.closing, self.moved.is_some(), ticked)
    }
}

/// The words a home page puts beside an item that became a draft.
pub const MOVED_TO_DRAFTS: &str = "moved to drafts";

/// How an item stands on its home page: how it was closed, else that it moved to a draft, else
/// `ticked` for a ticked box, `stopped` or `open`.
#[must_use]
pub fn home_state(
    state: ItemState,
    closing: Option<Closing>,
    moved: bool,
    ticked: &'static str,
) -> &'static str {
    if let Some(closing) = closing {
        return closing.words();
    }
    if moved {
        return MOVED_TO_DRAFTS;
    }
    match state {
        ItemState::Ticked => ticked,
        ItemState::Stopped => "stopped",
        ItemState::Open => "open",
    }
}

/// The lines of the `## Items` section, up to the next section; `None` without one.
fn items_block(markdown: &str) -> Option<Vec<&str>> {
    let mut lines = markdown.lines().map(crate::line_ends::bare);
    lines.find(|l| {
        l.strip_prefix("##")
            .is_some_and(|rest| rest.trim_matches([' ', '\t']) == "Items")
    })?;
    Some(lines.take_while(|l| !l.starts_with("## ")).collect())
}

/// The items of a punch list. Without an Items section, only numbered checkbox lines count.
#[must_use]
pub fn items(markdown: Option<&str>) -> Vec<ShiftItem> {
    let Some(markdown) = markdown else {
        return Vec::new();
    };
    let of_all = worker_of_all(markdown);
    let block = items_block(markdown);
    let sectioned = block.is_some();
    let lines = block.unwrap_or_else(|| markdown.lines().map(crate::line_ends::bare).collect());
    let mut out: Vec<ShiftItem> = Vec::new();
    // The lines under the item being read, which hold its criteria when it lists any.
    let mut body: Vec<&str> = Vec::new();
    let close = |out: &mut Vec<ShiftItem>, body: &mut Vec<&str>| {
        if let Some(last) = out.last_mut() {
            last.closing = crate::item_closing::in_body(body);
            last.owner_marked = crate::item_closing::owner_marked(body);
            last.moved = carry::reference_in(body).filter(|_| last.is_left());
            last.body = body.iter().map(|l| (*l).to_owned()).collect();
            last.criteria = crate::done_criteria::in_body(body);
            last.competition = crate::competition::in_body(body);
            last.after = crate::item_order::in_body(body);
            last.worker = worker_in(body).or_else(|| of_all.clone());
        }
        body.clear();
    };
    for line in lines {
        let Some((state, id, title)) = item_line(line) else {
            body.push(line);
            continue;
        };
        close(&mut out, &mut body);
        let numbered = NUMBERED_TITLE.captures(&title);
        if !sectioned && numbered.is_none() {
            continue;
        }
        let number = match &numbered {
            Some(c) => match c[1].parse() {
                Ok(n) => n,
                Err(_) => continue,
            },
            None => out.len() as u64 + 1,
        };
        let shown = numbered.as_ref().map_or(title.clone(), |c| c[2].to_owned());
        out.push(ShiftItem {
            number,
            id: id.unwrap_or_else(|| number.to_string()),
            title: shown,
            state,
            moved: None,
            closing: None,
            owner_marked: false,
            path: None,
            receipt_id: None,
            body: Vec::new(),
            criteria: Vec::new(),
            competition: None,
            after: Vec::new(),
            worker: None,
        });
    }
    close(&mut out, &mut body);
    out
}

/// What a punch list calls its shift: the name after `Punch List — ` in its title, else its heading.
/// `None` for a list that names none, as one titled `# Punch List`.
#[must_use]
pub fn punch_title(markdown: Option<&str>) -> Option<String> {
    let markdown = markdown?;
    let name = shift_name(markdown);
    if !name.is_empty() {
        return Some(name);
    }
    let heading = markdown.lines().find_map(|l| l.strip_prefix("# "))?.trim();
    (!heading.is_empty() && !heading.eq_ignore_ascii_case("punch list")).then(|| heading.to_owned())
}

/// The title of a shift: what its punch list names, else `folder`.
#[must_use]
pub fn title_or_folder(markdown: Option<&str>, folder: &str) -> String {
    punch_title(markdown).unwrap_or_else(|| folder.to_owned())
}

/// Link each item to its first receipt: the one whose name ends in the item's id or, for an item that
/// has none, starts with its number. Every receipt with the item it belongs to, when it belongs to one.
#[must_use]
pub fn link_receipts(
    items: &mut [ShiftItem],
    receipt_ids: &[String],
) -> Vec<(String, Option<String>)> {
    let mut links = Vec::new();
    for receipt in receipt_ids {
        let item = RECEIPT_ITEM
            .captures(receipt)
            .map(|c| c[1].to_owned())
            .into_iter()
            .chain(leading_number(receipt))
            .find(|id| items.iter().any(|i| i.id == *id));
        if let Some(id) = &item {
            if let Some(i) = items
                .iter_mut()
                .find(|i| i.id == *id && i.receipt_id.is_none())
            {
                i.receipt_id = Some(receipt.clone());
            }
        }
        links.push((receipt.clone(), item));
    }
    links
}

/// The number the name of a receipt starts with, which is the id of an item that has none of its own.
fn leading_number(receipt: &str) -> Option<String> {
    let (number, _) = receipt.split_once('-')?;
    number.parse::<u64>().ok().map(|n| n.to_string())
}

/// One session line of a receipt: whose it is, when it began and ended, and how it passed.
pub struct Session {
    /// The name the line gives after `shift=`, and that name taken apart when it is an agent's.
    run: Option<(String, Option<AgentParts>)>,
    from: Option<i64>,
    to: Option<i64>,
    working: u64,
    paused: u64,
}

/// The sessions a shift's receipts record in `lines`, its agents' among them.
#[must_use]
pub fn sessions(lines: &[&str]) -> Vec<Session> {
    lines.iter().filter_map(|line| session(line)).collect()
}

fn session(line: &str) -> Option<Session> {
    let c = SESSION_LINE.captures(line.trim())?;
    Some(Session {
        run: SESSION_RUN
            .captures(line)
            .map(|r| (r[1].to_owned(), agent_name_parts(&r[1]))),
        from: c[2].parse().ok(),
        to: c[3].parse().ok(),
        working: c[4].parse().unwrap_or(0),
        paused: PAUSED
            .captures(line)
            .and_then(|p| p[1].parse().ok())
            .unwrap_or(0),
    })
}

/// How long a shift or an agent worked and was paused, in seconds, and when its first session began
/// and its last one ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SessionTime {
    pub working: u64,
    pub paused: u64,
    pub first: Option<i64>,
    pub last: Option<i64>,
}

impl SessionTime {
    fn of<'a>(sessions: impl Iterator<Item = &'a Session>) -> Self {
        sessions.fold(Self::default(), |all, session| Self {
            working: all.working + session.working,
            paused: all.paused + session.paused,
            first: all.first.into_iter().chain(session.from).min(),
            last: all.last.max(session.to),
        })
    }

    /// What a shift worked: every session of its receipts.
    #[must_use]
    pub fn by_shift(sessions: &[Session]) -> Self {
        Self::of(sessions.iter())
    }

    /// What the agent called `name` worked: the sessions that name it, in whichever word they give
    /// its role.
    #[must_use]
    pub fn by_agent(sessions: &[Session], name: &str) -> Self {
        let parts = agent_name_parts(name);
        Self::of(sessions.iter().filter(|session| {
            session.run.as_ref().is_some_and(|(recorded, theirs)| {
                recorded == name || (theirs.is_some() && *theirs == parts)
            })
        }))
    }

    /// What an agent worked by its worker's result alone: each start with the end that follows it. A
    /// worker still running has no end yet, and is not counted.
    #[must_use]
    pub fn by_worker(result: &str) -> Self {
        let mut time = Self::default();
        let mut from = None;
        for line in result.lines() {
            match line.split_once('=') {
                Some(("started", at)) => from = instant(at),
                Some(("ended", at)) => {
                    let (Some(start), Some(end)) = (from.take(), instant(at)) else {
                        continue;
                    };
                    time.working += u64::try_from(end - start).unwrap_or(0);
                    time.first = time.first.into_iter().chain([start]).min();
                    time.last = time.last.max(Some(end));
                }
                _ => {}
            }
        }
        time
    }
}

/// Where a snag log went when its shift was filed: `Filed: <label>; <path>`.
fn filed_pointer(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("Filed:")?;
    let lead = rest.len() - rest.trim_start().len();
    let sep = rest[(lead + 1).min(rest.len())..].find(';')? + lead + 1;
    let (label, path) = (rest[..sep].trim(), rest[sep + 1..].trim());
    (!label.is_empty() && !path.is_empty()).then(|| (label.to_owned(), path.to_owned()))
}

/// A snag log's entries, the bullets after its `---` divider, each with the wrapped and indented
/// lines that belong to it, and where it was filed.
#[must_use]
pub fn snags(text: &str) -> (Vec<String>, Option<(String, String)>) {
    let filed = text
        .lines()
        .rev()
        .find_map(|line| filed_pointer(line.trim()));
    (crate::morning_read::snag_entries(text), filed)
}

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender {
    Owner,
    Worker,
}

/// A shift's messages: each `## Owner · <time>` or `## Agent · <time>` section, a heading an
/// earlier layout wrote as `## Worker`, in order.
#[must_use]
pub fn messages(text: &str) -> Vec<(Sender, String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(Sender, String, Vec<&str>)> = None;
    for line in text.lines().map(crate::line_ends::bare) {
        if let Some(c) = MESSAGE_HEADING.captures(line) {
            if let Some((who, time, lines)) = current.take() {
                out.push((who, time, lines.join("\n").trim().to_owned()));
            }
            let who = if &c[1] == "Owner" {
                Sender::Owner
            } else {
                Sender::Worker
            };
            current = Some((who, c[2].trim().to_owned(), Vec::new()));
        } else if let Some((_, _, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((who, time, lines)) = current {
        out.push((who, time, lines.join("\n").trim().to_owned()));
    }
    out
}

/// The `text` of a message as it is kept: a line that would open another message, such as one quoted
/// from this conversation, is moved in by a space and stays text.
#[must_use]
pub fn message_text(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if MESSAGE_HEADING.is_match(line.trim_end()) {
                format!(" {line}")
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// A shift log's lines, without blank lines and its title.
#[must_use]
pub fn shift_log(text: &str) -> Vec<String> {
    text.lines()
        .map(crate::line_ends::bare)
        .filter(|l| !l.trim().is_empty() && !l.starts_with("# "))
        .map(str::to_owned)
        .collect()
}

/// The finding ids a findings file names, one JSON record a line; a line that is not a record
/// with an id names none.
#[must_use]
pub fn finding_ids(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            v.get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// A shift's state, as `ns status` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftState {
    Armed,
    /// It left its work with items still to do: a live one is paused and can be resumed.
    Stopped,
    /// It is done.
    Ended,
    NotArmed,
}

/// The marker files a shift's state is read from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Markers {
    /// The stop-work order.
    pub stop: bool,
    /// The end marker.
    pub ended: bool,
    /// The armed marker.
    pub armed: bool,
}

/// Whether an item among `states` is open or halted by its budget; `None` with no item to say so.
#[must_use]
pub fn unfinished(states: impl IntoIterator<Item = ItemState>) -> Option<bool> {
    states
        .into_iter()
        .map(|s| s != ItemState::Ticked)
        .reduce(|a, b| a || b)
}

/// Whether one of a shift's `items` still has work; `None` with no item to say so.
#[must_use]
pub fn work_left(items: &[ShiftItem]) -> Option<bool> {
    items.iter().map(ShiftItem::is_left).reduce(|a, b| a || b)
}

/// A shift's state from its markers and whether its items are `unfinished`; `filed` for a shift under
/// the archive, which has ended even when it lost its markers. A session that ended says nothing
/// by itself: the shift it worked is done only when its items are.
#[must_use]
pub fn shift_state(markers: Markers, filed: bool, unfinished: Option<bool>) -> ShiftState {
    let over = markers.ended || (!markers.armed && filed);
    if (markers.stop || over) && unfinished == Some(true) {
        ShiftState::Stopped
    } else if (markers.stop || over) && unfinished == Some(false) {
        ShiftState::Ended
    } else if markers.stop {
        ShiftState::Stopped
    } else if over {
        ShiftState::Ended
    } else if markers.armed {
        ShiftState::Armed
    } else {
        ShiftState::NotArmed
    }
}

/// Where a shift's work lives: its branch, the commit it started from, and the checkout that holds
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftBranch {
    pub branch: String,
    pub base: Option<String>,
    pub checkout: Option<String>,
}

/// A shift's branch: from its worktree record's `branch=`, `base=` and `checkout=` lines, else from
/// its branch record, the name alone.
#[must_use]
pub fn shift_branch(worktree: Option<&str>, branch_file: Option<&str>) -> Option<ShiftBranch> {
    if let Some(text) = worktree {
        let field = |name: &str| {
            text.lines()
                .find_map(|l| {
                    let (k, v) = l.trim().split_once('=')?;
                    (k == name).then(|| v.trim().to_owned())
                })
                .filter(|v| !v.is_empty())
        };
        if let Some(branch) = field("branch") {
            return Some(ShiftBranch {
                branch,
                base: field("base"),
                checkout: field("checkout"),
            });
        }
    }
    let named = branch_file.map(str::trim).filter(|b| !b.is_empty())?;
    Some(ShiftBranch {
        branch: named.to_owned(),
        base: None,
        checkout: None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        archive_date, items, listed_shift_id, message_text, messages, parse_shift_id, punch_title,
        segments, sessions, shift_branch, snags, SessionTime, ShiftId,
    };
    use crate::punch::ItemState;

    #[test]
    fn a_message_that_quotes_another_one_stays_whole() {
        let said = "You wrote:\n\n## Agent · 2026-12-25 01:00:00\n\nDone.\n\nWhat about Windows?";
        let kept = format!("## Owner · 2026-12-25 08:00:00\n\n{}\n", message_text(said));
        let read = messages(&kept);
        assert_eq!(read.len(), 1, "{read:?}");
        assert!(read[0].2.ends_with("What about Windows?"), "{read:?}");
    }

    #[test]
    fn a_list_that_names_no_shift_gives_no_title() {
        let title = |heading: &str| punch_title(Some(&format!("{heading}\n\n> The to-do.\n")));
        assert_eq!(
            title("# Punch List — Tidy the logs").as_deref(),
            Some("Tidy the logs")
        );
        assert_eq!(
            title("# Punch List: Tidy the logs").as_deref(),
            Some("Tidy the logs")
        );
        assert_eq!(title("# Item 4").as_deref(), Some("Item 4"));
        assert_eq!(title("# Punch List"), None);
        assert_eq!(title("No heading"), None);
    }

    #[test]
    fn a_run_id_names_a_live_or_filed_run() {
        assert_eq!(
            parse_shift_id("tidy-logs"),
            Some(ShiftId::Live {
                name: "tidy-logs".into()
            })
        );
        assert_eq!(
            parse_shift_id("2026-11-18~export-notes"),
            Some(ShiftId::Filed {
                archive: "2026-11-18".into(),
                name: "export-notes".into()
            })
        );
        for name in ["إصلاح-الدخول", "लॉगिन-ठीक-करें", "修复登录-2"]
        {
            let id = listed_shift_id(None, name);
            assert_eq!(
                parse_shift_id(&id),
                Some(ShiftId::Live { name: name.into() })
            );
        }
        for id in ["../rules", "Tidy", "\u{202e}abc", "خطة/..", "a b"] {
            assert_eq!(parse_shift_id(id), None, "{id}");
        }
    }

    #[test]
    fn a_filed_run_id_keeps_its_archive_folder_whatever_layout_named_it() {
        for (folder, date) in [
            ("2026-11-18", Some("2026-11-18")),
            ("2026-11-18-shift-2", Some("2026-11-18")),
            ("export-notes", None),
            ("export-notes-shift-3", None),
            ("2026-11-28-export-notes", Some("2026-11-28")),
            ("2026-11-28-export-notes-shift-2", Some("2026-11-28")),
            ("shift-a11ce001e9701101", None),
            ("20261128", None),
            ("2026-11-28-исправить-вход", Some("2026-11-28")),
            ("लॉगिन-ठीक-करें-shift-2", None),
        ] {
            let id = listed_shift_id(Some(folder), "export-notes");
            assert_eq!(
                parse_shift_id(&id),
                Some(ShiftId::Filed {
                    archive: folder.into(),
                    name: "export-notes".into()
                }),
                "{id}"
            );
            assert_eq!(archive_date(folder), date, "{folder}");
        }
        assert_eq!(parse_shift_id("a/b~export-notes"), None);
        assert_eq!(parse_shift_id("..~export-notes"), None);
        assert_eq!(parse_shift_id("2026-11-18~a~b"), None);
    }

    #[test]
    fn items_come_from_the_items_section_only() {
        let list = "# Punch List — T\r\n## Contract\r\n- [ ] outside\r\n## Items\r\n- [x] **Drop lines.** <!-- id: t1dy -->\r\n- [ ] Leave a note. <!-- id: r0un -->\r\n  - [ ] detail\r\n## Notes\r\n- [ ] after\r\n";
        let got = items(Some(list));
        assert_eq!(got.len(), 2);
        assert_eq!(
            (
                got[0].number,
                got[0].id.as_str(),
                got[0].title.as_str(),
                got[0].state
            ),
            (1, "t1dy", "Drop lines.", ItemState::Ticked)
        );
        assert_eq!((got[1].number, got[1].title.as_str()), (2, "Leave a note."));
    }

    #[test]
    fn segments_add_what_each_spent_after_its_start() {
        let text = "a\tclaude\thaiku\t\t\tinput=10,output=1\tinput=60,output=5\n";
        let (tokens, models) = segments(Some(text));
        assert_eq!((tokens.input, tokens.output), (50, 4));
        assert_eq!(models, [("claude".to_owned(), "haiku".to_owned())]);
    }

    #[test]
    fn snags_read_after_the_divider_and_name_where_they_were_filed() {
        let (entries, filed) =
            snags("# Snags\n\nintro\n\n---\n- one\nFiled: archive; archive/x.md\n");
        assert_eq!(entries, ["one"]);
        assert_eq!(filed, Some(("archive".into(), "archive/x.md".into())));
    }

    #[test]
    fn a_snag_keeps_the_wrapped_lines_that_belong_to_it() {
        let (entries, _) = snags(
            "# Snags\n\n---\n- The contract names one branch; Start gave\n  the run its own · accepted\n- Second\n\nA paragraph after.\n",
        );
        assert_eq!(
            entries,
            [
                "The contract names one branch; Start gave the run its own · accepted",
                "Second"
            ]
        );
    }

    #[test]
    fn a_branch_comes_from_the_worktree_record_first() {
        let b = shift_branch(Some("branch=shift/x\nbase=abc\n"), Some("other")).unwrap();
        assert_eq!(
            (b.branch.as_str(), b.base.as_deref(), b.checkout),
            ("shift/x", Some("abc"), None)
        );
        assert_eq!(shift_branch(None, Some(" main \n")).unwrap().branch, "main");
        assert_eq!(shift_branch(None, None), None);
    }

    #[test]
    fn an_item_says_who_builds_it_by_its_own_line_or_the_lists() {
        let list = "Worker: cursor\n\n## Items\n\n- [ ] **One.** <!-- id: a1aa -->\n  - Worker: codex model gpt effort low\n- [ ] **Two.** <!-- id: b2bb -->\n";
        let hosts = |text: &str| -> Vec<Option<String>> {
            super::items(Some(text))
                .into_iter()
                .map(|i| i.worker.map(|w| w.host))
                .collect()
        };
        assert_eq!(
            hosts(list),
            [Some("codex".to_owned()), Some("cursor".to_owned())]
        );
        assert_eq!(
            hosts("## Items\n\n- [ ] **One.** <!-- id: a1aa -->\n"),
            [None]
        );
    }

    #[test]
    fn an_agents_time_counts_sessions_recorded_under_its_earlier_name() {
        let receipt = "<!-- usage -->\n<!-- session-data\ns-1 10 20 10 0 0 ticked paused=0 run=night\ns-2 20 50 30 0 0 ticked paused=5 run=night-helper-ab12\n-->\n<!-- /usage -->";
        let sessions = sessions(&receipt.lines().collect::<Vec<_>>());
        let time = |worked: SessionTime| (worked.working, worked.paused);
        let agent = |name: &str| time(SessionTime::by_agent(&sessions, name));
        assert_eq!(agent("night-builder-ab12"), (30, 5));
        assert_eq!(agent("night-review-ab12"), (0, 0));
        assert_eq!(time(SessionTime::by_shift(&sessions)), (40, 5));
    }

    #[test]
    fn a_shift_spans_all_its_sessions_and_an_agent_its_own() {
        let later = "<!-- usage -->\n<!-- session-data\ns-2 20 50 30 0 0 ticked run=night-builder-ab12\n-->\n<!-- /usage -->";
        let earlier = "<!-- usage -->\n<!-- session-data\ns-1 10 20 10 0 0 ticked run=night\n-->\n<!-- /usage -->";
        let sessions = sessions(&later.lines().chain(earlier.lines()).collect::<Vec<_>>());
        let span = |worked: SessionTime| (worked.first, worked.last);
        let agent = |name: &str| span(SessionTime::by_agent(&sessions, name));
        assert_eq!(span(SessionTime::by_shift(&sessions)), (Some(10), Some(50)));
        assert_eq!(agent("night-builder-ab12"), (Some(20), Some(50)));
        assert_eq!(agent("night-review-ab12"), (None, None));
    }

    #[test]
    fn a_receipt_is_of_the_item_its_name_ends_in_or_of_the_numbered_one_it_starts_with() {
        let mut items = super::items(Some(
            "## Items\n\n- [x] **1. One.**\n- [x] **2. Two.** <!-- id: b2bb -->\n",
        ));
        let names = ["1-check-the-list", "02-two-b2bb", "morning-2026-09-24"].map(str::to_owned);
        let of: Vec<_> = super::link_receipts(&mut items, &names)
            .into_iter()
            .map(|(_, item)| item)
            .collect();
        assert_eq!(of, [Some("1".to_owned()), Some("b2bb".to_owned()), None]);
        assert_eq!(items[0].receipt_id.as_deref(), Some("1-check-the-list"));
    }
}
