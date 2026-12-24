//! The parking lot and the snag log, read entry by entry. An entry is a top-level `- ` bullet with
//! its wrapped lines, its indented lines and any `Default:` or `Rollback:` line, blank lines between
//! them included. An unindented line after a blank line ends it, and so does a heading, a `---`
//! rule, a `Filed:` or `Carried forward:` pointer or the `(empty)` placeholder. A line that opens with
//! a `·` goes on with the entry above it wherever it stands: an answer is often added that way. Any
//! other text is a paragraph.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::decision;
use crate::fence::Fences;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):").expect("compiles"));
static RULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^--- *$").expect("compiles"));
static POINTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(- )?(Filed|Carried forward):").expect("compiles"));
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\r?\n[ \t]*").expect("compiles"));
/// An entry's words that it went on as a draft or into a plan, at the start of a clause: "moved to
/// draft nqcw", "kept for later as a draft", "added to the plan [Quality](…)".
static MOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?: · |; )(?:it )?(?:(?:is|was) )?(?:now|(?:moved|kept|added|turned|put|staged|carried|became|made|filed)(?: for later)?)(?: (?:to|in|into|as|on))?(?: (?:a|the))?(?: new)? \[?(?:drafts?|plan)\b",
    )
    .expect("compiles")
});

/// One piece of the file, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// A line that is no entry, kept as written.
    Kept(String),
    /// An entry and the line it starts on.
    Entry { start: usize, text: String },
}

/// A file read into pieces, with its paragraphs and its first rule.
#[derive(Debug, Clone, Default)]
pub struct Inbox {
    pub pieces: Vec<Piece>,
    /// The first line of each paragraph, with its line number.
    pub paragraphs: Vec<(usize, String)>,
    /// The line of the first `---` rule.
    pub rule: Option<usize>,
}

/// What opens an entry that stands under a heading of its own in a parking lot.
pub(crate) const HEADING: &str = "### ";
/// What parts the clauses of an entry, and opens one added on a line of its own.
const CLAUSE: char = '·';
/// What opens the line that stands for the entries of a list that holds none.
const EMPTY: &str = "(empty";
/// What a page of decisions opens with.
pub const PAGE_HEAD: &str = "Answer a decision in its own file, or with `ns decide`.";

/// The line as it is classified: control characters as spaces, trailing spaces gone.
fn plain(line: &str) -> String {
    let t: String = line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    t.trim_end_matches(' ').to_owned()
}

/// Read a file's text.
#[must_use]
pub fn read(text: &str) -> Inbox {
    read_with(text, Reader::default())
}

/// Read a parking lot, where a decision may also stand under a `### ` heading of its own: what is
/// below that heading, its bullets too, is one entry.
#[must_use]
pub fn read_lot(text: &str) -> Inbox {
    read_with(
        text,
        Reader {
            headed: Headed::Outside,
            ..Reader::default()
        },
    )
}

/// An entry that stands under a heading as the bullet it would be: the heading, then what is below
/// it as its next clause. Any other entry is as written.
#[must_use]
pub fn as_bullet(entry: &str) -> Cow<'_, str> {
    let Some(headed) = entry.strip_prefix(HEADING) else {
        return Cow::Borrowed(entry);
    };
    let (heading, below) = headed.split_once('\n').unwrap_or((headed, ""));
    let mut out = format!("- {}", heading.trim());
    let mut parted = false;
    for line in below.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
        out.push_str("\n  ");
        if !parted && !MARKER.is_match(line) {
            parted = true;
            if !line.trim_start().starts_with(CLAUSE) {
                out.push_str("· ");
            }
        }
        out.push_str(line);
    }
    Cow::Owned(out)
}

/// What a list still holds once entries left it: no `(empty)` line, and one blank line where there
/// were several. Each line it keeps ends in a newline.
#[must_use]
pub fn closed_up(left: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for line in left
        .split_terminator('\n')
        .filter(|l| !l.starts_with(EMPTY))
    {
        if line.trim().is_empty() {
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push('\n');
        }
        gap = false;
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn read_with(text: &str, mut reader: Reader) -> Inbox {
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let blocks = Fences::of(&lines);
    // A block over an entry with its clauses is two fences that were never closed.
    let is_code = |start: usize| {
        !lines[start..]
            .iter()
            .enumerate()
            .take_while(|(on, _)| blocks.around(start + on) == Some(start))
            .any(|(_, line)| line.starts_with("- ") && line.contains(decision::SEPARATOR))
    };
    let mut within = None;
    for (index, line) in lines.iter().enumerate() {
        match blocks.around(index) {
            Some(start) if start == index => {
                within = is_code(start).then_some(start);
                reader.line(index + 1, line);
            }
            Some(start) if within == Some(start) => reader.code(line),
            _ => reader.line(index + 1, line),
        }
    }
    reader.flush();
    reader.inbox
}

/// How a `### ` heading reads.
#[derive(Default, PartialEq, Eq)]
enum Headed {
    /// As any other heading: it groups the entries below it.
    #[default]
    Groups,
    /// It opens an entry, and none is being gathered under one.
    Outside,
    /// The entry being gathered stands under one.
    Within,
}

/// A file being read line by line: the entry being gathered, whether a blank line just passed,
/// and whether a paragraph is open.
#[derive(Default)]
struct Reader {
    inbox: Inbox,
    buf: Option<(usize, String)>,
    blank: bool,
    para: bool,
    headed: Headed,
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) {
        let t = plain(line);
        if t.is_empty() {
            self.blank_line(line);
            return;
        }
        if RULE.is_match(&t) {
            self.kept(line);
            self.para = false;
            self.inbox.rule.get_or_insert(number);
            return;
        }
        if self.headed != Headed::Groups && t.starts_with(HEADING) {
            self.flush();
            self.blank = false;
            self.buf = Some((number, line.to_owned()));
            self.headed = Headed::Within;
            self.para = false;
            return;
        }
        if t.starts_with('#') || POINTER.is_match(&t) || t.starts_with(EMPTY) {
            self.kept(line);
            self.para = false;
            return;
        }
        let goes_on = MARKER.is_match(&t) || t.starts_with(CLAUSE) || self.headed == Headed::Within;
        if self.buf.is_some() && goes_on {
            self.append(line);
            return;
        }
        if t.starts_with("- ") {
            self.flush();
            self.blank = false;
            self.buf = Some((number, line.to_owned()));
            self.para = false;
            return;
        }
        if self.buf.is_some() && (!self.blank || t.starts_with(' ')) {
            self.append(line);
            return;
        }
        self.kept(line);
        if !self.para {
            self.inbox.paragraphs.push((number, t));
        }
        self.para = true;
    }

    /// Ends the entry being gathered.
    fn flush(&mut self) {
        if self.headed == Headed::Within {
            self.headed = Headed::Outside;
        }
        if let Some((start, text)) = self.buf.take() {
            self.inbox.pieces.push(Piece::Entry { start, text });
        }
    }

    /// A line outside every entry, kept as written.
    fn kept(&mut self, line: &str) {
        self.flush();
        self.blank = false;
        self.inbox.pieces.push(Piece::Kept(line.to_owned()));
    }

    /// A line of a code block below its first, which stays with it whatever it looks like.
    fn code(&mut self, line: &str) {
        if self.buf.is_some() {
            self.append(line);
        } else {
            self.inbox.pieces.push(Piece::Kept(line.to_owned()));
        }
    }

    /// A line of the entry being gathered.
    fn append(&mut self, line: &str) {
        if let Some((_, text)) = self.buf.as_mut() {
            text.push('\n');
            text.push_str(line);
        }
        self.blank = false;
    }

    /// A blank line: part of the entry being gathered, else kept; it ends a paragraph.
    fn blank_line(&mut self, line: &str) {
        if let Some((_, text)) = self.buf.as_mut() {
            text.push('\n');
            text.push_str(line);
            self.blank = true;
        } else {
            self.inbox.pieces.push(Piece::Kept(line.to_owned()));
        }
        self.para = false;
    }
}

/// Whether an entry carries one of the dispositions (a `|` alternation), after a ` · `, or says it
/// went on as a draft or into a plan, which now holds it; `*` counts every entry with text.
#[must_use]
pub fn handled(entry: &str, dispositions: &str) -> bool {
    if dispositions == "*" {
        return entry.chars().any(|c| !c.is_whitespace());
    }
    let joined = JOIN.replace_all(entry, " ").to_lowercase();
    MOVED.is_match(&joined)
        || Regex::new(&format!(" · ({dispositions})")).is_ok_and(|re| re.is_match(&joined))
        // Where an answer settles an entry, one is known in every form it is written in.
        || dispositions.split('|').any(|word| word == "answered") && decision::settled(entry)
}

/// An entry's key: its first line without the leading `- `, cut at the first ` · `, trimmed.
#[must_use]
pub fn key(entry: &str) -> String {
    let first = entry.split('\n').next().unwrap_or_default();
    let first = first.strip_prefix("- ").unwrap_or(first);
    let cut = first.find(" · ").map_or(first, |at| &first[..at]);
    cut.trim_matches(' ').to_owned()
}

impl Inbox {
    fn below_rule(&self, line: usize) -> bool {
        self.rule.is_none_or(|rule| line > rule)
    }

    /// The words of every entry below the rule, in order.
    pub fn below(&self) -> impl Iterator<Item = &str> {
        self.placed().map(|(_, text)| text)
    }

    /// The words of every entry below the rule, in order, each with the line it starts on.
    pub fn placed(&self) -> impl Iterator<Item = (usize, &str)> {
        self.entries()
            .filter(|(start, _)| self.below_rule(*start))
            .map(|(start, text)| (start, text.trim_end()))
            .filter(|(_, text)| !text.is_empty())
    }

    /// Split into what stays and what is filed: entries with a disposition are filed; with
    /// `lift`, the open ones are.
    #[must_use]
    pub fn split(&self, dispositions: &str, lift: bool) -> (String, String) {
        self.part(|entry| handled(entry, dispositions) != lift)
    }

    /// Split into what stays and the entries `goes` picks.
    #[must_use]
    pub fn part(&self, goes: impl Fn(&str) -> bool) -> (String, String) {
        let (mut stays, mut filed) = (String::new(), String::new());
        for piece in &self.pieces {
            match piece {
                Piece::Kept(line) => {
                    stays.push_str(line);
                    stays.push('\n');
                }
                Piece::Entry { text, .. } => {
                    let out = if goes(text) { &mut filed } else { &mut stays };
                    out.push_str(text);
                    out.push('\n');
                }
            }
        }
        (stays, filed)
    }

    /// The first line of each entry with none of the dispositions, below the rule, with its line.
    #[must_use]
    pub fn open(&self, dispositions: &str) -> Vec<(usize, String)> {
        self.entries()
            .filter(|(_, text)| !handled(text, dispositions))
            .filter(|(start, _)| self.below_rule(*start))
            .map(|(start, text)| {
                (
                    start,
                    text.split('\n').next().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    /// The key of every entry below the rule.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.entries()
            .filter(|(start, _)| self.below_rule(*start))
            .map(|(_, text)| key(text))
            .filter(|k| !k.is_empty())
            .collect()
    }

    /// The key of each open entry below the rule whose text holds ` · <marker>`.
    #[must_use]
    pub fn waiting(&self, dispositions: &str, marker: &str) -> Vec<String> {
        let needle = format!(" · {}", marker.to_lowercase());
        self.entries()
            .filter(|(start, _)| self.below_rule(*start))
            .filter(|(_, text)| !handled(text, dispositions))
            .filter(|(_, text)| JOIN.replace_all(text, " ").to_lowercase().contains(&needle))
            .map(|(_, text)| {
                key(text)
                    .trim_end_matches('\r')
                    .trim_end_matches(' ')
                    .to_owned()
            })
            .filter(|k| !k.is_empty())
            .collect()
    }

    /// The first line of each paragraph below the rule, with its line.
    #[must_use]
    pub fn strays(&self) -> Vec<(usize, String)> {
        self.paragraphs
            .iter()
            .filter(|(line, _)| self.below_rule(*line))
            .cloned()
            .collect()
    }

    /// Every entry, with the line it starts on.
    pub fn entries(&self) -> impl Iterator<Item = (usize, &String)> {
        self.pieces.iter().filter_map(|p| match p {
            Piece::Entry { start, text } => Some((*start, text)),
            Piece::Kept(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_block_in_an_entry_is_part_of_it() {
        let shown = "- The build fails · seen twice\n```yaml\n# the job\n---\n- run: make\n\n  all\n```\n  · fixed in ab12\n";
        let text = format!("# Snag Log\n\n---\n\n{shown}- Another · seen once\n");
        let read = read(&text);
        assert_eq!(read.keys(), ["The build fails", "Another"]);
        assert_eq!(read.open("fixed").len(), 1);
        assert_eq!(read.below().next(), Some(shown.trim_end()));
    }

    #[test]
    fn a_block_left_open_takes_no_entry_below_it() {
        let text = "- One · seen\n```\nlog\n- Two · seen\n- Three · seen\n```\nmore\n```\n";
        assert_eq!(read(text).keys(), ["One", "Two", "Three"]);
    }
}
