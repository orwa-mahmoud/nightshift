//! Line ends that stay as a file had them: an edit works on plain lines, and what it gives back
//! takes each line's own end again.

/// The most cells the comparison of two changed stretches fills; past it every line of the stretch
/// takes the end most lines have.
const MOST_COMPARED: usize = 4_000_000;

/// The mark some Windows programs put before the first character of a UTF-8 file.
const BYTE_ORDER_MARK: char = '\u{feff}';

/// `text` as it reads, without the byte-order mark a Windows program may have put before it.
#[must_use]
pub fn without_mark(text: &str) -> &str {
    text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text)
}

/// `text` on one line: every run of spaces, tabs and line ends is one space, and none is left at
/// its ends.
#[must_use]
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `line` without the carriage return a Windows line end leaves on it.
#[must_use]
pub fn bare(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

/// Whether `line` holds nothing but spaces.
#[must_use]
pub fn is_blank(line: &str) -> bool {
    line.chars().all(char::is_whitespace)
}

/// The lines of `text` as they are kept, a carriage return included.
pub fn each(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\n')
}

/// Each line of `text` without its end, and that end.
pub(crate) fn lines(text: &str) -> Vec<(&str, &str)> {
    text.split_inclusive('\n')
        .map(|line| {
            let bare = line.strip_suffix('\n').unwrap_or(line);
            let bare = bare
                .strip_suffix('\r')
                .filter(|_| bare != line)
                .unwrap_or(bare);
            line.split_at(bare.len())
        })
        .collect()
}

/// The end most lines of a file have, the first of two as common.
fn usual<'a>(before: &[(&str, &'a str)]) -> &'a str {
    let count = |end: &str| before.iter().filter(|(_, e)| *e == end).count();
    let first = before.iter().map(|(_, e)| *e).find(|e| !e.is_empty());
    let other = before
        .iter()
        .map(|(_, e)| *e)
        .find(|e| !e.is_empty() && Some(*e) != first);
    match (first, other) {
        (Some(first), Some(other)) if count(other) > count(first) => other,
        (first, _) => first.unwrap_or("\n"),
    }
}

/// The longest run of lines both stretches have, in order, from each pair of places on.
fn longest_runs(old: usize, new: usize, same: impl Fn(usize, usize) -> bool) -> Vec<Vec<usize>> {
    let mut long = vec![vec![0usize; new + 1]; old + 1];
    for b in (0..old).rev() {
        for a in (0..new).rev() {
            long[b][a] = if same(b, a) {
                long[b + 1][a + 1] + 1
            } else {
                long[b + 1][a].max(long[b][a + 1])
            };
        }
    }
    long
}

/// For each line of `after`, the line of `before` it still is.
pub(crate) fn still(before: &[(&str, &str)], after: &[(&str, &str)]) -> Vec<Option<usize>> {
    let same = |b: usize, a: usize| before[b].0 == after[a].0;
    let mut out = vec![None; after.len()];
    let least = before.len().min(after.len());
    let head = (0..least).take_while(|n| same(*n, *n)).count();
    let tail = (0..least - head)
        .take_while(|n| same(before.len() - 1 - n, after.len() - 1 - n))
        .count();
    for (n, was) in out.iter_mut().enumerate().take(head) {
        *was = Some(n);
    }
    for n in 0..tail {
        out[after.len() - 1 - n] = Some(before.len() - 1 - n);
    }
    let (old, new) = (before.len() - head - tail, after.len() - head - tail);
    if old * new == 0 || old * new > MOST_COMPARED {
        return out;
    }
    let long = longest_runs(old, new, |b, a| same(head + b, head + a));
    let (mut b, mut a) = (0, 0);
    while b < old && a < new {
        if same(head + b, head + a) {
            out[head + a] = Some(head + b);
            (b, a) = (b + 1, a + 1);
        } else if long[b + 1][a] >= long[b][a + 1] {
            b += 1;
        } else {
            a += 1;
        }
    }
    out
}

/// `after`, an edit of `before` written with plain line feeds, with the line ends of `before`: a
/// line that stays keeps its own, and a new one takes the one most lines have.
#[must_use]
pub fn kept(before: &str, after: &str) -> String {
    let (old, new) = (lines(before), lines(after));
    let usual = usual(&old);
    let still = still(&old, &new);
    let last = new.len().saturating_sub(1);
    new.iter()
        .zip(still)
        .enumerate()
        .fold(String::new(), |mut out, (at, ((line, _), was))| {
            out.push_str(line);
            out.push_str(match was.map(|b| old[b].1) {
                // Only the last line of a file can go without an end.
                Some("") if at != last => usual,
                Some(end) => end,
                None => usual,
            });
            out
        })
}

#[cfg(test)]
mod tests {
    use super::kept;

    #[test]
    fn a_changed_file_keeps_the_end_of_every_line_that_stays() {
        assert_eq!(kept("a\r\nb\r\nc\r\n", "a\nB\nc\n"), "a\r\nB\r\nc\r\n");
        // Ends of both kinds, and no end on the last line.
        assert_eq!(
            kept("a\r\nb\nc\r\nd\r\ne", "a\nnew\nb\nd\ne\n"),
            "a\r\nnew\r\nb\nd\r\ne"
        );
        assert_eq!(kept("a\nb", "a\nb\nc\n"), "a\nb\nc\n");
        assert_eq!(kept("a\r\n\r\nb\n", "a\n\nb\n"), "a\r\n\r\nb\n");
        assert_eq!(kept("", "a\n"), "a\n");
    }
}
