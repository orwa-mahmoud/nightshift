//! The glanceable facts of a shift, read from the text of its records: the open item's title, the
//! latest snags, the opportunity map's counts and the entry being built, the hand-offs in the shift
//! log, and the time left before quitting time.

use std::sync::LazyLock;

use crate::words::is_space;
use regex::Regex;

use crate::punch;

/// `text` cut to `max` characters, its last three made `...`.
#[must_use]
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max - 3).collect();
    format!("{kept}...")
}

/// The last `max` of `lines`, or all of them when `max` is 0.
fn last(lines: Vec<String>, max: usize) -> Vec<String> {
    let skip = if max > 0 {
        lines.len().saturating_sub(max)
    } else {
        0
    };
    lines.into_iter().skip(skip).collect()
}

static ID_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[[:space:]]*<!--[[:space:]]*id:[[:space:]]*[a-z0-9]+[[:space:]]*-->[[:space:]]*$")
        .expect("the id comment pattern compiles")
});

/// The title of the first open item, without its box, bold or id; empty when none is open.
#[must_use]
pub fn open_title(punch_text: &str) -> String {
    let Some(item) = punch::item_text(punch_text, None) else {
        return String::new();
    };
    let first = item.split('\n').next().unwrap_or_default();
    let first = ID_TAIL.replace(first, "");
    let mut t: &str = &first;
    if let Some(rest) = t.strip_prefix("- [") {
        let mut c = rest.chars();
        if matches!(c.next(), Some(' ' | 'x' | 'X' | '-')) {
            if let Some(after) = c.as_str().strip_prefix(']') {
                t = after.trim_start_matches(is_space);
            }
        }
    }
    t.replace("**", "").trim_end_matches(is_space).to_owned()
}

/// The last `max` entries of a log of `- ` bullets, bold removed, long ones shortened; filing
/// stamps are not entries.
#[must_use]
pub fn entry_titles(text: &str, max: usize) -> Vec<String> {
    let lines = text
        .lines()
        .filter(|l| !l.starts_with("Filed:") && !l.starts_with("- Filed:"))
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| shorten(l.replace("**", "").trim_end_matches(is_space), 100))
        .collect();
    last(lines, max)
}

/// The lines outside HTML comments, as the shell's readers skip them.
fn uncommented(text: &str) -> impl Iterator<Item = &str> {
    let mut comment = false;
    text.lines().filter(move |l| {
        if l.contains("<!--") {
            comment = true;
        }
        if l.contains("-->") {
            comment = false;
            return false;
        }
        !comment
    })
}

/// The states an opportunity can be in, in the order status counts them.
const STATES: [&str; 5] = ["candidate", "building", "shipped", "rejected", "parked"];

/// How many opportunities are in each state, `candidate=N building=N shipped=N rejected=N parked=N`.
#[must_use]
pub fn opportunity_counts(text: Option<&str>) -> String {
    let mut counts = [0usize; 5];
    for line in uncommented(text.unwrap_or_default()) {
        let Some(rest) = line.trim_start_matches(is_space).strip_prefix("Status:") else {
            continue;
        };
        let word = rest.trim_start_matches(is_space);
        let word: String = word
            .split(is_space)
            .next()
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect::<String>()
            .to_lowercase();
        if let Some(i) = STATES.iter().position(|s| *s == word) {
            counts[i] += 1;
        }
    }
    STATES
        .iter()
        .zip(counts)
        .map(|(state, n)| format!("{state}={n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The entry being built: `("title", heading)`, then its phase, next step and what is left to
/// verify, keys lowercased.
#[must_use]
pub fn building(text: &str) -> Vec<(String, String)> {
    let (mut out, mut title, mut on, mut found) = (Vec::new(), String::new(), false, false);
    for line in uncommented(text) {
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        if hashes >= 2 && line[hashes..].starts_with(is_space) {
            if found {
                break;
            }
            title = line[hashes..]
                .trim_start_matches(is_space)
                .replace("**", "");
            on = false;
            continue;
        }
        let trimmed = line.trim_start_matches(is_space);
        if trimmed
            .strip_prefix("Status:")
            .is_some_and(|r| r.trim_start_matches(is_space).starts_with("building"))
        {
            on = true;
            found = true;
            out.push(("title".to_owned(), title.clone()));
            continue;
        }
        if !on {
            continue;
        }
        out.extend(step_field(trimmed));
    }
    out
}

/// The phase, next step or what is left to verify a line of the entry names, key lowercased.
fn step_field(trimmed: &str) -> Option<(String, String)> {
    ["Phase", "Next", "Verify remaining"]
        .into_iter()
        .find_map(|key| {
            let rest = trimmed.strip_prefix(key)?.strip_prefix(':')?;
            Some((
                key.to_lowercase(),
                rest.trim_start_matches(is_space).to_owned(),
            ))
        })
}

const HANDS: [&str; 7] = [
    "watchman",
    "the watchman",
    "shift started",
    "shift ended",
    "the session ended",
    "revived",
    "host change",
];

/// The last `max` shift-log lines whose subject is the shift changing hands, without the stamp.
#[must_use]
pub fn transitions(text: &str, max: usize) -> Vec<String> {
    let lead = |s: &str| -> String {
        s.trim_start_matches(|c: char| !c.is_ascii_alphabetic())
            .to_owned()
    };
    let lines = text
        .lines()
        .map(|l| {
            let mut line = lead(l);
            if let Some(rest) = line.strip_prefix("UTC") {
                let b = rest.as_bytes();
                let offset = b.len() >= 7
                    && matches!(b[0], b'+' | b'-')
                    && b[1].is_ascii_digit()
                    && b[2].is_ascii_digit()
                    && b[3] == b':'
                    && b[4].is_ascii_digit()
                    && b[5].is_ascii_digit()
                    && b[6] == b')';
                if offset {
                    line = lead(&rest[7..]);
                }
            }
            line
        })
        .filter(|l| {
            let low = l.to_lowercase();
            HANDS.iter().any(|h| low.starts_with(h))
        })
        .map(|l| shorten(&l, 120))
        .collect();
    last(lines, max)
}

/// The time left before quitting time at `now`, `passed`, or `None` when the deadline is not a
/// number.
#[must_use]
pub fn deadline_remaining(raw: &str, now: i64) -> Option<String> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let epoch: i64 = raw.parse().ok()?;
    if epoch <= now {
        return Some("passed".to_owned());
    }
    let left = epoch - now;
    Some(format!(
        "{}h{:02}m remaining",
        left / 3600,
        (left % 3600) / 60
    ))
}

/// A parked entry's first line as a status line: no bullet, no bold, shortened; `None` when blank.
#[must_use]
pub fn parked_line(first: &str) -> Option<String> {
    let line = first.strip_prefix("- ").unwrap_or(first).replace("**", "");
    let line = line.trim_end_matches(is_space);
    (!line.is_empty()).then(|| shorten(line, 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_title_drops_box_bold_and_id() {
        let list = "## Items\n\n- [x] **1. Done.**\n- [ ] **2. Next one.** <!-- id: ab12 -->\n";
        assert_eq!(open_title(list), "2. Next one.");
        assert_eq!(open_title("## Items\n- [x] a\n"), "");
    }

    #[test]
    fn transitions_keep_only_hand_offs_without_their_stamp() {
        let log = "- 2026-12-12 01:00 (UTC+04:00) · watchman armed\n- 2026-12-12 · item 2 revived nothing\n2026 · Shift started\n";
        assert_eq!(transitions(log, 3), vec!["watchman armed", "Shift started"]);
    }

    #[test]
    fn the_building_entry_reads_until_the_next_heading() {
        let map = "## **One**\nStatus: building\nPhase: two\nNext: write\n<!--\nNext: hidden\n-->\n## Two\nStatus: building\n";
        assert_eq!(
            building(map),
            vec![
                ("title".into(), "One".into()),
                ("phase".into(), "two".into()),
                ("next".into(), "write".into())
            ]
        );
        assert_eq!(
            opportunity_counts(Some(map)),
            "candidate=0 building=2 shipped=0 rejected=0 parked=0"
        );
    }

    #[test]
    fn the_deadline_reads_as_time_left() {
        assert_eq!(
            deadline_remaining("3700", 0).as_deref(),
            Some("1h01m remaining")
        );
        assert_eq!(deadline_remaining("5", 5).as_deref(), Some("passed"));
        assert_eq!(deadline_remaining("x", 5), None);
    }
}
