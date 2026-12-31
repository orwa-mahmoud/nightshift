//! The contract, the gates and who works a shift, as its agent is given them: all of it as its work begins
//! and once its conversation was shortened, and only what changed when the person changes one.

use crate::gates::uncommented;
use crate::list_files::split;
use crate::own_parts::{put_together, OwnParts};
use crate::plan_edit::{opening_text, section_names, words_text};

/// How many bytes of it go out at once. The agents' hosts pass a hook's words on whole only up to about
/// 10,000 characters, and other notices share them.
pub const PART: usize = 6000;

/// The contract of the list `text`, and its gates and agents.
fn parts(text: &str) -> (String, OwnParts) {
    let files = split(text);
    (
        files.contract.trim().to_owned(),
        files.own.unwrap_or_default(),
    )
}

/// What stands above the items of the list `text`, to be compared later.
#[must_use]
pub fn above(text: &str) -> String {
    let (contract, own) = parts(text);
    put_together(&contract, &own)
}

fn gates_said(own: &OwnParts) -> String {
    if own.gates.trim().is_empty() {
        "There are no gates.".to_owned()
    } else {
        format!("The gates:\n\n{}", own.gates.trim())
    }
}

fn team_said(own: &OwnParts) -> String {
    let lines: Vec<String> = own
        .team
        .iter()
        .map(|(name, words)| format!("- {name}: {words}"))
        .collect();
    if lines.is_empty() {
        "Nothing is set about who works the shift: its Coordinator works alone.".to_owned()
    } else {
        format!("Who works the shift:\n\n{}", lines.join("\n"))
    }
}

/// The whole contract, gates and agents of the list `text`.
#[must_use]
pub fn whole(text: &str) -> String {
    let (contract, own) = parts(text);
    let has_words = uncommented(&contract)
        .lines()
        .any(|line| !line.trim().is_empty() && !line.starts_with('#'));
    let contract = if has_words {
        format!("The contract:\n\n{contract}")
    } else {
        "The contract says nothing of its own.".to_owned()
    };
    let mut said = vec![contract, gates_said(&own)];
    if !own.team.is_empty() {
        said.push(team_said(&own));
    }
    said.join("\n\n")
}

/// What changed from `before` to `now`, each what stands above the items of a list, and what it says
/// now; empty when they ask for the same.
#[must_use]
pub fn changed(before: &str, now: &str) -> String {
    let ((was, was_own), (is, is_own)) = (parts(before), parts(now));
    let mut said = Vec::new();
    if was != is {
        said = sections_changed(before, now);
        // Its sections say the same, so they moved or one of two with the same name changed.
        if said.is_empty() {
            said.push(format!("The contract now says:\n\n{is}"));
        }
    }
    if was_own.gates.trim() != is_own.gates.trim() {
        said.push(gates_said(&is_own));
    }
    if was_own.team != is_own.team {
        said.push(team_said(&is_own));
    }
    said.join("\n\n")
}

fn sections_changed(before: &str, now: &str) -> Vec<String> {
    let (were, are) = (section_names(before), section_names(now));
    let mut said = Vec::new();
    let opening = opening_text(now);
    if opening != opening_text(before) {
        said.push(if opening.is_empty() {
            "The contract's opening is gone.".to_owned()
        } else {
            format!("The contract's opening now says:\n\n{opening}")
        });
    }
    for name in &are {
        let words = words_text(now, name).unwrap_or_default();
        if !were.contains(name) {
            said.push(format!(
                "The contract has a new section, \"{name}\":\n\n{words}"
            ));
        } else if words_text(before, name).as_deref() != Some(words.as_str()) {
            said.push(format!(
                "The contract's section \"{name}\" now says:\n\n{words}"
            ));
        }
    }
    said.extend(
        were.iter()
            .filter(|name| !are.contains(name))
            .map(|name| format!("The contract's section \"{name}\" is gone.")),
    );
    said
}

/// The first part of `owed`, whole lines where they fit, and what is left of it.
#[must_use]
pub fn first_part(owed: &str) -> (&str, &str) {
    if owed.len() <= PART {
        return (owed, "");
    }
    let most = owed.floor_char_boundary(PART);
    let at = owed[..most].rfind('\n').map_or(most, |at| at + 1);
    owed.split_at(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(contract: &str, gates: &str, builders: &str) -> String {
        format!("# Punch List — Night\n\n{contract}\n\n## Shift\n\n- Builders: {builders}\n\n## Gates\n\n{gates}\n\n## Items\n\n- [ ] **1. One.**\n")
    }

    #[test]
    fn a_change_is_told_with_what_it_says_now_and_nothing_else() {
        let was = list(
            "## Rules\n\nAsk Mina.\n\n## Colours\n\nBlue.",
            "- `make`",
            "none",
        );
        let now = list(
            "## Rules\n\nAsk Omar.\n\n## Sizes\n\nSmall.",
            "- `make all`",
            "none",
        );
        let said = changed(&above(&was), &above(&now));
        for part in ["Ask Omar.", "Small.", "\"Colours\" is gone", "- `make all`"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(!said.contains("Who works"), "{said}");
        assert_eq!(said.matches("make all").count(), 1, "{said}");
        assert_eq!(changed(&above(&was), &above(&was)), "");
    }

    #[test]
    fn sections_that_only_moved_are_told_too() {
        let was = list("## A\n\n1.\n\n## B\n\n2.", "- `make`", "none");
        let now = list("## B\n\n2.\n\n## A\n\n1.", "- `make`", "none");
        assert!(changed(&above(&was), &above(&now)).contains("## B\n\n2.\n\n## A"));
    }

    #[test]
    fn a_long_text_goes_out_in_parts_that_hold_all_of_it() {
        let text = "قاعدة طويلة\n".repeat(900) + &"x".repeat(PART * 2);
        let (mut left, mut all) = (text.as_str(), String::new());
        while !left.is_empty() {
            let (part, rest) = first_part(left);
            assert!(!part.is_empty() && part.len() <= PART);
            all.push_str(part);
            left = rest;
        }
        assert_eq!(all, text);
    }
}
