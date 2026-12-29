//! The items an item comes after, as a line under it says: `After item 8.`, `After items 1 and
//! 3.`, `After items 2 to 4.`, `After items 2-4.`, `After items 1, 2 and 5.` or `After items 1 to 3
//! and item 5.`, in any case and with or without a comma before the `and`.

use std::sync::LazyLock;

use regex::Regex;

static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)after items? [0-9]+((, and | and |, | to |-|–)(items? )?[0-9]+)*")
        .expect("compiles")
});

/// The numbers a phrase such as `after items 1 to 3 and 5` names, in the order written, a range
/// spelled out.
fn numbers(phrase: &str) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let (mut range, mut prev) = (false, None::<u64>);
    let phrase = phrase.replace(['-', '–'], " to ");
    for word in phrase.split([' ', ',']).filter(|w| !w.is_empty()) {
        if let Ok(n) = word.parse::<u64>() {
            match (range, prev) {
                (true, Some(p)) => {
                    out.extend(p + 1..=n);
                    range = false;
                }
                _ => out.push(n),
            }
            prev = Some(n);
        } else if word == "to" {
            range = true;
        }
    }
    out
}

/// The numbers of the items `line` says its item comes after; `None` for a line that says not.
#[must_use]
pub fn on_line(line: &str) -> Option<Vec<u64>> {
    AFTER
        .find(line)
        .map(|m| numbers(&m.as_str().to_lowercase()))
}

/// `line` with each item it comes after called by its new name; one with no new name is left out,
/// and a line that says nothing else is gone with the last of them.
#[must_use]
pub fn renamed(line: &str, name: &dyn Fn(u64) -> Option<u64>) -> Option<String> {
    let Some(found) = AFTER.find(line).map(|m| m.range()) else {
        return Some(line.to_owned());
    };
    let before = numbers(&line[found.clone()].to_lowercase());
    let after: Vec<u64> = before.iter().filter_map(|n| name(*n)).collect();
    if after == before {
        return Some(line.to_owned());
    }
    let (lead, rest) = (&line[..found.start], &line[found.end..]);
    let words: Vec<String> = after.iter().map(u64::to_string).collect();
    let Some((last, most)) = words.split_last() else {
        let alone = lead.trim().trim_start_matches('-').trim().is_empty()
            && rest.trim().trim_start_matches('.').is_empty();
        return (!alone).then(|| line.to_owned());
    };
    let opens = &line[found.start..=found.start];
    Some(if most.is_empty() {
        format!("{lead}{opens}fter item {last}{rest}")
    } else {
        format!(
            "{lead}{opens}fter items {} and {last}{rest}",
            most.join(", ")
        )
    })
}

/// `line` with the items it comes after said to be those of the shift called `shift`, for a record
/// that leaves its list: their numbers mean nothing in another one.
#[must_use]
pub fn of_shift(line: &str, shift: &str) -> String {
    AFTER.find(line).map_or_else(
        || line.to_owned(),
        |m| {
            let word = "after ".len();
            let at = m.start() + word;
            format!("{}{shift}’s {}", &line[..at], &line[at..])
        },
    )
}

/// The numbers of the items the first such line among an item's own lines names; empty when no
/// line says so.
#[must_use]
pub fn in_body(body: &[&str]) -> Vec<u64> {
    body.iter()
        .find_map(|line| on_line(line))
        .unwrap_or_default()
}

/// One open item as its own lines place it, and whether an agent is at work on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub number: u64,
    /// The numbers of the items it comes after.
    pub after: Vec<u64>,
    pub at_work: bool,
}

/// Whether nothing among the `open` items could be started now: each is at work, or comes after
/// an open one that is, directly or through others. Items that only wait on one another wait for
/// nobody, so they are not such ones.
#[must_use]
pub fn all_wait(open: &[Open]) -> bool {
    let mut waits: Vec<&Open> = open.iter().filter(|item| item.at_work).collect();
    let mut left: Vec<&Open> = open.iter().filter(|item| !item.at_work).collect();
    while !left.is_empty() {
        let (found, rest): (Vec<&Open>, Vec<&Open>) = left
            .into_iter()
            .partition(|item| waits.iter().any(|w| item.after.contains(&w.number)));
        if found.is_empty() {
            return false;
        }
        waits.extend(found);
        left = rest;
    }
    !waits.is_empty()
}

#[cfg(test)]
mod tests {
    use super::{all_wait, in_body, renamed, Open};

    #[test]
    fn only_items_behind_an_agent_at_work_wait() {
        let item = |number, after: &[u64], at_work| Open {
            number,
            after: after.to_vec(),
            at_work,
        };
        assert!(all_wait(&[
            item(3, &[2], false),
            item(1, &[], true),
            item(2, &[1], false)
        ]));
        // Item 4 could start now; items 5 and 6 wait on each other and no agent.
        assert!(!all_wait(&[item(1, &[], true), item(4, &[], false)]));
        let circle = [
            item(1, &[], true),
            item(5, &[6], false),
            item(6, &[5], false),
        ];
        assert!(!all_wait(&circle));
        assert!(!all_wait(&[item(2, &[1], false)]));
        assert!(!all_wait(&[]));
    }

    #[test]
    fn reads_one_item_a_list_and_a_range() {
        assert_eq!(in_body(&["  - After item 8."]), [8]);
        assert_eq!(in_body(&["  - after items 1, 2 and 5"]), [1, 2, 5]);
        assert_eq!(
            in_body(&["  - Evidence: none", "  - After items 2 to 4."]),
            [2, 3, 4]
        );
        assert_eq!(in_body(&["  - Worker: cursor"]), [] as [u64; 0]);
    }

    #[test]
    fn an_item_waits_for_every_item_its_line_names() {
        assert_eq!(in_body(&["  - After items 1, 2, and 5."]), [1, 2, 5]);
        assert_eq!(in_body(&["  - After items 2-4."]), [2, 3, 4]);
        assert_eq!(in_body(&["  - After items 1, 3–5 and 7."]), [1, 3, 4, 5, 7]);
        assert_eq!(
            in_body(&["  - After items 1 to 3 and item 5."]),
            [1, 2, 3, 5]
        );
        let moved = |n| Some(if n == 5 { 4 } else { n });
        assert_eq!(
            renamed("  - After items 1, 2, and 5.", &moved).as_deref(),
            Some("  - After items 1, 2 and 4.")
        );
    }
}
