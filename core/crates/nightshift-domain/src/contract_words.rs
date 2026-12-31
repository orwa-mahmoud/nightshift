//! What an earlier version wrote into every contract, told apart from the words of the person: the
//! rules of a shift, which the agent has from its skill. Only a piece that still reads as it was
//! written counts, so whatever a person wrote or changed stays theirs.

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::layout::STATE_FOLDER;
use crate::own_parts::{taken_apart, OwnParts};

/// Every piece any version wrote, one on each line: a heading, a bullet or a paragraph.
const SHIPPED: &str = include_str!("contract_words/shipped.txt");

static PIECES: LazyLock<HashSet<String>> =
    LazyLock::new(|| SHIPPED.lines().map(|piece| plain(piece, "")).collect());

/// The names a piece writes for the folders that hold the records.
const FOLDERS: [&str; 3] = ["$SHIFT", "$RUN", "$NS"];

/// `quoted` words without the folders above what a path in them names, when it is one of the records
/// under `records`: each contract names its own.
fn unplaced(quoted: &str, records: &str) -> String {
    let start = quoted.find('"').map_or(0, |at| at + 1);
    let end = quoted[start..]
        .find('"')
        .map_or(quoted.len(), |at| start + at);
    let path = &quoted[start..end];
    let is_record = FOLDERS.iter().any(|name| path.starts_with(name))
        || path.contains(STATE_FOLDER)
        || (!records.is_empty() && path.starts_with(records));
    if !is_record {
        return quoted.to_owned();
    }
    let name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path);
    format!("{}{name}{}", &quoted[..start], &quoted[end..])
}

/// `piece` as two of them are compared: however its lines break, and wherever its records are.
fn plain(piece: &str, records: &str) -> String {
    let words: Vec<&str> = piece
        .lines()
        .map(|line| line.trim_start().strip_prefix("> ").unwrap_or(line))
        .flat_map(str::split_whitespace)
        .collect();
    words
        .join(" ")
        .split('`')
        .enumerate()
        .map(|(at, part)| {
            if at % 2 == 1 {
                unplaced(part, records)
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("`")
}

/// `text` in pieces, each with the empty lines after it: a heading, a bullet with the lines under it,
/// a comment or a paragraph.
fn pieces(text: &str) -> Vec<Vec<&str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    let (mut in_comment, mut is_open) = (false, false);
    for line in text.lines() {
        let is_empty = line.trim().is_empty();
        let starts = !is_empty && !in_comment && {
            let is_quote = line.starts_with('>');
            let goes_on = is_open
                && !line.starts_with("- ")
                && !line.starts_with('#')
                && out.last().is_some_and(|piece| {
                    !piece[0].starts_with('#') && piece[0].starts_with('>') == is_quote
                });
            !goes_on
        };
        match out.last_mut() {
            Some(piece) if !starts => piece.push(line),
            _ => out.push(vec![line]),
        }
        if in_comment {
            in_comment = !line.contains("-->");
        } else {
            in_comment = line
                .rfind("<!--")
                .is_some_and(|at| !line[at..].contains("-->"));
        }
        is_open = in_comment || !is_empty;
    }
    out
}

/// `text` without the pieces Nightshift wrote, and how many went. A heading of Nightshift's stays
/// above any words left under it. `records` is the records folder, as the contract may name it.
#[must_use]
pub fn persons(text: &str, records: &str) -> (String, usize) {
    let is_ours = |piece: &[&str]| PIECES.contains(&plain(&piece.join("\n"), records));
    let mut kept: Vec<Vec<&str>> = Vec::new();
    let mut went = 0;
    // The heading of Nightshift's whose section has kept nothing so far.
    let mut waits: Option<Vec<&str>> = None;
    for piece in pieces(text) {
        let is_heading = piece[0].starts_with('#');
        if is_heading {
            went += usize::from(waits.take().is_some());
        }
        if !is_ours(&piece) {
            kept.extend(waits.take());
            kept.push(piece);
        } else if is_heading {
            waits = Some(piece);
        } else {
            went += 1;
        }
    }
    went += usize::from(waits.is_some());
    if went == 0 {
        return (text.to_owned(), 0);
    }
    let kept = kept.concat().join("\n");
    (kept.trim_end().to_owned() + "\n", went)
}

/// A contract that held the gates and who works the list, in the shape where each has its own place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sorted {
    /// The contract, with only the person's words.
    pub contract: String,
    pub own: OwnParts,
    /// How many pieces of Nightshift's own words went.
    pub went: usize,
}

/// The contract `text` of an earlier version, sorted.
#[must_use]
pub fn sorted(text: &str, records: &str) -> Sorted {
    let (words, mut own) = taken_apart(text);
    let (contract, went) = persons(&words, records);
    let (gates, _) = persons(&own.gates, records);
    gates.trim_end().clone_into(&mut own.gates);
    Sorted {
        contract,
        own,
        went,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARLIER: &str = "# Punch List — Night\n\n> The enforced to-do for this shift. Ours to keep.\n\n## Site discipline\n\n- **Pushing follows the Push setting in force** — without it, commits stay local and the owner\n  reviews and pushes; push only where an item explicitly says to. Never push with force.\n- Ask Mina before the schema changes.\n\n## How the shift ends (and only these ways)\n\n- **Stop-work order** — `STOP` exists (the Nightshift Stop skill, or\n  `touch \"/w o/.nightshift/shifts/night/STOP\"` on POSIX, or\n  `New-Item -ItemType File -Force \"/w o/.nightshift/shifts/night\\STOP\"` in native Windows\n  PowerShell). Open boxes stay\n  open as the record of where work stopped.\n\n## Colours\n\nBlue.\n\n## Gates\n\n- `make`\n";

    #[test]
    fn only_the_words_nightshift_wrote_go() {
        let sorted = sorted(EARLIER, "/w o/.nightshift");
        assert_eq!(
            sorted.contract,
            "# Punch List — Night\n\n> The enforced to-do for this shift. Ours to keep.\n\n## Site discipline\n\n- Ask Mina before the schema changes.\n\n## Colours\n\nBlue.\n"
        );
        assert_eq!((sorted.own.gates.as_str(), sorted.went), ("- `make`", 3));
        let again = super::sorted(&sorted.contract, "/w o/.nightshift");
        assert_eq!((again.contract, again.went), (sorted.contract, 0));
    }

    #[test]
    fn a_place_the_person_chose_is_theirs() {
        let ours = "- Receipts go under `$SHIFT/receipts/`.";
        assert_eq!(
            plain(ours, ""),
            plain(&ours.replace("$SHIFT", "/data/kept/a"), "/data/kept")
        );
        assert_ne!(
            plain(ours, ""),
            plain(&ours.replace("$SHIFT", "docs"), "/data/kept")
        );
    }
}
