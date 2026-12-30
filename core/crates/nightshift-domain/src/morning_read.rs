//! What the morning page reads out of the owner's Markdown records, the shift log and the work
//! target's history. Each reader takes text and returns rows; the page decides what they say.

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;

/// The middle dot that separates the fields of a review entry.
pub const DOT: &str = "·";

/// Every section the morning page renders, by the id `handoff.sections` and a morning report
/// name it with, in the page's own order.
pub const SECTIONS: [&str; 12] = [
    "shift",
    "usage",
    "items",
    "review",
    "interruptions",
    "parked",
    "snags",
    "baseline",
    "changed",
    "architecture",
    "unsupported",
    "next",
];

/// The sections a morning report entry lists, in its order: the id in backticks on each bullet
/// under its `## Sections` heading, such as ``- **Items** (`items`) — …``. An id the page does not
/// render is left out.
#[must_use]
pub fn report_sections(text: &str) -> Vec<String> {
    let mut under = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            under = heading.trim() == "Sections";
            continue;
        }
        if !under || !line.starts_with("- ") {
            continue;
        }
        let id = line
            .split('`')
            .nth(1)
            .map(str::trim)
            .filter(|id| SECTIONS.contains(id));
        if let Some(id) = id {
            if !out.iter().any(|o| o == id) {
                out.push(id.to_owned());
            }
        }
    }
    out
}

/// Control characters and DEL as spaces, line by line, as the page reads every record.
#[must_use]
pub fn scrub(text: &str) -> Vec<String> {
    text.split_terminator('\n')
        .map(|l| {
            l.chars()
                .map(|c| {
                    if (c as u32) < 0x20 || c == '\u{7f}' {
                        ' '
                    } else {
                        c
                    }
                })
                .collect()
        })
        .collect()
}

fn trim(s: &str) -> &str {
    s.trim_matches(' ')
}

/// Which shift-log lines to read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogLines {
    /// Every interruption the runtime recorded.
    Interruptions,
    /// The last handover line.
    Handover,
    /// Every change the clock-out gate recorded to the punch list.
    ListChanges,
    /// Every time the runtime added tools a worker cannot run without to the list its rules give.
    ToolsAdded,
}

static INTERRUPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"resume attempt|outage (?:started|over)|reviv|resumed session|wedge|api down|(^|[^a-z])stall|stop-work|stopped by|pressed esc|quitting time|past the deadline|silent too long|usage limit|moved the coordinator",
    )
    .expect("the interruption pattern compiles")
});

/// The shift-log lines of `which` kind written since the last `shift started`.
#[must_use]
pub fn log_lines(log: &str, which: LogLines) -> Vec<String> {
    let lines = scrub(log);
    let start = lines
        .iter()
        .rposition(|l| l.to_lowercase().contains("shift started"))
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    let mut last = None;
    for line in &lines[start..] {
        let t = trim(line);
        if t.is_empty() {
            continue;
        }
        let l = t.to_lowercase();
        match which {
            LogLines::Handover if l.contains("handover") => last = Some(t.to_owned()),
            LogLines::ListChanges if l.contains("punch list changed:") => out.push(t.to_owned()),
            LogLines::ToolsAdded if l.contains("tools added for a worker on the ") => {
                out.push(t.to_owned());
            }
            LogLines::Interruptions if INTERRUPTION.is_match(&l) => out.push(t.to_owned()),
            _ => {}
        }
    }
    out.extend(last);
    out
}

/// A decision still waiting for the owner: its text, its Default and its Rollback.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Parked {
    pub title: String,
    pub default: String,
    pub rollback: String,
}

#[derive(Default)]
struct ParkScan<'a> {
    dispositions: &'a str,
    out: Vec<Parked>,
    open: bool,
    mode: char,
    field: char,
    blank: bool,
    cur: Parked,
}

static DEF_RB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):(\*\*)?").expect("the field pattern compiles")
});

impl ParkScan<'_> {
    fn add(&mut self, s: &str) {
        let s = trim(s);
        if s.is_empty() {
            return;
        }
        let into = match self.field {
            'd' => &mut self.cur.default,
            'r' => &mut self.cur.rollback,
            _ => &mut self.cur.title,
        };
        if !into.is_empty() {
            into.push(' ');
        }
        into.push_str(s);
    }

    fn flush(&mut self) {
        let all = format!(
            "{} {} {}",
            self.cur.title, self.cur.default, self.cur.rollback
        )
        .to_lowercase();
        let answered = Regex::new(&format!(" {DOT} ({})", self.dispositions))
            .is_ok_and(|re| re.is_match(&all))
            || crate::decision::settled(&all);
        let p = std::mem::take(&mut self.cur);
        if self.open && !p.title.is_empty() && !p.title.starts_with("[notice]") && !answered {
            self.out.push(p);
        }
        self.open = false;
        self.mode = ' ';
        self.field = 't';
    }

    fn begin(&mut self, mode: char, s: &str) {
        self.flush();
        self.open = true;
        self.mode = mode;
        self.add(s);
    }

    fn line(&mut self, t: &str) {
        if t.is_empty() {
            self.blank = true;
            if self.mode == 'p' {
                self.flush();
            }
            return;
        }
        if let Some(rest) = t.strip_prefix("###").filter(|r| r.starts_with(' ')) {
            self.begin('h', rest.trim_start_matches(' '));
        } else if ends_entry(t) {
            self.flush();
        } else if let Some(m) = DEF_RB.find(t).filter(|_| self.open) {
            self.start_field(m.as_str().contains("Default"));
            self.add(&t[m.end()..]);
        } else if let Some(rest) = t.strip_prefix("- ") {
            self.bullet(rest);
        } else if !self.open || (self.mode == 'b' && self.blank && !t.starts_with([' ', '·'])) {
            self.begin('p', t);
        } else {
            self.add(t);
        }
        self.blank = false;
    }

    /// A `Default:` or `Rollback:` label: what follows fills that field afresh.
    fn start_field(&mut self, default: bool) {
        if default {
            self.field = 'd';
            self.cur.default.clear();
        } else {
            self.field = 'r';
            self.cur.rollback.clear();
        }
    }

    /// A bullet: a line of the open heading's entry, or an entry of its own.
    fn bullet(&mut self, rest: &str) {
        if self.open && self.mode == 'h' {
            self.add(rest);
        } else {
            self.begin('b', rest);
        }
    }
}

/// Whether a line ends the entry before it without starting one: a heading, a filed pointer or
/// an empty-section notice.
fn ends_entry(t: &str) -> bool {
    t.starts_with('#')
        || t.starts_with("Filed:")
        || t.starts_with("- Filed:")
        || t.starts_with("(empty")
}

/// Every decision below the parking lot's rule that still waits for the owner: a `### ` heading
/// and what is under it, a bullet with its wrapped lines, or a paragraph. Filed pointers, notices
/// and entries carrying one of `dispositions` are skipped.
#[must_use]
pub fn parked(lot: &str, dispositions: &str) -> Vec<Parked> {
    let mut scan = ParkScan {
        dispositions,
        mode: ' ',
        field: 't',
        ..ParkScan::default()
    };
    let mut started = false;
    for raw in scrub(lot) {
        if !started {
            started = raw.trim_end_matches(' ') == "---";
            continue;
        }
        scan.line(raw.trim_end_matches(' '));
    }
    scan.flush();
    scan.out
}

static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}").expect("the date pattern compiles"));

fn snag_row(entry: &str, day: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = entry.split(&format!(" {DOT} ")).collect();
    let disposition = parts
        .get(2)
        .filter(|p| !DATE.is_match(trim(p)) || trim(p).len() != 10)
        .map_or_else(|| "open".to_owned(), |p| trim(p).to_owned());
    let date = DATE.find_iter(entry).last().map(|m| m.as_str());
    let in_shift = day.is_empty() || date.is_some_and(|d| d >= day);
    (!disposition.to_lowercase().starts_with("fixed") && in_shift)
        .then(|| (trim(parts[0]).to_owned(), disposition))
}

/// `(finding, disposition)` for each snag-log entry below the rule that is not fixed and is dated
/// on or after `day` (every entry when `day` is empty). An entry without a disposition is open.
#[must_use]
pub fn snags(log: &str, day: &str) -> Vec<(String, String)> {
    snag_entries(log)
        .iter()
        .filter_map(|entry| snag_row(entry, day))
        .collect()
}

/// Each snag-log entry below the rule: a `- ` bullet with the wrapped and indented lines that
/// belong to it.
#[must_use]
pub fn snag_entries(log: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut started = false;
    let mut entry = String::new();
    let mut flush = |entry: &mut String| {
        if !entry.is_empty() {
            out.push(std::mem::take(entry));
        }
    };
    for raw in scrub(log) {
        if !started {
            started = raw.trim_end_matches(' ') == "---";
            continue;
        }
        let t = raw.trim_end_matches(' ');
        if t.is_empty() || ends_entry(t) {
            flush(&mut entry);
        } else if let Some(rest) = t.strip_prefix("- ") {
            flush(&mut entry);
            trim(rest).clone_into(&mut entry);
        } else if !entry.is_empty() {
            entry.push(' ');
            entry.push_str(trim(t));
        }
    }
    flush(&mut entry);
    out
}

/// Whose a change group is: the item whose mark span a commit landed in, or the commit itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Item(String),
    Commit { hash: String, subject: String },
}

/// One group of commits: lines changed, distinct files, lines added and removed, commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub lines: u64,
    pub files: u64,
    pub added: u64,
    pub removed: u64,
    pub commits: u64,
    pub owner: Owner,
}

/// The shift's history read into change groups.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct History {
    pub first: String,
    pub last: String,
    pub groups: Vec<Group>,
}

/// The item a commit, named by the hash its line gives, was built for by an agent of the shift.
pub type BuiltFor<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Group `git log --numstat` output, whose commit lines read `@@\t<hash>\t<epoch>\t<subject>`,
/// by item: the one `built_for` names, else the one whose usage mark came first at or after the
/// commit.
#[must_use]
pub fn review(marks: &[(i64, String)], built_for: BuiltFor, log: &str) -> History {
    let mut hist = History::default();
    let mut files: Vec<Vec<String>> = Vec::new();
    let mut current: Option<usize> = None;
    for raw in log.split_terminator('\n') {
        if let Some(rest) = raw.strip_prefix("@@\t") {
            current = Some(commit_group(
                &mut hist,
                &mut files,
                (marks, built_for),
                rest,
            ));
        } else if let Some(at) = current {
            add_numstat(&mut hist.groups[at], &mut files[at], raw);
        }
    }
    for group in &mut hist.groups {
        group.lines = group.added + group.removed;
    }
    hist
}

/// A commit line's group, by the item it was built for or whose mark came first at or after it,
/// added when new; the commit counted in it.
fn commit_group(
    hist: &mut History,
    files: &mut Vec<Vec<String>>,
    (marks, built_for): (&[(i64, String)], BuiltFor),
    rest: &str,
) -> usize {
    let mut fields = rest.splitn(3, '\t');
    let (hash, at, subject) = (
        fields.next().unwrap_or(""),
        fields.next().unwrap_or(""),
        fields.next().unwrap_or(""),
    );
    let at: i64 = at.trim().parse().unwrap_or(0);
    if hist.first.is_empty() {
        hash.clone_into(&mut hist.first);
    }
    hash.clone_into(&mut hist.last);
    let marked = || {
        marks
            .iter()
            .find(|(stamp, _)| *stamp >= at)
            .filter(|(_, label)| label != "arm" && !label.is_empty())
            .map(|(_, label)| label.clone())
    };
    let owner = built_for(hash).or_else(marked).map_or_else(
        || Owner::Commit {
            hash: hash.to_owned(),
            subject: subject.to_owned(),
        },
        Owner::Item,
    );
    let at = hist
        .groups
        .iter()
        .position(|existing| existing.owner == owner)
        .unwrap_or_else(|| {
            hist.groups.push(Group {
                lines: 0,
                files: 0,
                added: 0,
                removed: 0,
                commits: 0,
                owner,
            });
            files.push(Vec::new());
            hist.groups.len() - 1
        });
    hist.groups[at].commits += 1;
    at
}

/// One `--numstat` line added to its group: a file counted once, its lines added and removed.
fn add_numstat(group: &mut Group, files: &mut Vec<String>, raw: &str) {
    let mut fields = raw.splitn(3, '\t');
    let (added, removed, path) = (fields.next().unwrap_or(""), fields.next(), fields.next());
    let (Some(removed), Some(path)) = (removed, path) else {
        return;
    };
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if !numeric(added) || !numeric(removed) {
        return;
    }
    if !files.iter().any(|p| p == path) {
        files.push(path.to_owned());
        group.files += 1;
    }
    if let Ok(n) = added.parse::<u64>() {
        group.added += n;
    }
    if let Ok(n) = removed.parse::<u64>() {
        group.removed += n;
    }
}

/// Consecutive `<stamp> · <message>` lines with the same message as one line, `<first> to <last>
/// · <message> (<n> times)`, the last stamp without its date when the day is the same.
#[must_use]
pub fn collapse_repeats(lines: &[String]) -> Vec<String> {
    let sep = format!(" {DOT} ");
    let mut out = Vec::new();
    let mut run: Option<Run> = None;
    for line in lines {
        let (stamp, msg) = line
            .split_once(&sep)
            .map_or((String::new(), line.clone()), |(s, m)| {
                (s.to_owned(), m.to_owned())
            });
        if let Some(r) = run.as_mut().filter(|r| r.repeats(&stamp, &msg)) {
            r.n += 1;
            r.last = stamp;
            continue;
        }
        out.extend(run.take().map(|r| r.line(&sep)));
        run = Some(Run {
            msg,
            first: stamp.clone(),
            last: stamp,
            line: line.clone(),
            n: 1,
        });
    }
    out.extend(run.map(|r| r.line(&sep)));
    out
}

/// Consecutive lines with one message: the message, the first and last stamps, the first line
/// as written, and how many.
struct Run {
    msg: String,
    first: String,
    last: String,
    line: String,
    n: usize,
}

impl Run {
    /// Whether a stamped line with `msg` continues the run of lines.
    fn repeats(&self, stamp: &str, msg: &str) -> bool {
        !stamp.is_empty() && !self.first.is_empty() && msg == self.msg
    }

    /// The shift as one line: the line itself when it ran once.
    fn line(self, sep: &str) -> String {
        if self.n == 1 {
            return self.line;
        }
        let shown = if self.first.get(..10) == self.last.get(..10) {
            self.last.get(11..).unwrap_or("").to_owned()
        } else {
            self.last
        };
        format!(
            "{} to {shown}{sep}{} ({} times)",
            self.first, self.msg, self.n
        )
    }
}

/// Take `value` unless an earlier entry already gave a non-empty one.
fn fill(slot: &mut Option<String>, value: &str) {
    if slot.as_deref().unwrap_or("").is_empty() {
        *slot = Some(value.to_owned());
    }
}

/// The opportunity the map marks `Status: building`: its title, current phase and next action.
/// The template's illustration sits in an HTML comment and is skipped.
#[must_use]
pub fn building(map: &str) -> Option<(String, String, String)> {
    let (mut title, mut phase, mut next) = (None::<String>, None::<String>, None::<String>);
    let (mut comment, mut current, mut in_build) = (false, String::new(), false);
    for line in scrub(map) {
        if line.contains("<!--") {
            comment = true;
        }
        if line.contains("-->") {
            comment = false;
            continue;
        }
        if comment {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("###")
            .filter(|r| r.starts_with(char::is_whitespace))
        {
            rest.trim_start().trim_end().clone_into(&mut current);
            in_build = false;
        } else if line
            .strip_prefix("Status:")
            .is_some_and(|r| r.trim() == "building")
        {
            in_build = true;
            fill(&mut title, &current);
        } else if let Some(v) = line.strip_prefix("Current phase:").filter(|_| in_build) {
            fill(&mut phase, v.trim_start());
        } else if let Some(v) = line.strip_prefix("Next:").filter(|_| in_build) {
            fill(&mut next, v.trim_start());
        }
    }
    title.map(|t| (t, phase.unwrap_or_default(), next.unwrap_or_default()))
}

/// The commands `text` names: those a commands-only bullet holds, else each backtick span that is
/// a command. Never one with a `<placeholder>`.
pub(crate) fn named_commands(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let bullet = if trimmed.starts_with(['-', '*', '+']) {
        trimmed.to_owned()
    } else {
        format!("- {trimmed}")
    };
    if let Some(found) = only_commands(&bullet) {
        return found;
    }
    let mut out = Vec::new();
    push_commands(trimmed, &mut out);
    out
}

/// The commands under the punch list's `## Gates`, byte-ordered and once each: what a bullet holds in
/// backticks and nothing else beside, each line of a fenced block, and in running text a span with
/// words after the program. Never one with a `<placeholder>`.
#[must_use]
pub fn gate_commands(punch: &str) -> Vec<String> {
    // A last line with no newline is not read, as a shell `read` loop leaves it.
    let complete = punch.rfind('\n').map_or("", |i| &punch[..=i]);
    let is_gates = |line: &str| line.starts_with("## Gates");
    let section = complete
        .split_terminator('\n')
        .skip_while(|line| !is_gates(line))
        .filter(|line| !is_gates(line))
        .take_while(|line| !line.starts_with("## "));
    let mut out = Vec::new();
    let mut fenced = false;
    for line in section {
        let bare = line.trim();
        if crate::punch::FENCES.iter().any(|f| bare.starts_with(f)) {
            fenced = !fenced;
        } else if fenced {
            let command = bare.strip_prefix("$ ").unwrap_or(bare);
            if !command.is_empty() && !command.starts_with('#') && !has_placeholder(command) {
                out.push(command.to_owned());
            }
        } else if let Some(commands) = only_commands(line).or_else(|| in_table(bare)) {
            out.extend(commands);
        } else {
            push_commands(line, &mut out);
        }
    }
    out.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    out.dedup();
    out
}

/// The commands in a row of a table, whose one cell in backticks holds nothing else; `None` for any
/// other line. A `|` of a command is written `\|` there.
fn in_table(line: &str) -> Option<Vec<String>> {
    const PIPE: &str = "\u{1f}";
    let row = line.strip_prefix('|')?.replace("\\|", PIPE);
    let mut cells = row.split('|').filter(|cell| cell.contains('`'));
    let (Some(cell), None) = (cells.next(), cells.next()) else {
        return None;
    };
    only_commands(&format!("- {}", cell.trim().replace(PIPE, "|")))
}

/// The spans in backticks of a bullet that holds nothing else, a label such as `Item gate:` and the
/// signs between them aside; `None` for any other line.
pub(crate) fn only_commands(line: &str) -> Option<Vec<String>> {
    let bullet = line.trim_start().strip_prefix(['-', '*', '+'])?;
    let listed = match bullet.split_once(':') {
        Some((label, rest)) if !label.contains('`') => rest,
        _ => bullet,
    };
    let pieces: Vec<&str> = listed.split('`').collect();
    let is_sign = |c: char| c.is_whitespace() || ",;.+&*".contains(c);
    let beside = |text: &&str| {
        text.split(is_sign)
            .all(|w| matches!(w, "" | "and" | "then"))
    };
    let closed = pieces.len() >= 3 && pieces.len() % 2 == 1;
    (closed && pieces.iter().step_by(2).all(beside)).then(|| {
        let spans = pieces.iter().skip(1).step_by(2).map(|s| s.trim());
        spans
            .filter(|s| !s.is_empty() && !has_placeholder(s))
            .map(str::to_owned)
            .collect()
    })
}

fn has_placeholder(command: &str) -> bool {
    command
        .find('<')
        .is_some_and(|i| command[i..].contains('>'))
}

/// Adds each backtick span of `line` that is a command.
fn push_commands(line: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some((_, after)) = rest.split_once('`') {
        let (cmd, tail) = after.split_once('`').unwrap_or((after, ""));
        rest = tail;
        if is_command(cmd) {
            out.push(cmd.to_owned());
        }
        if tail.is_empty() && !after.contains('`') {
            break;
        }
    }
}

fn is_command(cmd: &str) -> bool {
    if has_placeholder(cmd) {
        return false;
    }
    let chars: Vec<char> = cmd.chars().collect();
    chars.iter().enumerate().any(|(i, c)| {
        c.is_alphanumeric()
            && chars.get(i + 1).is_some_and(|n| n.is_whitespace())
            && chars[i + 1..].iter().any(|n| !n.is_whitespace())
    })
}

/// One row of the review section's ordering: the item's signals, then its change group.
#[derive(Debug, Clone)]
pub struct Signaled {
    pub evidence: u64,
    pub parked: u64,
    pub snags: u64,
    pub sessions: u64,
    pub group: Group,
}

impl Signaled {
    fn tail(&self) -> String {
        match &self.group.owner {
            Owner::Item(label) => format!("i\u{1f}{label}\u{1f}"),
            Owner::Commit { hash, subject } => format!("c\u{1f}{hash}\u{1f}{subject}"),
        }
    }

    fn line(&self) -> String {
        let g = &self.group;
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.evidence,
            self.parked,
            self.snags,
            self.sessions,
            g.lines,
            g.files,
            g.added,
            g.removed,
            g.commits,
            self.tail()
        )
    }
}

/// Where review should start: most evidence problems, parked decisions, snags, sessions, lines and
/// files first, then by owner, as the shell's `sort` orders the rows.
pub fn order_review(rows: &mut [Signaled]) {
    rows.sort_by(|a, b| {
        let keys = |s: &Signaled| {
            [
                s.evidence,
                s.parked,
                s.snags,
                s.sessions,
                s.group.lines,
                s.group.files,
            ]
        };
        keys(b)
            .cmp(&keys(a))
            .then_with(|| a.tail().as_bytes().cmp(b.tail().as_bytes()))
            .then_with(|| a.line().as_bytes().cmp(b.line().as_bytes()))
            .then(Ordering::Equal)
    });
}

#[cfg(test)]
mod report_tests {
    use super::*;

    #[test]
    fn a_morning_report_lists_the_sections_it_names_in_its_order() {
        let text = "# Short\n\n## Sections\n\n- **Next step** (`next`) — open items.\n- **Items** (`items`) — one line each.\n- **Mine** (`mine`) — unknown.\n\n## Example\n\n- **Usage** (`usage`)\n";
        assert_eq!(report_sections(text), vec!["next", "items"]);
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;

    #[test]
    fn the_tools_added_since_the_shift_started_are_read() {
        let log = "- 01:00 · shift started\n\
- 01:05 · tools added for a worker on the claude host: Bash, which it cannot run without; rules.json still leaves it out\n\
- 02:00 · shift started\n- 02:04 · revived the session\n\
- 02:05 · tools added for a worker on the claude host: Skill, which it cannot run without; rules.json still leaves it out\n";
        assert_eq!(
            log_lines(log, LogLines::ToolsAdded),
            ["- 02:05 · tools added for a worker on the claude host: Skill, which it cannot run without; rules.json still leaves it out"]
        );
    }
}
