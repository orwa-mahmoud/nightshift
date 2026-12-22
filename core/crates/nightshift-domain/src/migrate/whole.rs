//! Paths into the records written whole, from the top of the disk or from the project's folder: the
//! orders of a live punch list, and links. The folder in front of one may be where the project is
//! now, or where it was when the line was written.

use super::{carried, Change};
use crate::layout::STATE_FOLDER;

/// What a path written whole is read against.
#[derive(Clone, Copy)]
pub struct Whole<'a> {
    /// Every folder the project is or was in, `/`-separated.
    pub homes: &'a [String],
    /// The project's folder as a punch list writes it today.
    pub home: &'a str,
    /// Each move, `(old, new)`, relative to the state folder; a folder carries what is in it.
    pub moves: &'a [(String, String)],
}

/// `text` with `/` between folders, each character where it was.
pub(crate) fn slashed(text: &str) -> String {
    text.replace('\\', "/")
}

/// The project folder a stop-work order in `list` names: what stands before the state folder in a
/// quoted path to `STOP`.
#[must_use]
pub fn ordered_homes(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in list.lines().map(slashed) {
        for quoted in line.split('"').skip(1).step_by(2) {
            let Some(path) = quoted.strip_suffix("/STOP") else {
                continue;
            };
            let path = format!("{path}/");
            let home = path
                .find(&format!("/{STATE_FOLDER}/"))
                .map_or("", |at| &path[..at]);
            if crate::path_text::is_absolute(home) && !out.iter().any(|h| h == home) {
                out.push(home.to_owned());
            }
        }
    }
    out
}

/// Whether a path may start after `before`.
pub(crate) fn starts_after(before: &str) -> bool {
    before
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric() && !"_-.~/%".contains(c))
}

/// Whether a name ends where `after` begins.
pub(crate) fn ends_before(after: &str) -> bool {
    let mut chars = after.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(|c| !c.is_alphanumeric()),
        Some(c) => !c.is_alphanumeric() && !"_-%".contains(c),
    }
}

impl Whole<'_> {
    /// The path inside the state folder that the absolute `path` names.
    #[must_use]
    pub fn inside(&self, path: &str) -> Option<String> {
        let path = slashed(path.strip_prefix("file://").unwrap_or(path));
        self.homes.iter().find_map(|home| {
            let inside = path.strip_prefix(home.as_str())?.strip_prefix('/')?;
            let inside = inside.strip_prefix(STATE_FOLDER)?.strip_prefix('/')?;
            (!inside.is_empty()).then(|| inside.to_owned())
        })
    }

    /// Where the state path `inside` is once the moves are made, when it moves.
    #[must_use]
    pub fn carried(&self, inside: &str) -> Option<String> {
        Some(carried(self.moves, inside)).filter(|now| now != inside)
    }

    /// `text` with each whole path into a place that moves written for its new one, from the
    /// project's folder as it is today.
    #[must_use]
    pub fn rewrite(&self, text: &str, changes: &mut Vec<Change>) -> String {
        let plain = slashed(text);
        let mark = format!("{STATE_FOLDER}/");
        let (mut out, mut done) = (String::new(), 0);
        for (at, _) in plain.match_indices(&mark) {
            let Some((start, home)) = self.start(&plain, at).filter(|(s, _)| *s >= done) else {
                continue;
            };
            let inside = at + mark.len();
            let rest = &plain[inside..];
            let mut longest: Option<&(String, String)> = None;
            for pair in self.moves {
                let fits = rest.strip_prefix(&pair.0).is_some_and(ends_before);
                if fits && !pair.0.is_empty() && longest.is_none_or(|l| pair.0.len() > l.0.len()) {
                    longest = Some(pair);
                }
            }
            let Some((old, new)) = longest.filter(|(old, new)| old != new) else {
                continue;
            };
            let stop = inside + old.len();
            let was = &text[start..stop];
            let mut now = format!("{home}{mark}{new}");
            if was.contains('\\') && !was.contains('/') {
                now = now.replace('/', "\\");
            }
            changes.push(Change::Plain(was.to_owned(), now.clone()));
            out.push_str(&text[done..start]);
            out.push_str(&now);
            done = stop;
        }
        out.push_str(&text[done..]);
        out
    }

    /// Where the path that names the state folder at `at` starts, and what is written in front of
    /// the state folder today; `None` when it is in no folder of the project's.
    fn start(&self, plain: &str, at: usize) -> Option<(usize, String)> {
        let before = &plain[..at];
        if starts_after(before) {
            return Some((at, String::new()));
        }
        if let Some(lead) = before.strip_suffix("./").filter(|b| starts_after(b)) {
            return Some((lead.len(), "./".to_owned()));
        }
        let folder = before.strip_suffix('/')?;
        self.homes
            .iter()
            .filter_map(|home| folder.strip_suffix(home.as_str()))
            .filter(|lead| starts_after(lead))
            .map(|lead| (lead.len(), format!("{}/", self.home)))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    fn rewritten(text: &str, home: &str) -> String {
        let moves = pairs(&[
            ("runs/night", "shifts/night"),
            ("runs/night/run", "shifts/night/runtime"),
        ]);
        let homes = ["/w/my app".to_owned(), "C:/w/app".to_owned()];
        let whole = Whole {
            homes: &homes,
            home,
            moves: &moves,
        };
        whole.rewrite(text, &mut Vec::new())
    }

    #[test]
    fn an_order_names_the_shift_where_it_is() {
        for (was, now) in [
            (
                "`touch \"/w/my app/.nightshift/runs/night/STOP\"`",
                "`touch \"/here/.nightshift/shifts/night/STOP\"`",
            ),
            (
                "-Force \"/w/my app/.nightshift/runs/night\\STOP\"",
                "-Force \"/here/.nightshift/shifts/night\\STOP\"",
            ),
            (
                "\"C:\\w\\app\\.nightshift\\runs\\night\\run\\a.txt\"",
                "\"\\here\\.nightshift\\shifts\\night\\runtime\\a.txt\"",
            ),
            (
                "touch \"./.nightshift/runs/night/STOP\" .nightshift/runs/night.",
                "touch \"./.nightshift/shifts/night/STOP\" .nightshift/shifts/night.",
            ),
        ] {
            assert_eq!(rewritten(was, "/here"), now);
        }
    }

    #[test]
    fn a_path_of_another_project_or_shift_stays() {
        for text in [
            "touch \"/other/.nightshift/runs/night/STOP\"",
            "touch \"/x/w/my app/.nightshift/runs/night/STOP\"",
            "/w/my app/.nightshift/runs/night-2/STOP",
            "/w/my app/.nightshift/inbox/a.md and https://x.y/.nightshift/runs/night",
        ] {
            assert_eq!(rewritten(text, "/here"), text);
        }
    }

    #[test]
    fn the_orders_of_a_list_say_where_the_project_was() {
        let list = "`touch \"/w/my app/.nightshift/runs/night/STOP\"` or `\"C:\\a\\.nightshift\\STOP\"`, \"./.nightshift/runs/x/STOP\"";
        assert_eq!(ordered_homes(list), ["/w/my app", "C:/a"]);
    }
}
