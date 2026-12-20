//! A competition at one item. The item says how many candidates it gets, on which seats, how they are
//! paced and who judges, in a `Candidates:` line with one seat a line under it, a `Judge:` line and
//! a `Judging:` line that says how the Judges' word finds the winner. Each candidate is worked on its own; the verdict takes one, or one with parts of others,
//! and the record of every candidate and every verdict is Markdown beside the item's receipt.

use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use crate::judging::{self, Judging, Strategy, UnknownStrategy};

/// The line that opens a competition. Plans written before it was called `Candidates:` say
/// `Attempts:`, and are read the same.
static CANDIDATES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[-*]\s+\**(?:candidates|attempts)\**\s*:\**\s*(.*)$").expect("compiles")
});
static JUDGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[-*]\s+\**judge\**\s*:\**\s*(.*)$").expect("compiles"));
static SEAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-*]\s+(\S.*)$").expect("compiles"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+").expect("compiles"));
static GROUPS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:groups? of\s+([0-9]+)|([0-9]+)\s+at a time)").expect("compiles")
});

/// How an item's candidates are started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Every candidate at once.
    Together,
    /// This many at a time, the next group when one has ended.
    Groups(usize),
    /// One, then the next when it has ended.
    Sequential,
}

impl Pace {
    /// The pace as an item's line writes it.
    #[must_use]
    pub fn words(self) -> String {
        match self {
            Self::Together => "all at once".to_owned(),
            Self::Groups(n) => format!("in groups of {n}"),
            Self::Sequential => "one after the other".to_owned(),
        }
    }

    /// The pace as the app names it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Together => "together",
            Self::Groups(_) => "groups",
            Self::Sequential => "sequential",
        }
    }

    /// How many candidates may work at the same time, of `count`.
    #[must_use]
    pub fn at_once(self, count: usize) -> usize {
        match self {
            Self::Together => count,
            Self::Groups(n) => n.clamp(1, count.max(1)),
            Self::Sequential => 1,
        }
    }
}

/// Who chooses among the candidates. With a person, anyone else named gives a verdict first and
/// the person's choice is the one that stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judge {
    pub person: bool,
    pub coordinator: bool,
    /// The seats of the models that judge, each as a worker line writes one.
    pub models: Vec<String>,
}

impl Judge {
    /// The judge as an item's line writes it.
    #[must_use]
    pub fn words(&self) -> String {
        let mut others: Vec<String> = self.models.clone();
        if self.coordinator {
            others.insert(0, "coordinator".to_owned());
        }
        match (self.person, others.is_empty()) {
            (true, true) => "person".to_owned(),
            (true, false) => format!("person after {}", others.join("; ")),
            (false, _) => others.join("; "),
        }
    }
}

/// How a candidate's line says the item's own Builder builds it.
const OWN_BUILDER: &str = "the item's Builder";

/// The candidates of a competition: how many, their pace and the seat of each Builder, an empty one
/// for the item's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidates {
    pub count: usize,
    pub pace: Pace,
    pub seats: Vec<String>,
}

impl Candidates {
    /// The candidates the words of a `Candidates:` line name, each built by the item's own Builder.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        in_body(&[&format!("- Candidates: {words}")]).map(|plan| plan.candidates())
    }

    /// The line and the lines under it, each behind `depth`.
    fn lines(&self, depth: &str) -> Vec<String> {
        let named = self.seats.iter().take(self.count);
        let last = named.clone().rposition(|s| !s.is_empty());
        let mut out = vec![format!(
            "{depth}- Candidates: {}, {}",
            self.count,
            self.pace.words()
        )];
        out.extend(named.take(last.map_or(0, |n| n + 1)).map(|seat| {
            let words = if seat.is_empty() { OWN_BUILDER } else { seat };
            format!("{depth}  - {words}")
        }));
        out
    }
}

/// What an item asks for: how many candidates, their pace, the seat of each Builder and the judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub count: usize,
    pub pace: Pace,
    /// One seat for each candidate, in order; an empty one is built by the item's own Builder.
    pub seats: Vec<String>,
    pub judge: Judge,
    /// How the winner is found, or the words that name no way.
    pub judging: Result<Strategy, UnknownStrategy>,
}

impl Plan {
    #[must_use]
    pub fn candidates(&self) -> Candidates {
        Candidates {
            count: self.count,
            pace: self.pace,
            seats: self.seats.clone(),
        }
    }

    /// How the winner is found.
    ///
    /// # Errors
    /// The item's line names no strategy, or a vote that nobody could cast.
    pub fn strategy(&self) -> Result<Strategy, String> {
        let strategy = self.judging.clone().map_err(|e| e.to_string())?;
        if strategy.is_vote() && self.judge.models.is_empty() {
            return Err(format!(
                "{} needs Judges: name one agent or more",
                strategy.words()
            ));
        }
        if strategy.is_vote() && self.judge.coordinator {
            return Err(format!(
                "the Coordinator casts no ballot in {}: leave it out, it decides what the vote does not",
                strategy.words()
            ));
        }
        Ok(strategy)
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

fn pace_of(value: &str) -> Pace {
    let lower = value.to_ascii_lowercase();
    if let Some(found) = GROUPS.captures(value) {
        let n = found
            .get(1)
            .or_else(|| found.get(2))
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(1);
        return Pace::Groups(n);
    }
    if ["one after", "one at a time", "in turn", "sequential"]
        .iter()
        .any(|w| lower.contains(w))
    {
        return Pace::Sequential;
    }
    Pace::Together
}

fn judge_of(value: &str) -> Judge {
    let mut judge = Judge::default();
    for part in crate::assignment::split(value, &[';', ','], &[" after ", " then "]) {
        let part = part.trim();
        match part.to_ascii_lowercase().as_str() {
            "" => {}
            "person" | "me" | "owner" | "the person" | "the owner" => judge.person = true,
            "coordinator" | "the coordinator" => judge.coordinator = true,
            _ => judge.models.push(part.to_owned()),
        }
    }
    if !judge.person && !judge.coordinator && judge.models.is_empty() {
        judge.coordinator = true;
    }
    judge
}

/// The competition an item asks for, from the lines under its own line. `None` for an item that
/// names fewer than two: it is worked once, as any item is.
#[must_use]
pub fn in_body(body: &[&str]) -> Option<Plan> {
    let (mut number, mut pace, mut seats) = (0usize, Pace::Together, Vec::new());
    let mut judge: Option<Judge> = None;
    // The indent of the `Candidates:` line while its seats are being read.
    let mut within: Option<usize> = None;
    let mut seen = false;
    for line in body {
        let (depth, text) = (indent(line), line.trim());
        if text.is_empty() {
            continue;
        }
        if within.is_some_and(|opened| depth > opened) {
            seats.extend(SEAT.captures(text).map(|found| match found[1].trim() {
                own if own.eq_ignore_ascii_case(OWN_BUILDER) => String::new(),
                seat => seat.to_owned(),
            }));
            continue;
        }
        within = None;
        if let Some(found) = CANDIDATES.captures(text).filter(|_| !seen) {
            seen = true;
            let value = found[1].trim();
            // The pace's own number is not the count: "in groups of 2" names no count.
            let counted = GROUPS.replace(value, "");
            number = NUMBER
                .find(&counted)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);
            pace = pace_of(value);
            within = Some(depth);
        } else if let Some(found) = JUDGE.captures(text).filter(|_| judge.is_none()) {
            judge = Some(judge_of(found[1].trim()));
        }
    }
    let count = number.max(seats.len());
    if count < 2 {
        return None;
    }
    seats.resize(count, String::new());
    Some(Plan {
        count,
        pace,
        seats,
        judge: judge.unwrap_or_else(|| judge_of("")),
        judging: judging::in_body(body),
    })
}

/// Where the `Candidates:` line of `lines` is and how many lines under it name a seat.
fn block(lines: &[&str]) -> Option<(usize, usize)> {
    let opens = lines.iter().position(|l| CANDIDATES.is_match(l.trim()))?;
    let depth = indent(lines[opens]);
    let seats = lines[opens + 1..]
        .iter()
        .take_while(|l| !l.trim().is_empty() && indent(l) > depth)
        .count();
    Some((opens, seats))
}

/// Whether `line` is one of those that ask for a competition.
#[must_use]
pub fn is_line(line: &str) -> bool {
    let line = line.trim();
    [&*CANDIDATES, &*JUDGE, &*judging::JUDGING]
        .iter()
        .any(|names| names.is_match(line))
}

/// The lines under an item with the candidates `to`, its judge and its strategy left as they are;
/// `None` takes the whole competition off.
#[must_use]
pub fn staged(body: &[String], to: Option<&Candidates>) -> Vec<String> {
    let lines: Vec<&str> = body.iter().map(String::as_str).collect();
    let now = block(&lines);
    let mut out = body.to_vec();
    let Some(to) = to else {
        if let Some((opens, seats)) = now {
            out.drain(opens..=opens + seats);
        }
        out.retain(|l| !is_line(l));
        return out;
    };
    if let Some((opens, seats)) = now {
        let depth = &lines[opens][..indent(lines[opens])];
        out.splice(opens..=opens + seats, to.lines(depth));
    } else {
        let end = lines.iter().rposition(|l| !l.trim().is_empty());
        let end = end.map_or(0, |n| n + 1);
        out.splice(end..end, to.lines("  "));
    }
    out
}

/// The lines under an item with its judge and its strategy as given; a part left out stays as it
/// is. `None` for an item that holds no competition.
#[must_use]
pub fn judged(
    body: &[String],
    judge: Option<&str>,
    strategy: Option<Strategy>,
) -> Option<Vec<String>> {
    let lines: Vec<&str> = body.iter().map(String::as_str).collect();
    in_body(&lines)?;
    let (opens, seats) = block(&lines)?;
    let depth = indent(lines[opens]);
    let mut out: Vec<String> = body.to_vec();
    // After the candidates, and the strategy after the judge.
    let mut after = opens + seats;
    let written = [
        (
            &*JUDGE,
            judge.map(|j| format!("- Judge: {}", judge_of(j).words())),
        ),
        (&*judging::JUDGING, strategy.map(Strategy::line)),
    ];
    for (names, line) in written {
        let inside = opens..=opens + seats;
        let now = (0..out.len()).find(|n| !inside.contains(n) && names.is_match(out[*n].trim()));
        let line = line.map(|l| format!("{}{l}", &lines[opens][..depth]));
        match (now, line) {
            (Some(at), Some(line)) => {
                out[at] = line;
                after = at;
            }
            (Some(at), None) => after = at,
            (None, Some(line)) => {
                after += 1;
                out.insert(after, line);
            }
            (None, None) => {}
        }
    }
    Some(out)
}

/// The competition the item labelled `label` asks for in a punch list.
#[must_use]
pub fn of_label(punch: &str, label: &str) -> Option<Plan> {
    in_body(&crate::done_criteria::body_of(punch, label))
}

/// Whether a verdict stands, or is a judge's word before the one who decides has chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Recommended,
    Chosen,
}

impl Standing {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Recommended => "recommended",
            Self::Chosen => "chosen",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "recommended" => Some(Self::Recommended),
            "chosen" => Some(Self::Chosen),
            _ => None,
        }
    }
}

/// One verdict: the candidate taken, the candidates whose parts were combined into it, who gave it
/// and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub take: usize,
    pub with: Vec<usize>,
    pub by: String,
    pub standing: Standing,
    pub at: String,
    pub why: String,
}

impl Verdict {
    /// The verdict in one sentence, as the receipt and the log say it.
    #[must_use]
    pub fn sentence(&self) -> String {
        let with = self
            .with
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let what = if self.with.is_empty() {
            format!("Candidate {}", self.take)
        } else {
            format!("Candidate {} with parts of {with}", self.take)
        };
        let verb = match self.standing {
            Standing::Chosen => "was taken",
            Standing::Recommended => "is recommended",
        };
        format!("{what} {verb}, by {}, {}.", self.by, self.at)
    }
}

/// One candidate as the record keeps it once judged: its seat, its branch, how many commits it
/// made, how it ended and where its own account is, relative to the receipts folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub number: usize,
    pub seat: String,
    /// The name of the agent that built it.
    pub agent: String,
    pub branch: String,
    pub commits: String,
    pub state: String,
    pub account: String,
}

/// An item's competition on record: every candidate, and every verdict in the order given. The last
/// chosen verdict is the one in force.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    pub candidates: Vec<Candidate>,
    pub verdicts: Vec<Verdict>,
    /// The Judges' ballots and what they came to; `None` while no Judge was asked.
    pub judging: Option<Judging>,
    /// Why the ballots the file holds could not be read.
    pub damaged: Option<String>,
}

impl Record {
    /// The verdict that stands: the last one chosen.
    #[must_use]
    pub fn chosen(&self) -> Option<&Verdict> {
        self.verdicts
            .iter()
            .rev()
            .find(|v| v.standing == Standing::Chosen)
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[must_use]
pub fn cell(text: &str) -> String {
    let flat = one_line(text).replace('|', "/");
    if flat.is_empty() {
        "—".to_owned()
    } else {
        flat
    }
}

/// The head of the record's table.
pub const CANDIDATES_HEAD: &str =
    "| Candidate | Built by | Agent | Branch | Commits | Ended | Its account |";
/// What the record's title opens with, before the item.
pub const TITLE: &str = "# Competition for ";
const VERDICT_MARK: &str = "### Verdict ";
/// The line that holds the judging for the program; what a person reads of it stands before.
const JUDGING_OPEN: &str = "<!-- judging: ";
const JUDGING_CLOSE: &str = " -->";

/// The judging as the record and the receipt show it: each Judge and its ballot, the count round by
/// round, the ballots set aside and who decided.
#[must_use]
pub fn judging_text(j: &Judging) -> String {
    let outcome = j.count();
    let mut out = format!(
        "Judging: {}{}.\n",
        j.strategy.words(),
        if j.owner_decides {
            ", the person has the final say"
        } else {
            ""
        }
    );
    let unbuilt = j.unbuilt_words();
    if !unbuilt.is_empty() {
        out.push('\n');
        for line in unbuilt {
            put!(out, "- {}\n", one_line(&line));
        }
    }
    out.push_str("\n| Judge | On | Vote | Why |\n| ---: | --- | --- | --- |\n");
    for (n, seat) in &j.judges {
        put!(
            out,
            "| {n} | {} | {} | {} |\n",
            cell(seat),
            cell(&j.ballot_words(*n)),
            cell(j.reasons(*n))
        );
    }
    let waiting = j.settled.is_none() && !j.waiting(&std::collections::BTreeSet::new()).is_empty();
    if !waiting {
        out.push('\n');
        for round in outcome.rounds_words() {
            put!(out, "- {round}\n");
        }
        put!(out, "- {}\n", outcome.words());
    }
    let aside = j.set_aside_words(&outcome);
    if !aside.is_empty() {
        out.push_str("\nBallots that do not count:\n\n");
        for line in aside {
            put!(out, "- {}\n", one_line(&line));
        }
    }
    if let Some(s) = &j.settled {
        let by = match s.by {
            judging::Authority::Verdict => "the vote",
            judging::Authority::Coordinator => "the Coordinator",
            judging::Authority::Owner => "the person",
        };
        put!(out, "\nDecided by {by}: candidate {}.\n", s.candidate);
    }
    out
}

/// The judging for the program, as one line no Markdown reader shows.
fn judging_line(j: &Judging) -> String {
    // A reason could hold the characters that end the comment.
    let held = j.record().to_string();
    let held = held.replace('<', "\\u003c").replace('>', "\\u003e");
    format!("{JUDGING_OPEN}{held}{JUDGING_CLOSE}")
}

fn judging_in(line: &str) -> Option<Result<Judging, String>> {
    let held = line.strip_prefix(JUDGING_OPEN)?;
    let held = held.trim_end().strip_suffix(JUDGING_CLOSE).unwrap_or(held);
    Some(
        serde_json::from_str(held)
            .map_err(|e| e.to_string())
            .and_then(|v| Judging::from_record(&v)),
    )
}

/// The record as its file holds it.
#[must_use]
pub fn render(label: &str, record: &Record) -> String {
    let mut out = format!("{TITLE}{}\n\n", label.trim_end_matches('.'));
    out.push_str(CANDIDATES_HEAD);
    out.push_str("\n| ---: | --- | --- | --- | ---: | --- | --- |\n");
    for l in &record.candidates {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            l.number,
            cell(&l.seat),
            cell(&l.agent),
            cell(&l.branch),
            cell(&l.commits),
            cell(&l.state),
            cell(&l.account)
        );
    }
    if let Some(j) = &record.judging {
        put!(
            out,
            "\n## Judging\n\n{}\n{}\n",
            judging_text(j),
            judging_line(j)
        );
    }
    for (n, v) in record.verdicts.iter().enumerate() {
        let with = v
            .with
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        put!(
            out,
            "\n{VERDICT_MARK}{}\n\n- take: {}\n- with: {with}\n- by: {}\n- standing: {}\n- at: {}\n\n{}\n",
            n + 1,
            v.take,
            one_line(&v.by),
            v.standing.word(),
            one_line(&v.at),
            // A reason cannot open a heading of the record.
            v.why
                .trim()
                .lines()
                .map(|l| if l.starts_with('#') { format!(" {l}") } else { l.to_owned() })
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    out
}

fn plain(cell: &str) -> String {
    let cell = cell.trim();
    if cell == "—" {
        String::new()
    } else {
        cell.to_owned()
    }
}

fn numbers(text: &str) -> Vec<usize> {
    NUMBER
        .find_iter(text)
        .filter_map(|m| m.as_str().parse().ok())
        .collect()
}

/// The record a file's text holds.
#[must_use]
pub fn parse(text: &str) -> Record {
    let mut record = Record::default();
    let mut verdict: Option<Verdict> = None;
    let mut why: Vec<&str> = Vec::new();
    let close = |verdict: &mut Option<Verdict>, why: &mut Vec<&str>, record: &mut Record| {
        if let Some(mut v) = verdict.take() {
            why.join("\n").trim().clone_into(&mut v.why);
            record.verdicts.push(v);
        }
        why.clear();
    };
    for line in text.lines() {
        if line.starts_with(VERDICT_MARK) {
            close(&mut verdict, &mut why, &mut record);
            verdict = Some(Verdict {
                take: 0,
                with: Vec::new(),
                by: String::new(),
                standing: Standing::Recommended,
                at: String::new(),
                why: String::new(),
            });
            continue;
        }
        let Some(v) = verdict.as_mut() else {
            match judging_in(line) {
                Some(Ok(j)) => record.judging = Some(j),
                Some(Err(why)) => record.damaged = Some(why),
                None => record.candidates.extend(candidate_row(line)),
            }
            continue;
        };
        // The fields come first; the first line of prose opens the reason, which runs on.
        if why.is_empty() && line.trim().is_empty() {
            continue;
        }
        if !why.is_empty() || !v.field(line) {
            why.push(line);
        }
    }
    close(&mut verdict, &mut why, &mut record);
    record
}

/// A row of the candidates table, `| number | seat | agent | branch | commits | state | account |`.
fn candidate_row(line: &str) -> Option<Candidate> {
    let cells: Vec<&str> = line.split('|').collect();
    if cells.len() != 9 {
        return None;
    }
    let number = cells[1].trim().parse::<usize>().ok()?;
    Some(Candidate {
        number,
        seat: plain(cells[2]),
        agent: plain(cells[3]),
        branch: plain(cells[4]),
        commits: plain(cells[5]),
        state: plain(cells[6]),
        account: plain(cells[7]),
    })
}

impl Verdict {
    /// Reads a `- name: value` field line into the verdict; whether the line was one.
    fn field(&mut self, line: &str) -> bool {
        let field = |name: &str| line.strip_prefix(&format!("- {name}:")).map(str::trim);
        if let Some(value) = field("take") {
            self.take = value.parse().unwrap_or(0);
        } else if let Some(value) = field("with") {
            self.with = numbers(value);
        } else if let Some(value) = field("by") {
            value.clone_into(&mut self.by);
        } else if let Some(value) = field("standing") {
            self.standing = Standing::parse(value).unwrap_or(Standing::Recommended);
        } else if let Some(value) = field("at") {
            value.clone_into(&mut self.at);
        } else {
            return false;
        }
        true
    }
}

/// The heading of the section a receipt keeps for its item's competition.
pub const SECTION: &str = "## Competition";

/// The receipt's section: the verdict in force and its reason, every candidate with a link to its
/// own account, and the verdicts that came before. `folder` is the item's own folder beside the
/// receipt, as a link from the receipt writes it.
#[must_use]
pub fn section(record: &Record, folder: &str) -> String {
    let mut out = format!("{SECTION}\n\n");
    let shown = record.chosen().or(record.verdicts.last());
    match shown {
        Some(v) => {
            let _ = writeln!(out, "{}\n", v.sentence());
            if !v.why.is_empty() {
                let _ = writeln!(out, "{}\n", v.why);
            }
        }
        None => out.push_str("No verdict yet.\n\n"),
    }
    out.push_str("| Candidate | Built by | Branch | Commits | Ended | Its account |\n");
    out.push_str("| ---: | --- | --- | ---: | --- | --- |\n");
    for l in &record.candidates {
        let account = if l.account.is_empty() {
            "none written".to_owned()
        } else {
            format!("[candidate {}](./{folder}/{})", l.number, l.account)
        };
        let _ = writeln!(
            out,
            "| {} | {} | `{}` | {} | {} | {account} |",
            l.number,
            cell(&l.seat),
            cell(&l.branch),
            cell(&l.commits),
            cell(&l.state)
        );
    }
    if let Some(j) = &record.judging {
        put!(out, "\n{}", judging_text(j));
    }
    let earlier: Vec<&Verdict> = record
        .verdicts
        .iter()
        .filter(|v| shown.is_none_or(|s| !std::ptr::eq(*v, s)))
        .collect();
    if !earlier.is_empty() {
        out.push_str("\nOther verdicts, in the order given:\n\n");
        for v in earlier {
            let why = one_line(&v.why);
            let _ = writeln!(
                out,
                "- {}{}",
                v.sentence(),
                if why.is_empty() {
                    String::new()
                } else {
                    format!(" {why}")
                }
            );
        }
    }
    out
}

/// `receipt` with its competition section set to `section`: the one it has is replaced; with none,
/// the section goes before the line that closes the receipt, or at its end.
#[must_use]
pub fn with_section(receipt: &str, section: &str) -> String {
    let lines: Vec<&str> = receipt.split('\n').collect();
    let block: Vec<&str> = section.trim_end().split('\n').collect();
    let start = lines.iter().position(|l| l.trim_end() == SECTION);
    let mut out: Vec<&str> = Vec::new();
    if let Some(start) = start {
        let end = lines[start + 1..]
            .iter()
            .position(|l| l.starts_with("## ") || l.starts_with("<!-- item:"))
            .map_or(lines.len(), |n| start + 1 + n);
        out.extend(&lines[..start]);
        out.extend(&block);
        out.push("");
        out.extend(&lines[end..]);
    } else {
        let end = lines
            .iter()
            .rposition(|l| l.starts_with("<!-- item:"))
            .unwrap_or(lines.len());
        let mut head: Vec<&str> = lines[..end].to_vec();
        while head.last().is_some_and(|l| l.trim().is_empty()) {
            head.pop();
        }
        out.extend(head);
        out.push("");
        out.extend(&block);
        out.push("");
        out.extend(&lines[end..]);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUNCH: &str = "## Items\n\n- [ ] **1. Speed up the export.** <!-- id: aa11 -->\n  - Make it twice as fast.\n  - Candidates: 4, in groups of 2\n    - claude model opus\n    - codex\n    - cursor model some-id effort high\n  - Judge: person after claude model opus; codex\n  - Verify: `make bench`\n- [ ] **2. Tidy.** <!-- id: bb22 -->\n  - Candidates: 1\n- [ ] **3. Rename.** <!-- id: cc33 -->\n  - Candidates: one after the other\n    - claude\n    - codex\n- [ ] **4. Plain.** <!-- id: dd44 -->\n  - Verify: x\n";

    #[test]
    fn an_item_names_its_candidates_their_pace_their_seats_and_its_judge() {
        let plan = of_label(PUNCH, "1. Speed up the export.").expect("set");
        assert_eq!(plan.count, 4);
        assert_eq!(plan.pace, Pace::Groups(2));
        assert_eq!(
            plan.seats,
            [
                "claude model opus",
                "codex",
                "cursor model some-id effort high",
                ""
            ]
        );
        assert_eq!(
            plan.judge,
            Judge {
                person: true,
                coordinator: false,
                models: vec!["claude model opus".into(), "codex".into()],
            }
        );
        assert_eq!(plan.judge.words(), "person after claude model opus; codex");
        let turn = of_label(PUNCH, "3. Rename.").expect("set by its candidates");
        assert_eq!((turn.count, turn.pace), (2, Pace::Sequential));
        assert_eq!(turn.judge.words(), "coordinator");
    }

    #[test]
    fn each_judge_keeps_its_character_whatever_its_name_holds() {
        let words = r#"person after claude as "Ada, then; after" (k3x9); claude as no character"#;
        let judge = in_body(&["  - Attempts: 2", &format!("  - Judge: {words}")])
            .expect("several attempts")
            .judge;
        assert_eq!(judge.models.len(), 2);
        assert_eq!(judge.words(), words);
    }

    #[test]
    fn an_item_that_names_fewer_than_two_is_worked_once() {
        assert_eq!(of_label(PUNCH, "2. Tidy."), None);
        assert_eq!(of_label(PUNCH, "4. Plain."), None);
    }

    #[test]
    fn a_pace_says_how_many_work_at_once() {
        assert_eq!(Pace::Together.at_once(4), 4);
        assert_eq!(Pace::Groups(2).at_once(4), 2);
        assert_eq!(Pace::Groups(9).at_once(4), 4);
        assert_eq!(Pace::Sequential.at_once(4), 1);
    }

    fn record() -> Record {
        Record {
            candidates: vec![
                Candidate {
                    number: 1,
                    seat: "claude model opus".into(),
                    agent: "night-builder1-aa11".into(),
                    branch: "shift/night-builder1-aa11".into(),
                    commits: "3".into(),
                    state: "ended".into(),
                    account: "candidates/candidate-1.md".into(),
                },
                Candidate {
                    number: 2,
                    seat: "codex".into(),
                    agent: "night-builder2-aa11".into(),
                    branch: "shift/night-builder2-aa11".into(),
                    commits: "1".into(),
                    state: "ended".into(),
                    account: String::new(),
                },
            ],
            verdicts: vec![
                Verdict {
                    take: 1,
                    with: Vec::new(),
                    by: "codex".into(),
                    standing: Standing::Recommended,
                    at: "2026-12-13 10:00 (UTC+04:00)".into(),
                    why: "It passes the bench.".into(),
                },
                Verdict {
                    take: 2,
                    with: vec![1],
                    by: "the person".into(),
                    standing: Standing::Chosen,
                    at: "2026-12-13 10:20 (UTC+04:00)".into(),
                    why: "Simpler change.\n# not a heading\n- and the bench from 1".into(),
                },
            ],
            ..Record::default()
        }
    }

    #[test]
    fn a_record_keeps_its_ballots_whatever_their_reasons_hold() {
        let offer = judging::Candidates::from([
            (1, judging::Revisions::from([("app".into(), "aaaa".into())])),
            (2, judging::Revisions::from([("app".into(), "bbbb".into())])),
        ]);
        let judging = Judging {
            strategy: Strategy::Majority,
            judges: judging::numbered(&["claude".into(), "codex".into()]),
            candidates: offer.clone(),
            ballots: vec![judging::Ballot {
                judge: 2,
                examined: offer,
                vote: judging::Vote::Single(1),
                at: "2026-12-20 10:00 (UTC+04:00)".into(),
                why: "a | b --> c\n### Verdict 9\n| 7 | x | y | z | 1 | ended | — |".into(),
                by_coordinator: true,
            }],
            without: std::collections::BTreeMap::from([(
                1,
                judging::Without {
                    at: "2026-12-20 10:01 (UTC+04:00)".into(),
                    why: "Its agent | is signed out.".into(),
                },
            )]),
            recommended: Some(judging::Recommended {
                candidate: 1,
                with: vec![2],
            }),
            ..Judging::default()
        };
        let mut kept = record();
        kept.verdicts.truncate(1);
        kept.judging = Some(judging);
        let text = render("1. Speed up the export.", &kept);
        assert_eq!(parse(&text), kept);
        assert!(
            text.contains("| 1 | claude | no vote, the Coordinator went on without it | Its agent / is signed out. |"),
            "{text}"
        );
        assert!(section(&kept, "x").contains("| 2 | codex | candidate 1, recorded by the Coordinator after the Judge ended | a / b --> c"));
        let damaged = parse(&text.replace("\"strategy\":\"majority\"", "\"strategy\":\"coin\""));
        assert!(damaged.damaged.is_some_and(|why| why.contains("coin")));
    }

    #[test]
    fn an_items_judge_and_strategy_are_written_in_place_or_after_its_candidates() {
        let body = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        let plain =
            body("  - Make it fast.\n  - Candidates: 2\n    - codex\n    - claude\n  - Verify: x");
        let set = judged(
            &plain,
            Some("claude; codex; claude"),
            Some(Strategy::Ranked),
        )
        .expect("set");
        assert_eq!(
            set.join("\n"),
            "  - Make it fast.\n  - Candidates: 2\n    - codex\n    - claude\n  - Judge: claude; codex; claude\n  - Judging: ranked voting\n  - Verify: x"
        );
        let lines: Vec<&str> = set.iter().map(String::as_str).collect();
        assert_eq!(
            in_body(&lines).expect("several").strategy(),
            Ok(Strategy::Ranked)
        );
        let again = judged(&set, None, Some(Strategy::Majority)).expect("set");
        assert_eq!(again[5], "  - Judging: majority vote");
        assert_eq!(again.len(), set.len());
        assert_eq!(judged(&body("  - Verify: x"), Some("codex"), None), None);
    }

    #[test]
    fn a_vote_needs_judges_and_the_coordinator_is_not_one_of_them() {
        let strategy = |judge: &str| {
            let judge = format!("  - Judge: {judge}");
            in_body(&["  - Candidates: 2", &judge, "  - Judging: majority vote"])
                .expect("several")
                .strategy()
        };
        assert_eq!(strategy("person after claude"), Ok(Strategy::Majority));
        assert!(strategy("person").is_err());
        assert!(strategy("coordinator; claude").is_err());
        let unknown = in_body(&["  - Candidates: 2", "  - Judging: coin toss"]).expect("several");
        assert!(unknown
            .strategy()
            .is_err_and(|why| why.contains("coin toss")));
    }

    #[test]
    fn the_record_reads_back_as_written() {
        let text = render("1. Speed up the export.", &record());
        let mut expected = record();
        expected.verdicts[1].why =
            "Simpler change.\n # not a heading\n- and the bench from 1".into();
        assert_eq!(parse(&text), expected);
        assert_eq!(parse(&text).chosen().map(|v| v.take), Some(2));
    }

    #[test]
    fn the_receipts_section_says_the_choice_its_reason_and_links_every_candidate() {
        let text = section(&record(), "01-speed-up-aa11");
        assert!(text.starts_with("## Competition\n\nCandidate 2 with parts of 1 was taken, by the person, 2026-12-13 10:20 (UTC+04:00).\n\nSimpler change."), "{text}");
        assert!(text.contains("| 1 | claude model opus | `shift/night-builder1-aa11` | 3 | ended | [candidate 1](./01-speed-up-aa11/candidates/candidate-1.md) |"), "{text}");
        assert!(
            text.contains("| 2 | codex | `shift/night-builder2-aa11` | 1 | ended | none written |"),
            "{text}"
        );
        assert!(text.contains("- Candidate 1 is recommended, by codex, 2026-12-13 10:00 (UTC+04:00). It passes the bench."), "{text}");
    }

    #[test]
    fn the_section_is_added_once_and_replaced_after() {
        let receipt = "# 1. Speed up.\n\n## Progress\n\nGoing.\n\n<!-- item: 1. Speed up. -->\n";
        let first = with_section(receipt, "## Competition\n\nNo verdict yet.\n");
        assert_eq!(
            first,
            "# 1. Speed up.\n\n## Progress\n\nGoing.\n\n## Competition\n\nNo verdict yet.\n\n<!-- item: 1. Speed up. -->\n"
        );
        let second = with_section(&first, "## Competition\n\nCandidate 2 was taken.\n");
        assert_eq!(
            second,
            "# 1. Speed up.\n\n## Progress\n\nGoing.\n\n## Competition\n\nCandidate 2 was taken.\n\n<!-- item: 1. Speed up. -->\n"
        );
        let middle = "# 1.\n\n## Competition\n\nold\n\n## Outputs\n\n- x\n";
        assert_eq!(
            with_section(middle, "## Competition\n\nnew\n"),
            "# 1.\n\n## Competition\n\nnew\n\n## Outputs\n\n- x\n"
        );
    }
}
