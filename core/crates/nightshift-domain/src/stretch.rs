//! Whose a stretch of the Coordinator's work is. Work goes to the item whose receipt was written
//! last, so an item whose receipt is first written when its work is over would lose that work to the
//! item before it. What is kept here is each item's first writing: the stretch it was written in and
//! its words. A receipt that was whole from its first writing says the stretch before it was its own.

use crate::session_words::{decode, encode, extra, fields};
use crate::usage_turns::enc;

/// The field of a session line that names the item its work is counted with, when the two could not
/// be told apart.
pub const COUNTED_FIELD: &str = "counted";

/// An item's first writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct First {
    pub label: String,
    /// The number of the mark that closes the stretch it was written in; `0` when there is none to
    /// ask about, such as for a receipt written before the shift was watched.
    pub stretch: usize,
    /// Whether the item was ticked since, and the stretch given to whom it belongs.
    pub settled: bool,
    pub words: String,
    /// The mark that closed the item's work at a later writing, and its words then, when another
    /// item's receipt was the next one written.
    pub later: Option<(usize, String)>,
}

impl First {
    /// The record's line, without its newline.
    #[must_use]
    pub fn line(&self) -> String {
        let (mark, later) = self
            .later
            .as_ref()
            .map_or((String::new(), ""), |(n, words)| (n.to_string(), words));
        format!(
            "{}\t{}\t{}\t{}\t{mark}\t{}",
            encode(&self.label),
            self.stretch,
            if self.settled { "settled" } else { "open" },
            on_one_line(&self.words),
            on_one_line(later)
        )
    }

    /// Whether the first writing already was the finished receipt that reads `now`.
    #[must_use]
    pub fn was_whole(&self, now: &str) -> bool {
        self.stretch > 0 && whole(&self.words, now)
    }

    /// Whether the item, which reads `now` and is done, was finished before the stretch `mark`
    /// closes began.
    #[must_use]
    pub fn over_before(&self, mark: usize, now: &str) -> bool {
        (self.stretch < mark && self.was_whole(now))
            || self
                .later
                .as_ref()
                .is_some_and(|(n, words)| *n < mark && whole(words, now))
    }
}

fn on_one_line(words: &str) -> String {
    encode(words).replace('\n', "%0A")
}

fn as_written(words: &str) -> String {
    decode(&words.replace("%0A", "\n"))
}

/// The first writings a record holds.
#[must_use]
pub fn read(text: &str) -> Vec<First> {
    text.lines()
        .filter_map(|line| {
            let mut cells = line.split('\t');
            Some(First {
                label: decode(cells.next().filter(|l| !l.is_empty())?),
                stretch: cells.next()?.parse().ok()?,
                settled: cells.next()? == "settled",
                words: as_written(cells.next()?),
                later: cells
                    .next()
                    .and_then(|n| n.parse().ok())
                    .map(|n| (n, as_written(cells.next().unwrap_or("")))),
            })
        })
        .collect()
}

/// The headings of `text` that have words under them.
fn told(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut heading = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with("##") {
            heading = Some(line);
        } else if !line.is_empty() {
            out.extend(heading.take());
        }
    }
    out
}

/// Whether a receipt that first read `first` and reads `now` was finished from the start: nothing in
/// it changed, or each of its sections already had its words. A paragraph on work in progress is
/// neither.
#[must_use]
pub fn whole(first: &str, now: &str) -> bool {
    if first.trim() == now.trim() {
        return true;
    }
    let (before, after) = (told(first), told(now));
    after.len() > 1 && after.iter().all(|heading| before.contains(heading))
}

/// The session line in `data` that closed at `checkpoint`, worked by `shift` itself.
#[must_use]
pub fn closed_at<'a>(data: &'a str, checkpoint: &str, shift: &str) -> Option<&'a str> {
    data.lines().find(|line| {
        let by = crate::session_words::shift_of(line);
        extra(line, "checkpoint") == checkpoint && (by.is_empty() || by == shift)
    })
}

/// How a session line says it ended.
#[must_use]
pub fn ended(line: &str) -> &str {
    fields(line).get(6).copied().unwrap_or("")
}

/// `data` with `line` in its place by start time.
#[must_use]
pub fn with_line(data: &str, line: &str) -> String {
    let start = |l: &str| fields(l).get(1).and_then(|s| s.parse::<i64>().ok());
    let mut out: Vec<&str> = data.lines().filter(|l| !l.is_empty()).collect();
    let at = out
        .iter()
        .position(|l| start(l) >= start(line))
        .unwrap_or(out.len());
    out.insert(at, line);
    out.join("\n")
}

/// The session line `line` once its work is counted with the item `with`: a figure of nothing is a
/// figure that was not measured.
#[must_use]
pub fn counted(line: &str, with: &str) -> String {
    // Beside a figure of its own, a nought is measured like the rest.
    let nothing = is_nothing(line);
    let mut out: Vec<String> = fields(line)
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let figure = nothing && (3..6).contains(&i) && *f == "0";
            let named = nothing && i >= 7 && ["cw=0", "cr=0", "rea=0", "paused=0"].contains(f);
            if figure {
                "-".to_owned()
            } else if named {
                f.replace("=0", "=-")
            } else {
                (*f).to_owned()
            }
        })
        .collect();
    out.push(format!("{COUNTED_FIELD}={}", encode(with)));
    out.join(" ")
}

/// The item the work of these session lines is counted with, when one of them says so.
#[must_use]
pub fn counted_with(data: &str) -> Option<String> {
    data.lines()
        .map(|line| extra(line, COUNTED_FIELD))
        .find(|label| !label.is_empty())
        .map(decode)
}

/// Whether these session lines hold no figure at all: no time, no tokens and no turn.
#[must_use]
pub fn is_nothing(data: &str) -> bool {
    data.lines().filter(|l| !l.is_empty()).all(|line| {
        let f = fields(line);
        (3..6).all(|i| f.get(i).is_none_or(|v| matches!(*v, "0" | "-")))
            && extra(line, "turn").is_empty()
    })
}

/// The words that name the item a figure is counted with.
#[must_use]
pub fn counted_words(item: &str) -> String {
    format!("counted with “{item}”")
}

/// The marks with the one numbered `mark` charged to `label`.
#[must_use]
pub fn relabelled(marks: &str, mark: usize, label: &str) -> String {
    let mut out = String::new();
    for (n, line) in marks.lines().enumerate() {
        if n + 1 == mark {
            let mut cells: Vec<&str> = line.split('\t').collect();
            if let Some(cell) = cells.get_mut(1) {
                *cell = label;
            }
            out.push_str(&cells.join("\t"));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The turn ledger with the session of `from` that closed at `mark` made one of `to`.
#[must_use]
pub fn turns_given(ledger: &str, mark: usize, from: &str, to: &str) -> String {
    let (was, is) = (
        format!("{}@{mark}", enc(from)),
        format!("{}@{mark}", enc(to)),
    );
    ledger
        .lines()
        .map(|line| {
            let mut cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
            if let Some(covered) = cells.get_mut(3) {
                *covered = covered
                    .split(';')
                    .map(|one| if one == was { is.as_str() } else { one })
                    .collect::<Vec<_>>()
                    .join(";");
            }
            cells.join("\t") + "\n"
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{counted, counted_with, read, relabelled, turns_given, whole, with_line, First};

    const DONE: &str =
        "# 1. One\n\n## What was delivered\n\nIt adds.\n\n## Outputs\n\nCommit abc.\n";

    #[test]
    fn a_receipt_is_whole_from_the_start_when_its_sections_had_their_words() {
        assert!(whole(DONE, DONE));
        assert!(whole(DONE, &DONE.replace("abc", "abd1234, on the branch")));
        let begun = "# 1. One\n\n## What was delivered\n\nIn progress: reading.\n";
        assert!(!whole(begun, DONE));
        assert!(!whole("# 1. One\n\nReading the code first.\n", DONE));
        assert!(!whole("", DONE));
        let empty = "## What was delivered\n\nWorking on it.\n\n## Outputs\n";
        assert!(!whole(empty, DONE));
        // Whatever level its sections are at.
        let deep = DONE.replace("## ", "### ");
        assert!(whole(&deep, &deep.replace("abc", "abd1234")));
    }

    #[test]
    fn a_first_writing_reads_back_as_it_was_kept() {
        let first = First {
            label: "2. Fifty % off".to_owned(),
            stretch: 4,
            settled: false,
            words: DONE.to_owned(),
            later: None,
        };
        let again = First {
            later: Some((6, "More.\n\nAnd more.".to_owned())),
            ..first.clone()
        };
        let text = format!("{}\n{}\n", first.line(), again.line());
        assert_eq!(read(&text), [first, again]);
    }

    #[test]
    fn an_item_is_over_once_its_receipt_was_finished() {
        let mut one = First {
            label: "1. One".to_owned(),
            stretch: 1,
            settled: true,
            words: "In progress.".to_owned(),
            later: None,
        };
        assert!(!one.over_before(3, DONE));
        one.later = Some((2, DONE.to_owned()));
        assert!(one.over_before(3, DONE));
        assert!(!one.over_before(2, DONE));
    }

    #[test]
    fn a_line_counted_with_another_item_shows_no_nought() {
        let line = "s 10 10 0 0 0 ticked cw=0 cr=0 rea=0 paused=0 host=claude/opus";
        let out = counted(line, "1. One thing");
        assert!(
            out.starts_with("s 10 10 - - - ticked cw=- cr=- rea=- paused=-"),
            "{out}"
        );
        assert_eq!(counted_with(&out).as_deref(), Some("1. One thing"));
        assert_eq!(counted_with(line), None);
        // A figure of its own stays, and so does a nought that was measured with it.
        let some = "s 10 11 1 10 1 ticked cw=0 cr=0 rea=0 paused=0 host=claude/opus";
        assert!(counted(some, "1. One thing").starts_with(some));
    }

    #[test]
    fn a_stretch_moves_to_another_item_in_every_record() {
        assert_eq!(
            relabelled("1\ta\t\tswitch\t\n2\tb\t\ttick\t\n", 1, "c"),
            "1\tc\t\tswitch\t\n2\tb\t\ttick\t\n"
        );
        assert_eq!(
            turns_given("t\t0\tinput=1\ta@1;b@2\n", 1, "a", "c"),
            "t\t0\tinput=1\tc@1;b@2\n"
        );
        assert_eq!(
            with_line("s 5 9 4 0 0 x\ns 30 40 9 0 0 y", "s 10 20 9 0 0 z"),
            "s 5 9 4 0 0 x\ns 10 20 9 0 0 z\ns 30 40 9 0 0 y"
        );
    }
}
