//! A person's copy of a template the plugin ships: the line that says which built-in file it was
//! made from, how it stands against that file today, and what the two say differently.

use crate::line_ends::{lines, still};
use crate::path_text::is_plain_relative;
use crate::punch::digest_bytes;

/// What opens the marker, the first line of a copy.
const OPENS: &str = "<!-- nightshift-template:";
/// What closes it.
const CLOSES: &str = "-->";

/// The built-in file a copy was made from, as the copy's first line says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    /// The file's path below the plugin's folder.
    pub file: String,
    /// The plugin's version when the copy was made.
    pub version: String,
    /// The SHA-256 of the file's text then.
    digest: String,
}

/// `text` with plain line feeds, so a file reads the same on every platform it is checked out on.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

impl Marker {
    /// The marker of a copy made now of the built-in `file`, whose text is `built_in`.
    #[must_use]
    pub fn of(file: &str, version: &str, built_in: &str) -> Self {
        Self {
            file: file.to_owned(),
            version: version.to_owned(),
            digest: digest_bytes(plain(built_in).as_bytes()),
        }
    }

    /// The marker `line` holds; `None` for any other line.
    fn read(line: &str) -> Option<Self> {
        let inside = line.trim().strip_prefix(OPENS)?.strip_suffix(CLOSES)?;
        let mut words = inside.split_whitespace();
        let (file, version, digest) = (words.next()?, words.next()?, words.next()?);
        let whole = words.next().is_none()
            && is_plain_relative(file)
            && digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit());
        whole.then(|| Self {
            file: file.to_owned(),
            version: version.to_owned(),
            digest: digest.to_ascii_lowercase(),
        })
    }

    /// The line a copy starts with, without its end.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{OPENS} {} {} {} {CLOSES}",
            self.file, self.version, self.digest
        )
    }

    /// Whether `built_in` is the text the copy was made from, whichever line ends it was hashed
    /// with.
    fn was_made_from(&self, built_in: &str) -> bool {
        [plain(built_in).as_str(), built_in]
            .iter()
            .any(|text| digest_bytes(text.as_bytes()) == self.digest)
    }
}

/// A copy's marker and its own text, without the marker's line.
#[must_use]
pub fn split(copy: &str) -> (Option<Marker>, &str) {
    let first = copy.split_inclusive('\n').next().unwrap_or_default();
    match Marker::read(first) {
        Some(marker) => (Some(marker), &copy[first.len()..]),
        None => (None, copy),
    }
}

/// A copy's whole text: `marker`'s line when there is one, then `text`.
#[must_use]
pub fn joined(marker: Option<&Marker>, text: &str) -> String {
    marker.map_or_else(|| text.to_owned(), |m| format!("{}\n{text}", m.line()))
}

/// How a copy stands against the built-in file it was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The built-in file is still the one the copy was made from, or the two say the same.
    Current,
    /// The built-in file has changed since the copy was made.
    Changed,
    /// The plugin no longer has the file the copy was made from.
    Gone,
    /// The copy does not say which built-in version it was made from.
    Unmarked,
    /// No copy can be read where the setting names one.
    Missing,
}

impl Standing {
    /// Its name, as the app's contract and `ns templates` spell it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Changed => "changed",
            Self::Gone => "gone",
            Self::Unmarked => "unmarked",
            Self::Missing => "missing",
        }
    }

    /// How a copy stands whose first line is `marker`, when the file it names now reads `made_from`.
    #[must_use]
    pub fn of(marker: Option<&Marker>, made_from: Option<&str>) -> Self {
        match (marker, made_from) {
            (None, _) => Self::Unmarked,
            (Some(_), None) => Self::Gone,
            (Some(marker), Some(text)) if marker.was_made_from(text) => Self::Current,
            (Some(_), Some(_)) => Self::Changed,
        }
    }
}

/// Which of the two texts says a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Both,
    /// Only the person's copy.
    Own,
    /// Only the built-in file.
    BuiltIn,
}

impl Side {
    /// Its name, as the app's contract and `ns templates` spell it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Own => "own",
            Self::BuiltIn => "built-in",
        }
    }
}

/// One line of a copy set beside the built-in file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub side: Side,
    pub text: String,
}

/// The lines of `own` and `built_in` in one list, each with the text that says it: where the two
/// part, the copy's lines come first. Empty when they say the same.
#[must_use]
pub fn difference(own: &str, built_in: &str) -> Vec<Line> {
    let (shipped, mine) = (lines(built_in), lines(own));
    let line = |side, text: &str| Line {
        side,
        text: text.to_owned(),
    };
    let only_built_in = |from: usize, to: usize| {
        shipped[from..to]
            .iter()
            .map(|(text, _)| line(Side::BuiltIn, text))
            .collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    let mut next = 0;
    for ((text, _), was) in mine.iter().zip(still(&shipped, &mine)) {
        if let Some(at) = was {
            out.extend(only_built_in(next, at));
            next = at + 1;
        }
        let side = if was.is_some() { Side::Both } else { Side::Own };
        out.push(line(side, text));
    }
    out.extend(only_built_in(next, shipped.len()));
    if out.iter().all(|l| l.side == Side::Both) {
        out.clear();
    }
    out
}

/// The lines only one side says, for a report in plain text: each after whose it is, blank ones
/// left out.
#[must_use]
pub fn differing(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .filter_map(|line| match line.side {
            Side::Both => None,
            Side::Own => Some(format!("yours:    {}", line.text)),
            Side::BuiltIn => Some(format!("built in: {}", line.text)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{difference, differing, joined, split, Marker, Standing};

    const FILE: &str = "skills/nightshift/references/history/keep-drop.md";
    const SHIPPED: &str = "# Keep\n\n- decisions;\n- options;\n\n# Drop\n\n- chatter.\n";

    #[test]
    fn a_copy_says_when_the_file_it_was_made_from_has_changed() {
        let marker = Marker::of(FILE, "0.62.1", SHIPPED);
        let copy = joined(Some(&marker), "# Keep\n\n- decisions;\n");
        let (read, own) = split(&copy);
        assert_eq!(read.as_ref(), Some(&marker));
        assert_eq!(own, "# Keep\n\n- decisions;\n");
        let standing = |now: Option<&str>| Standing::of(read.as_ref(), now);
        assert_eq!(standing(Some(SHIPPED)), Standing::Current);
        // A checkout that gives the shipped file Windows line ends changes nothing it says.
        let windows = SHIPPED.replace('\n', "\r\n");
        assert_eq!(standing(Some(&windows)), Standing::Current);
        assert_eq!(standing(Some("# Keep\n")), Standing::Changed);
        assert_eq!(standing(None), Standing::Gone);
    }

    #[test]
    fn a_copy_with_no_marker_or_a_broken_one_keeps_every_line_and_is_not_compared_by_version() {
        for first in [
            "# Keep".to_owned(),
            format!("<!-- nightshift-template: {FILE} 0.62.1 not-a-digest -->"),
            format!(
                "<!-- nightshift-template: ../../secret 0.62.1 {} -->",
                "a".repeat(64)
            ),
        ] {
            let copy = format!("{first}\n- decisions;\n");
            let (marker, own) = split(&copy);
            assert_eq!(marker, None, "{first}");
            assert_eq!(own, copy);
            assert_eq!(
                Standing::of(marker.as_ref(), Some(SHIPPED)),
                Standing::Unmarked
            );
        }
    }

    #[test]
    fn the_difference_names_whose_each_line_is_and_keeps_the_ones_both_say() {
        let own = "# Keep\n\n- decisions;\n- my own;\n\n# Drop\n\n- chatter.\n";
        let lines = difference(own, SHIPPED);
        assert_eq!(
            differing(&lines),
            ["yours:    - my own;", "built in: - options;"]
        );
        assert_eq!(lines.len(), 9);
        let windows = SHIPPED.replace('\n', "\r\n");
        assert_eq!(difference(&windows, SHIPPED), [] as [super::Line; 0]);
        assert_eq!(difference("", SHIPPED).len(), 8);
    }
}
