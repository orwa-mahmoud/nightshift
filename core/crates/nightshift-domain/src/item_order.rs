//! The items an item comes after, as a line under it says: `After item 8.`, `After items 1 and
//! 3.`, `After items 2 to 4.` or `After items 1, 2 and 5.`, in any case.

use std::sync::LazyLock;

use regex::Regex;

static AFTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"after items? [0-9]+(( to | and |, )[0-9]+)*").expect("compiles"));

/// The numbers a phrase such as `after items 1 to 3 and 5` names, in the order written, a range
/// spelled out.
fn numbers(phrase: &str) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let (mut range, mut prev) = (false, None::<u64>);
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
        .find(&line.to_lowercase())
        .map(|m| numbers(m.as_str()))
}

/// The numbers of the items the first such line among an item's own lines names; empty when no
/// line says so.
#[must_use]
pub fn in_body(body: &[&str]) -> Vec<u64> {
    body.iter()
        .find_map(|line| on_line(line))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::in_body;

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
}
