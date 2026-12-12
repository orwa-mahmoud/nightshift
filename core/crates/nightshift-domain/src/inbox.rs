//! The parking lot and the snag log, read entry by entry. An entry is a top-level `- ` bullet with
//! its wrapped lines, its indented lines and any `Default:` or `Rollback:` line, blank lines between
//! them included. An unindented line after a blank line ends it, and so does a heading, a `---`
//! rule, a `Filed:` pointer or the `(empty)` placeholder. Any other text is a paragraph.

use std::sync::LazyLock;

use regex::Regex;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):").expect("compiles"));
static RULE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^--- *$").expect("compiles"));
static POINTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(- )?Filed:").expect("compiles"));
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\r?\n[ \t]*").expect("compiles"));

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
    let mut inbox = Inbox::default();
    let mut buf: Option<(usize, String)> = None;
    let (mut blank, mut para) = (false, false);
    let flush = |buf: &mut Option<(usize, String)>, inbox: &mut Inbox| {
        if let Some((start, text)) = buf.take() {
            inbox.pieces.push(Piece::Entry { start, text });
        }
    };
    for (index, line) in text.split_terminator('\n').enumerate() {
        let number = index + 1;
        let t = plain(line);
        if t.is_empty() {
            if let Some((_, text)) = buf.as_mut() {
                text.push('\n');
                text.push_str(line);
                blank = true;
            } else {
                inbox.pieces.push(Piece::Kept(line.to_owned()));
            }
            para = false;
            continue;
        }
        if RULE.is_match(&t) {
            flush(&mut buf, &mut inbox);
            blank = false;
            para = false;
            inbox.pieces.push(Piece::Kept(line.to_owned()));
            inbox.rule.get_or_insert(number);
            continue;
        }
        if t.starts_with('#') || POINTER.is_match(&t) || t.starts_with("(empty") {
            flush(&mut buf, &mut inbox);
            blank = false;
            para = false;
            inbox.pieces.push(Piece::Kept(line.to_owned()));
            continue;
        }
        if buf.is_some() && MARKER.is_match(&t) {
            if let Some((_, text)) = buf.as_mut() {
                text.push('\n');
                text.push_str(line);
            }
            blank = false;
            continue;
        }
        if t.starts_with("- ") {
            flush(&mut buf, &mut inbox);
            blank = false;
            buf = Some((number, line.to_owned()));
            para = false;
            continue;
        }
        if buf.is_some() && (!blank || t.starts_with(' ')) {
            if let Some((_, text)) = buf.as_mut() {
                text.push('\n');
                text.push_str(line);
            }
            blank = false;
            continue;
        }
        flush(&mut buf, &mut inbox);
        blank = false;
        inbox.pieces.push(Piece::Kept(line.to_owned()));
        if !para {
            inbox.paragraphs.push((number, t));
        }
        para = true;
    }
    flush(&mut buf, &mut inbox);
    inbox
}

/// Whether an entry carries one of the dispositions (a `|` alternation), after a ` · `; `*`
/// counts every entry with text.
#[must_use]
pub fn handled(entry: &str, dispositions: &str) -> bool {
    if dispositions == "*" {
        return entry.chars().any(|c| !c.is_whitespace());
    }
    let joined = JOIN.replace_all(entry, " ").to_lowercase();
    Regex::new(&format!(" · ({dispositions})")).is_ok_and(|re| re.is_match(&joined))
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

    /// Split into what stays and what is filed: entries with a disposition are filed; with
    /// `lift`, the open ones are.
    #[must_use]
    pub fn split(&self, dispositions: &str, lift: bool) -> (String, String) {
        let (mut stays, mut filed) = (String::new(), String::new());
        for piece in &self.pieces {
            match piece {
                Piece::Kept(line) => {
                    stays.push_str(line);
                    stays.push('\n');
                }
                Piece::Entry { text, .. } => {
                    let goes = handled(text, dispositions) != lift;
                    let out = if goes { &mut filed } else { &mut stays };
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

    fn entries(&self) -> impl Iterator<Item = (usize, &String)> {
        self.pieces.iter().filter_map(|p| match p {
            Piece::Entry { start, text } => Some((*start, text)),
            Piece::Kept(_) => None,
        })
    }
}
