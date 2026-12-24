//! An item's definition of done written as numbered criteria: a `Done when:` line under the item,
//! then one numbered line for each criterion. The receipt answers each by its number. An item
//! written as prose has none, and nothing changes for it.

use std::sync::LazyLock;

use regex::Regex;

use crate::punch::item_label;

/// The line that opens an item's criteria, after its bullet.
static OPENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[-*]\s+\**done (?:when|criteria)\**\s*:\**\s*$").expect("compiles")
});
/// One numbered criterion, after its indent.
static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[-*]\s+)?([0-9]{1,3})[.)]\s+(\S.*)$").expect("compiles"));
static ITEM_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- \[[ xX-]\] ").expect("compiles"));

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The criteria among the lines under an item's own line, in the order written. Each is one
/// numbered line below a `Done when:` line and deeper than it; a line that follows a criterion,
/// deeper still and not numbered, carries on its text. The list ends where the indent comes back
/// to the `Done when:` line's or less.
#[must_use]
pub fn in_body(body: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // The indent of the `Done when:` line while its list is being read.
    let mut within: Option<usize> = None;
    for line in body {
        let (depth, text) = (indent(line), line.trim());
        if text.is_empty() {
            continue;
        }
        if let Some(opened) = within {
            if depth <= opened {
                within = None;
            } else if let Some(found) = NUMBERED.captures(text) {
                out.push(found[2].trim().to_owned());
                continue;
            } else if let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(text);
                continue;
            }
        }
        if within.is_none() && out.is_empty() && OPENS.is_match(text) {
            within = Some(depth);
        }
    }
    out
}

/// The lines under the item labelled `label` in a punch list, up to the next item or section;
/// none for a label the list does not hold.
#[must_use]
pub fn body_of<'a>(punch: &'a str, label: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = punch
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let Some(at) = lines
        .iter()
        .position(|l| ITEM_LINE.is_match(l) && item_label(l) == label)
    else {
        return Vec::new();
    };
    lines[at + 1..]
        .iter()
        .take_while(|l| !ITEM_LINE.is_match(l) && !l.starts_with("## "))
        .copied()
        .collect()
}

/// The criteria of the item labelled `label` in a punch list; none for an item written as prose
/// or a label the list does not hold.
#[must_use]
pub fn of_label(punch: &str, label: &str) -> Vec<String> {
    in_body(&body_of(punch, label))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n  - Rename nothing a reader depends on.\n  - Done when:\n    1. The export keeps its heading.\n    2. A reader finds the column by name,\n       in every language.\n    3) The old file still opens.\n  - Commit: `fix: keep the heading`\n- [ ] **2. Tidy the logs.** <!-- id: bb22 -->\n  - Done when the logs are tidy.\n  - 1. This is a step, not a criterion.\n";

    #[test]
    fn numbered_criteria_are_read_in_order_with_their_carried_on_lines() {
        assert_eq!(
            of_label(PUNCH, "1. Keep the heading."),
            [
                "The export keeps its heading.",
                "A reader finds the column by name, in every language.",
                "The old file still opens."
            ]
        );
    }

    #[test]
    fn an_item_explained_after_a_dash_has_its_criteria() {
        let list = "- [ ] **3. Login — fix the redirect.** <!-- id: cc33 -->\n  - Done when:\n    1. The page opens.\n";
        let label = item_label(list.lines().next().expect("an item"));
        assert_eq!(of_label(list, &label), ["The page opens."]);
    }

    #[test]
    fn an_item_written_as_prose_has_none() {
        assert_eq!(of_label(PUNCH, "2. Tidy the logs."), Vec::<String>::new());
        assert_eq!(of_label(PUNCH, "9. Not there."), Vec::<String>::new());
        assert_eq!(
            in_body(&["  - Build it.", "  - 1. First do this."]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_runs_items_carry_their_criteria() {
        let items = crate::shift_records::items(Some(PUNCH));
        assert_eq!(items[0].criteria.len(), 3);
        assert_eq!(items[0].criteria[2], "The old file still opens.");
        assert_eq!(items[1].criteria, Vec::<String>::new());
    }

    #[test]
    fn the_list_ends_where_the_indent_comes_back() {
        let body = [
            "  - **Done when:**",
            "    - 1. One.",
            "    - 2. Two.",
            "  - Verify: run it.",
            "    3. Not a criterion.",
        ];
        assert_eq!(in_body(&body), ["One.", "Two."]);
        assert_eq!(
            in_body(&["  * Done criteria:", "    1. Only one."]),
            ["Only one."]
        );
    }
}
