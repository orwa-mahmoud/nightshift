//! What a project shares through Git and what stays in the person's own room, as pure rules: the
//! categories of records and the layout keys each covers, the block Nightshift writes in the
//! records folder's `.gitignore` for the person's choices (every other line is the person's and is
//! kept), the names that mark a file as one that must not leave the person's machine, the links a
//! record holds, and the revisions of pulled instructions the person accepted.

use std::collections::{BTreeMap, BTreeSet};

use crate::layout::STATE_FOLDER;

/// The line that opens Nightshift's own block in the records folder's `.gitignore`.
pub const BEGIN: &str = "# nightshift sharing — begin";
/// The line that closes it.
pub const END: &str = "# nightshift sharing — end";
/// How the block records one choice, ahead of the lines that carry it out.
const CHOICE_LINE: &str = "# choice ";

/// The layout keys of the event history that are the project's own, outside every shift: the signed
/// actions, and the public keys their signatures are checked with.
pub const PROJECT_HISTORY: [&str; 2] = ["workspace-events", "roster"];

/// The kinds of records a project may share, in the order they are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Plans,
    Decisions,
    Receipts,
    Evidence,
    Events,
    Catalogs,
    Rules,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Plans,
        Self::Decisions,
        Self::Receipts,
        Self::Evidence,
        Self::Events,
        Self::Catalogs,
        Self::Rules,
    ];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Plans => "plans",
            Self::Decisions => "decisions",
            Self::Receipts => "receipts",
            Self::Evidence => "evidence",
            Self::Events => "events",
            Self::Catalogs => "catalogs",
            Self::Rules => "rules",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }

    /// The layout keys the category covers; their paths come from the layout table.
    #[must_use]
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Plans => &[
                "plans",
                "plan-list",
                "plan-items",
                "plan-gates",
                "plan-page",
                "plan-history",
                "plan-discussion",
                "plan-threads",
                "plan-identity",
                "plan-rules",
                "plan-profile",
                "plan-profile-applied",
                "plan-records",
                "plan-record",
                "shift-plan-record",
                "shift-discussion",
                "shift-threads",
                "shift-identity",
                "shift-profile",
                "shift-profile-applied",
                "shift-drafts",
                "drafting-table",
                "drafts",
                "work-orders",
                "punch-list",
                "shift-items",
                "shift-gates",
            ],
            Self::Decisions => &[
                "decisions",
                "decision-index",
                "project-decisions",
                "parked",
                "parking-lot",
            ],
            Self::Receipts => &[
                "receipts",
                "shift-page",
                "snag-log",
                "snags",
                "project-snag-log",
                "project-snags",
                "archive",
            ],
            Self::Evidence => &["evidence"],
            Self::Events => &["events", "shift-log", "workspace-events", "roster"],
            Self::Catalogs => &[
                "catalog-shifts",
                "catalog-evidence",
                "catalog-gates",
                "catalog-edge-cases",
                "catalog-receipts",
                "catalog-plan-items",
                "catalog-plan-contracts",
                "catalog-morning-reports",
                "catalog-profiles",
                "catalog-priorities",
                "catalog-tags",
            ],
            Self::Rules => &["rules", "settings", "shift-defaults"],
        }
    }

    /// Whether a change of the category's shared files binds the person's next shift, so a pulled
    /// change is data until they accept it.
    #[must_use]
    pub fn instructs(self) -> bool {
        matches!(self, Self::Plans | Self::Catalogs | Self::Rules)
    }
}

/// Where a category or a path lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Shared,
    Personal,
}

impl Choice {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Personal => "personal",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "shared" => Some(Self::Shared),
            "personal" => Some(Self::Personal),
            _ => None,
        }
    }
}

/// The word that clears a path's own choice, so it follows its category again.
pub const FOLLOW_CATEGORY: &str = "category";

/// The person's choices, as Nightshift's block records them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub categories: BTreeMap<Category, Choice>,
    /// Paths inside the records folder, named on their own.
    pub paths: BTreeMap<String, Choice>,
}

impl Choices {
    /// Whether nothing is chosen shared: the project shares only what the person's own lines do.
    #[must_use]
    pub fn solo(&self) -> bool {
        !self
            .categories
            .values()
            .chain(self.paths.values())
            .any(|c| *c == Choice::Shared)
    }

    /// Apply one `target=choice` the person asked for in a project whose records folder is called
    /// `records`.
    ///
    /// # Errors
    /// The target is neither a category nor a path inside the records folder, or the choice is not
    /// one the target takes.
    pub fn set(&mut self, target: &str, choice: &str, records: &str) -> Result<(), String> {
        if let Some(category) = Category::parse(target) {
            let chosen = Choice::parse(choice)
                .ok_or_else(|| format!("{target} takes shared or personal, not {choice}"))?;
            self.categories.insert(category, chosen);
            return Ok(());
        }
        let path = inside_path(target, records)?;
        if choice == FOLLOW_CATEGORY {
            self.paths.remove(&path);
            return Ok(());
        }
        let chosen = Choice::parse(choice).ok_or_else(|| {
            format!("{target} takes shared, personal or {FOLLOW_CATEGORY}, not {choice}")
        })?;
        self.paths.insert(path, chosen);
        Ok(())
    }
}

/// A path the person named inside the records folder, which a message calls `records`, with `./`,
/// the folder's default name and a trailing `/` dropped.
///
/// # Errors
/// The path is empty, absolute or climbs out of the folder.
pub fn inside_path(raw: &str, records: &str) -> Result<String, String> {
    let text = raw.replace('\\', "/");
    let text = text.strip_prefix("./").unwrap_or(&text);
    let text = text
        .strip_prefix(STATE_FOLDER)
        .and_then(|inside| inside.strip_prefix('/'))
        .unwrap_or(text)
        .trim_end_matches('/');
    let bad = text.is_empty()
        || crate::path_text::is_absolute(text)
        || text
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..");
    if bad {
        return Err(format!(
            "{raw} is not a category ({}) or a path inside {records}/",
            Category::ALL.map(Category::word).join(", ")
        ));
    }
    Ok(text.to_owned())
}

/// The state path `path` as a choice names it: with a `/` at its end when a category has its name.
#[must_use]
pub fn path_target(path: &str) -> String {
    if Category::parse(path).is_some() {
        format!("{path}/")
    } else {
        path.to_owned()
    }
}

/// The line of a block that records the choice of `target`.
fn choice_line(target: &str, choice: Choice) -> String {
    format!("{CHOICE_LINE}{target} {}", choice.word())
}

/// Each line of the ignore file, and whether it is of Nightshift's block, its markers included. A
/// block without its closing line, as a merge can leave one, ends at the first empty line: what
/// follows is the person's.
fn lines_of(text: &str) -> Vec<(&str, bool)> {
    let lines: Vec<&str> = text.lines().map(crate::line_ends::bare).collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut until = 0;
    for (at, line) in lines.iter().enumerate() {
        if at >= until && *line == BEGIN {
            let rest = &lines[at + 1..];
            let own = rest.iter().take_while(|l| **l != BEGIN).count();
            let closed = rest[..own].iter().position(|l| *l == END).map(|e| e + 1);
            let ends = closed.or_else(|| rest[..own].iter().position(|l| l.is_empty()));
            until = at + 1 + ends.unwrap_or(own);
        }
        out.push((*line, at < until));
    }
    out
}

/// The ignore file split around Nightshift's block: the person's text with the block taken out
/// (an empty line marks where it stood) and the block's own lines, between its markers.
#[must_use]
pub fn split(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut person, mut block) = (Vec::new(), Vec::new());
    for (line, is_ours) in lines_of(text) {
        if !is_ours {
            person.push(line.to_owned());
        } else if line != BEGIN && line != END {
            block.push(line.to_owned());
        }
    }
    (person, block)
}

/// Whether the ignore line `line` lets in or leaves out the path `path` itself, and no other.
fn names_itself(line: &str, path: &str) -> bool {
    line.trim_end().trim_start_matches('!').trim_matches('/') == path
}

/// Whether a block that records a choice under the word `events` means the project's folder of that
/// name alone: it has a line for that folder and none for the events of the shifts.
fn means_events_folder(block: &[String]) -> bool {
    let name = Category::Events.word();
    let in_shifts = format!("/{name}/");
    block.iter().any(|l| names_itself(l, name))
        && !block
            .iter()
            .any(|l| l.ends_with(&in_shifts) && !names_itself(l, name))
}

/// The choices a block records. A word a category has is the category's the first time, and the
/// path's of that name after it.
#[must_use]
pub fn recorded(block: &[String]) -> Choices {
    let mut out = Choices::default();
    for line in block {
        let Some((target, word)) = line
            .strip_prefix(CHOICE_LINE)
            .and_then(|rest| rest.rsplit_once(' '))
        else {
            continue;
        };
        let Some(choice) = Choice::parse(word) else {
            continue;
        };
        let category = Category::parse(target).filter(|c| {
            !(out.categories.contains_key(c)
                || (*c == Category::Events && means_events_folder(block)))
        });
        match category {
            Some(c) => {
                out.categories.insert(c, choice);
            }
            None => {
                out.paths
                    .insert(target.trim_end_matches('/').to_owned(), choice);
            }
        }
    }
    out
}

/// The ignore file with `block` as Nightshift's block, every line of the person's kept where it
/// was: the block replaces the old one in place, or follows the person's lines. No block when
/// nothing is chosen.
#[must_use]
pub fn with_block(text: &str, block: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut placed = false;
    for (line, is_ours) in lines_of(text) {
        if !is_ours {
            out.push(line.to_owned());
        } else if !placed {
            push_block(&mut out, block);
            placed = true;
        }
    }
    if !placed && !block.is_empty() {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        push_block(&mut out, block);
    }
    if out.is_empty() {
        return String::new();
    }
    format!("{}\n", out.join("\n"))
}

/// Writes `block` between Nightshift's markers; nothing for an empty block.
fn push_block(out: &mut Vec<String>, block: &[String]) {
    if !block.is_empty() {
        out.push(BEGIN.to_owned());
        out.extend(block.iter().cloned());
        out.push(END.to_owned());
    }
}

/// One path a choice covers, inside the records folder: a layout pattern, where `*` names one
/// segment, or a literal path the person named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub dir: bool,
    pub literal: bool,
    pub choice: Choice,
}

impl Target {
    /// The ignore line that carries out the choice.
    fn line(&self) -> String {
        let open = match self.choice {
            Choice::Shared => "!",
            Choice::Personal => "",
        };
        let slash = if self.dir { "/" } else { "" };
        format!("{open}/{}{slash}", escaped(&self.path, self.literal))
    }
}

/// Whether one segment of a layout pattern names `name`: `*` is any one name, and `usage-*` a
/// name of that shape.
fn segment(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) if !tail.contains('*') => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
        _ => pattern == name,
    }
}

/// Whether `pattern` (segments, `*` matching any one name or part of one) is `path` or one of its
/// folders.
#[must_use]
pub fn covers(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    pattern.len() <= path.len() && pattern.iter().zip(&path).all(|(p, s)| segment(p, s))
}

/// Whether `pattern` names `path` itself, with the same segments.
#[must_use]
pub fn names(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    pattern.len() == path.len() && pattern.iter().zip(&path).all(|(p, s)| segment(p, s))
}

/// Whether `path` is a folder on the way to something `pattern` names.
#[must_use]
pub fn leads_to(path: &str, pattern: &str) -> bool {
    let path: Vec<&str> = path.split('/').collect();
    let pattern: Vec<&str> = pattern.split('/').collect();
    path.len() < pattern.len() && path.iter().zip(&pattern).all(|(s, p)| segment(p, s))
}

/// The path below `pattern`, when `pattern` covers `path` and does not name it.
#[must_use]
pub fn inside<'a>(pattern: &str, path: &'a str) -> Option<&'a str> {
    if !covers(pattern, path) || names(pattern, path) {
        return None;
    }
    let mut rest = path;
    for _ in pattern.split('/') {
        rest = rest.split_once('/')?.1;
    }
    Some(rest)
}

/// What stays with the person in a filed shift's folder, whatever else of the archive is shared: its
/// runtime folder and its agents', what its workers kept beside the code, and what earlier layouts filed beside its receipts, which is raw
/// usage, logs and private messages. `*` stands for any part of one name; a folder ends in `/`.
const FILED_PRIVATE: [&str; 8] = [
    "runtime/",
    "keep/",
    "agents/*/runtime/",
    "run/",
    "usage-*/",
    "shift-log.md",
    "*.log",
    "inbox/messages.md",
];

/// The targets that keep a filed shift's raw data personal, for the archive at `archive`.
pub fn filed_private(archive: &str) -> impl Iterator<Item = Target> + '_ {
    FILED_PRIVATE.iter().map(move |inside| Target {
        path: format!("{archive}/*/{}", inside.trim_end_matches('/')),
        dir: inside.ends_with('/'),
        literal: false,
        choice: Choice::Personal,
    })
}

/// Whether the state file `rel` is a filed shift's raw data, for the archive at `archive`.
#[must_use]
pub fn is_filed_private(archive: &str, rel: &str) -> bool {
    let named = |pattern: &str, name: &str| match pattern.split_once('*') {
        Some((head, tail)) => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
        None => pattern == name,
    };
    let path: Vec<&str> = rel.split('/').collect();
    filed_private(archive).any(|t| {
        let pattern: Vec<&str> = t.path.split('/').collect();
        let deep = if t.dir {
            pattern.len() < path.len()
        } else {
            pattern.len() == path.len()
        };
        deep && pattern.iter().zip(&path).all(|(p, n)| named(p, n))
    })
}

/// `path` as an ignore line that names it and nothing else.
#[must_use]
pub fn literal(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | '!' | '#') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escaped(path: &str, named: bool) -> String {
    if named {
        literal(path)
    } else {
        path.to_owned()
    }
}

/// Nightshift's block for `choices`, carried out over `targets` in order: each choice recorded,
/// then for a shared target every folder above it that is closed (`closed` says whether the
/// person's own rules ignore a folder) opened with its other contents still ignored, then the
/// target let in; a personal target is ignored. Git applies the last line that matches, so later
/// targets, the more specific ones, win.
#[must_use]
pub fn block(choices: &Choices, targets: &[Target], closed: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for (category, choice) in &choices.categories {
        lines.push(choice_line(category.word(), *choice));
    }
    for (path, choice) in &choices.paths {
        lines.push(choice_line(&path_target(path), *choice));
    }
    let mut opened: BTreeSet<String> = BTreeSet::new();
    let mut shared: Vec<&str> = Vec::new();
    let mut personal: Vec<&str> = Vec::new();
    for t in targets {
        if t.choice == Choice::Personal {
            lines.push(t.line());
            personal.push(&t.path);
            continue;
        }
        let folders = Folders {
            personal: &personal,
            shared: &shared,
            closed,
        };
        folders.open_above(t, &mut opened, &mut lines);
        lines.push(t.line());
        shared.push(&t.path);
    }
    lines
}

/// The ignore file `text` once the event history it shares takes in `folders`, the project's own
/// folders of [`PROJECT_HISTORY`]; `None` when it shares no event history, or its block already says
/// where each folder goes. `by_hand` is what the person's own lines share of the event history with no
/// choice recorded for it, empty when they do not. A folder one of the person's lines leaves out by its
/// name stays out, as a choice of its own.
#[must_use]
pub fn with_project_history(text: &str, folders: &[String], by_hand: &[Target]) -> Option<String> {
    let (person, mut block) = split(text);
    match recorded(&block).categories.get(&Category::Events) {
        Some(Choice::Shared) => {}
        None if !by_hand.is_empty() => {
            block.push(choice_line(Category::Events.word(), Choice::Shared));
            block.extend(by_hand.iter().map(Target::line));
        }
        _ => return None,
    }
    let unsaid: Vec<&String> = folders
        .iter()
        .filter(|folder| !block.iter().any(|l| names_itself(l, folder)))
        .collect();
    if unsaid.is_empty() {
        return None;
    }
    for folder in unsaid {
        let last = person.iter().rev().find(|l| names_itself(l, folder));
        let choice = if last.is_some_and(|l| !l.starts_with('!')) {
            block.push(choice_line(&path_target(folder), Choice::Personal));
            Choice::Personal
        } else {
            Choice::Shared
        };
        block.push(
            Target {
                path: folder.clone(),
                dir: true,
                literal: true,
                choice,
            }
            .line(),
        );
    }
    Some(with_block(text, &block))
}

/// What decides whether a folder above a shared target needs opening.
struct Folders<'a> {
    personal: &'a [&'a str],
    shared: &'a [&'a str],
    closed: &'a dyn Fn(&str) -> bool,
}

impl Folders<'_> {
    /// Opens each folder above `t` that is closed, keeping its other contents ignored: a folder
    /// a personal target hides, one the person's rules close, and every folder below one opened.
    /// A folder a shared target already let in needs nothing.
    fn open_above(&self, t: &Target, opened: &mut BTreeSet<String>, lines: &mut Vec<String>) {
        let segments: Vec<&str> = t.path.split('/').collect();
        let mut need = false;
        for depth in 1..segments.len() {
            let folder = segments[..depth].join("/");
            let hidden = self.personal.iter().any(|p| covers(p, &folder));
            if !hidden && self.shared.iter().any(|s| covers(s, &folder)) {
                need = false;
                continue;
            }
            let done = |o: &String| o.split('/').count() == depth && covers(o, &folder);
            if !hidden && opened.iter().any(done) {
                need = true;
                continue;
            }
            if hidden || need || (self.closed)(&folder) {
                let at = escaped(&folder, t.literal);
                lines.push(format!("!/{at}/"));
                lines.push(format!("/{at}/*"));
                opened.insert(folder);
                need = true;
            }
        }
    }
}

/// Why a file should not leave the person's machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sensitive {
    Secret,
    PrivateKey,
    Environment,
    Session,
    Runtime,
    Database,
}

impl Sensitive {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Secret => "secret",
            Self::PrivateKey => "private-key",
            Self::Environment => "environment",
            Self::Session => "session",
            Self::Runtime => "runtime",
            Self::Database => "database",
        }
    }
}

/// Words in a file name that mark it as holding a secret.
const SECRET_WORDS: [&str; 7] = [
    "secret",
    "token",
    "credential",
    "password",
    "apikey",
    "api-key",
    "api_key",
];
/// Extensions of private keys and key stores.
const KEY_EXTENSIONS: [&str; 5] = ["pem", "key", "p12", "pfx", "keystore"];
/// How SSH names its private keys.
const SSH_KEY_NAMES: [&str; 4] = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"];
/// Extensions of databases and their journals.
const DATABASE_EXTENSIONS: [&str; 6] =
    ["db", "sqlite", "sqlite3", "db-wal", "db-shm", "db-journal"];
/// Words in a file name that mark a raw session transcript.
const SESSION_WORDS: [&str; 2] = ["transcript", "session"];

/// Why the file called `name` must not be shared, by its name alone.
#[must_use]
pub fn by_name(name: &str) -> Option<Sensitive> {
    let lower = name.to_ascii_lowercase();
    let ext = lower.split_once('.').map_or("", |(_, e)| e);
    let last_ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    if lower == ".env" || lower.starts_with(".env.") || last_ext == "env" {
        return Some(Sensitive::Environment);
    }
    if KEY_EXTENSIONS.contains(&last_ext)
        || SSH_KEY_NAMES
            .iter()
            .any(|k| lower == *k || (lower.starts_with(&format!("{k}.")) && last_ext != "pub"))
    {
        return Some(Sensitive::PrivateKey);
    }
    if DATABASE_EXTENSIONS.contains(&ext) || DATABASE_EXTENSIONS.contains(&last_ext) {
        return Some(Sensitive::Database);
    }
    if SECRET_WORDS.iter().any(|w| lower.contains(w)) {
        return Some(Sensitive::Secret);
    }
    if SESSION_WORDS.iter().any(|w| lower.contains(w)) && last_ext == "jsonl" {
        return Some(Sensitive::Session);
    }
    None
}

/// Why a file the layout names as `key`, with `lifecycle`, must not be shared: runtime state, or
/// a session's own record.
#[must_use]
pub fn by_key(key: &str, lifecycle: crate::lifecycle::Lifecycle) -> Option<Sensitive> {
    use crate::lifecycle::Lifecycle;
    if key.contains("session") {
        return Some(Sensitive::Session);
    }
    // The layout marker every clone reads, and Git's own files, are what sharing is made of.
    if SHARING_INFRASTRUCTURE.contains(&key) {
        return None;
    }
    matches!(lifecycle, Lifecycle::Temporary | Lifecycle::Operational).then_some(Sensitive::Runtime)
}

/// The keys every shared tree holds whatever is chosen: the layout marker and Git's own files.
pub const SHARING_INFRASTRUCTURE: [&str; 3] = ["state-version", "gitignore", "gitattributes"];

/// What a records folder's first ignore file opens with, before the person's choices: everything
/// is private but what sharing is made of, and what no choice of a kind of record lets in is named.
pub const PRIVATE: &str = "\
# What Git sees of Nightshift's records. Everything here is private unless a line below lets it in.
/*
!/.gitignore
!/.gitattributes
!/state-version

# Raw evidence beside a receipt, what a worker put in its keep folder and private messages stay with the person who ran the shift, and the
# history index and the condensed history are each clone's own.
/shifts/*/receipts/*/
/shifts/*/keep/
/shifts/*/inbox/messages.md
/archive/history-index.md
/archive/history/
/archive/*/receipts/*/
/archive/*/keep/
";

/// The link targets a Markdown record holds, as written: inline links and images, without their
/// title or fragment; web links and same-page anchors are left out.
#[must_use]
pub fn links(text: &str) -> Vec<String> {
    let scheme = |t: &str| {
        t.find(':').is_some_and(|at| {
            at > 1
                && t[..at]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        })
    };
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else { break };
            let raw = after[..end].trim();
            rest = &after[end + 1..];
            let raw = raw
                .strip_prefix('<')
                .and_then(|r| r.split_once('>').map(|(t, _)| t))
                .unwrap_or_else(|| raw.split([' ', '\t']).next().unwrap_or(""));
            let target = raw.split(['#', '?']).next().unwrap_or("");
            if target.is_empty() || scheme(target) {
                continue;
            }
            let target =
                crate::url_text::percent_decoded(target).unwrap_or_else(|| target.to_owned());
            if !out.contains(&target) {
                out.push(target);
            }
        }
    }
    out
}

/// The revisions the person accepted, by path, from the room's record: `revision<TAB>path` lines.
#[must_use]
pub fn accepted(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(rev, path)| (path.to_owned(), rev.to_owned()))
        .collect()
}

/// The room's record of accepted revisions.
#[must_use]
pub fn accepted_text(all: &BTreeMap<String, String>) -> String {
    use std::fmt::Write as _;
    all.iter().fold(String::new(), |mut out, (path, rev)| {
        writeln!(out, "{rev}\t{path}").expect("a String takes any text");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(path: &str, dir: bool, choice: Choice) -> Target {
        Target {
            path: path.to_owned(),
            dir,
            literal: false,
            choice,
        }
    }

    #[test]
    fn the_block_replaces_itself_in_place_and_keeps_every_line_of_the_persons() {
        let text = format!(
            "/*\n!/rules.json\n{BEGIN}\n# choice evidence shared\n{END}\n# mine\n/notes/\n"
        );
        let (person, block) = split(&text);
        assert_eq!(person, ["/*", "!/rules.json", "# mine", "/notes/"]);
        assert_eq!(
            recorded(&block).categories[&Category::Evidence],
            Choice::Shared
        );
        let out = with_block(&text, &["/x".to_owned()]);
        assert_eq!(
            out,
            format!("/*\n!/rules.json\n{BEGIN}\n/x\n{END}\n# mine\n/notes/\n")
        );
        assert_eq!(with_block(&out, &[]), "/*\n!/rules.json\n# mine\n/notes/\n");
        assert_eq!(
            with_block("/*\n", &["/x".to_owned()]),
            format!("/*\n\n{BEGIN}\n/x\n{END}\n")
        );
    }

    /// An ignore file whose block holds `lines`, after the person's `own`.
    fn file(own: &str, lines: &[&str]) -> String {
        format!("{own}\n{BEGIN}\n{}\n{END}\n", lines.join("\n"))
    }

    #[test]
    fn a_shared_event_history_takes_in_the_folders_of_the_project_once() {
        let folders = ["events".to_owned(), "roster".to_owned()];
        let shared = ["# choice events shared", "!/shifts/*/runtime/events/"];
        let text = file("/*\n", &shared);
        let whole = with_project_history(&text, &folders, &[]).expect("it lacks both");
        assert_eq!(
            whole,
            file("/*\n", &[shared[0], shared[1], "!/events/", "!/roster/"])
        );
        assert_eq!(with_project_history(&whole, &folders, &[]), None);

        let personal = text.replace("events shared", "events personal");
        assert_eq!(with_project_history(&personal, &folders, &[]), None);
        assert_eq!(with_project_history("/*\n", &folders, &[]), None);
    }

    #[test]
    fn a_folder_the_person_left_out_by_name_stays_out_of_a_shared_event_history() {
        let folders = ["events".to_owned(), "roster".to_owned()];
        let shared = ["# choice events shared", "!/shifts/*/runtime/events/"];
        let whole = with_project_history(&file("/*\n/roster/\n", &shared), &folders, &[])
            .expect("the actions are not covered yet");
        let choices = recorded(&split(&whole).1);
        assert_eq!(choices.categories[&Category::Events], Choice::Shared);
        assert_eq!(choices.paths["roster"], Choice::Personal);
        assert!(whole.contains("\n!/events/\n"), "{whole}");
        assert!(!whole.contains("!/roster/"), "{whole}");
    }

    #[test]
    fn the_folder_of_signed_actions_is_told_from_the_event_history() {
        let mut choices = Choices::default();
        choices.set("events", "shared", STATE_FOLDER).unwrap();
        choices.set("events/", "personal", STATE_FOLDER).unwrap();
        let lines = block(
            &choices,
            &[target("shifts/*/runtime/events", true, Choice::Shared)],
            &|_| false,
        );
        assert_eq!(recorded(&lines), choices);

        let folder_alone = ["# choice events shared", "!/events/"].map(str::to_owned);
        let read = recorded(&folder_alone);
        assert!(read.categories.is_empty(), "{read:?}");
        assert_eq!(read.paths["events"], Choice::Shared);
    }

    #[test]
    fn a_shared_target_under_a_closed_folder_opens_only_that_folder() {
        let mut choices = Choices::default();
        choices.set("evidence", "shared", STATE_FOLDER).unwrap();
        let closed = |f: &str| f == "shifts/*/runtime";
        let lines = block(
            &choices,
            &[
                target("shifts/*/runtime/evidence", true, Choice::Shared),
                target("shifts/*/runtime/events", true, Choice::Shared),
            ],
            &closed,
        );
        assert_eq!(
            lines,
            [
                "# choice evidence shared",
                "!/shifts/*/runtime/",
                "/shifts/*/runtime/*",
                "!/shifts/*/runtime/evidence/",
                "!/shifts/*/runtime/events/",
            ]
        );
    }

    #[test]
    fn every_folder_on_the_way_to_a_shared_target_is_opened() {
        let mut choices = Choices::default();
        choices.set("receipts", "shared", STATE_FOLDER).unwrap();
        let lines = block(
            &choices,
            &[
                target("shifts/*/receipts", true, Choice::Shared),
                target("shifts/*/inbox/snag-log.md", false, Choice::Shared),
            ],
            &|_| true,
        );
        assert_eq!(
            lines,
            [
                "# choice receipts shared",
                "!/shifts/",
                "/shifts/*",
                "!/shifts/*/",
                "/shifts/*/*",
                "!/shifts/*/receipts/",
                "!/shifts/*/inbox/",
                "/shifts/*/inbox/*",
                "!/shifts/*/inbox/snag-log.md",
            ]
        );
    }

    #[test]
    fn a_block_that_lost_its_closing_line_takes_none_of_the_persons() {
        let text = format!("/*\n{BEGIN}\n# choice plans shared\n!/plans/\n\n# mine\n/notes/\n");
        assert_eq!(split(&text).1, ["# choice plans shared", "!/plans/"]);
        assert_eq!(
            with_block(&text, &["/x".to_owned()]),
            format!("/*\n{BEGIN}\n/x\n{END}\n\n# mine\n/notes/\n")
        );
    }

    #[test]
    fn a_path_follows_its_category_again_once_its_own_choice_is_cleared() {
        let mut choices = Choices::default();
        let mut set = |target: &str, choice: &str| {
            let done = choices.set(target, choice, STATE_FOLDER);
            done.map(|()| choices.paths.get("staging/plans/a.md").copied())
        };
        let own = set(".nightshift/staging/plans/a.md", "personal");
        assert_eq!(own, Ok(Some(Choice::Personal)));
        assert_eq!(set("staging/plans/a.md", FOLLOW_CATEGORY), Ok(None));
        assert!(set("plans", FOLLOW_CATEGORY).is_err());
        assert!(set("../outside", "shared").is_err());
    }

    #[test]
    fn a_filed_shifts_raw_data_is_told_from_its_records() {
        for raw in [
            "archive/2026-11-02/usage-unknown/segments.tsv",
            "archive/2026-11-02/shift-log.md",
            "archive/2026-11-02/run/events/a.jsonl",
            "archive/2026-11-02/agents/builder-ab12/runtime/agent",
        ] {
            assert!(is_filed_private("archive", raw), "{raw}");
        }
        for record in [
            "archive/2026-11-02/receipts/shift-log.md",
            "archive/2026-11-02/usage-notes.md",
            "archive/history-index.md",
            "shifts/a/shift-log.md",
        ] {
            assert!(!is_filed_private("archive", record), "{record}");
        }
    }

    #[test]
    fn names_that_must_stay_home_are_known() {
        assert_eq!(by_name(".env.local"), Some(Sensitive::Environment));
        assert_eq!(by_name("id_ed25519"), Some(Sensitive::PrivateKey));
        assert_eq!(by_name("id_ed25519.pub"), None);
        assert_eq!(by_name("deploy.pem"), Some(Sensitive::PrivateKey));
        assert_eq!(by_name("app.sqlite3"), Some(Sensitive::Database));
        assert_eq!(by_name("github-token.txt"), Some(Sensitive::Secret));
        assert_eq!(
            by_name("session-1.transcript.jsonl"),
            Some(Sensitive::Session)
        );
        assert_eq!(by_name("notes.md"), None);
    }

    #[test]
    fn a_layout_pattern_names_the_path_it_writes_and_the_folder_on_the_way() {
        assert!(names("plans/*/contract.md", "plans/harbor/contract.md"));
        assert!(!names("plans/*/contract.md", "plans/harbor/notes.txt"));
        assert!(names(
            "shifts/*/runtime/usage-*",
            "shifts/night/runtime/usage-ab12"
        ));
        assert!(covers("plans", "plans/harbor/notes.txt"));
        assert!(leads_to("plans/harbor", "plans/*/contract.md"));
        assert!(!leads_to("plans/harbor/notes.txt", "plans/*/contract.md"));
        assert!(!names("plans", "plans/harbor"));
        assert_eq!(
            inside("shifts/*/receipts", "shifts/night/receipts/notes.txt"),
            Some("notes.txt")
        );
        assert_eq!(inside("shifts/*/receipts", "shifts/night/receipts"), None);
    }

    #[test]
    fn links_are_read_as_written_without_web_links_or_anchors() {
        let text = "See [shot](../runtime/evidence/a%20b.png \"t\") and [web](https://x.y) [top](#a) ![i](<img x.png>) [r](notes.md#part)";
        assert_eq!(
            links(text),
            ["../runtime/evidence/a b.png", "img x.png", "notes.md"]
        );
    }
}
