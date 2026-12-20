//! The code blocks of a Markdown text, so what they hold is never read as a heading, an item or a
//! field of the text around them.

/// The lines of a text that are in a closed code block, its fences with them. A fence that is
/// never closed opens none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fences(Vec<(usize, usize)>);

/// The mark and the length of the fence `line` is, and whether words follow it.
fn fence(line: &str) -> Option<(char, usize, bool)> {
    let line = line.trim();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(mark);
    let length = line.len() - rest.len();
    // An inline span that opens a line holds its own mark again.
    (length >= 3 && !(mark == '`' && rest.contains('`'))).then_some((
        mark,
        length,
        !rest.is_empty(),
    ))
}

impl Fences {
    #[must_use]
    pub fn of(lines: &[&str]) -> Self {
        let mut out = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let end = fence(lines[at]).and_then(|(mark, length, _)| {
                (at + 1..lines.len()).find(|&end| {
                    fence(lines[end])
                        .is_some_and(|(m, l, words)| m == mark && l >= length && !words)
                })
            });
            if let Some(end) = end {
                out.push((at, end));
                at = end;
            }
            at += 1;
        }
        Self(out)
    }

    /// Whether the line at `at` is in a code block.
    #[must_use]
    pub fn covers(&self, at: usize) -> bool {
        self.around(at).is_some()
    }

    /// The first line of the code block the line at `at` is in.
    #[must_use]
    pub fn around(&self, at: usize) -> Option<usize> {
        self.0
            .iter()
            .find(|(start, end)| (*start..=*end).contains(&at))
            .map(|(start, _)| *start)
    }
}
