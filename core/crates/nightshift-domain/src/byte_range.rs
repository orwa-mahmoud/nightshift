//! The part of a file a browser asks for with a `Range` header, as a player does to start and to
//! seek in a recording.

/// The first and the last byte to send, both counted from 0 and both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub first: u64,
    pub last: u64,
}

/// What a `Range` header asks of a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// The whole file: no range, one in another unit, several at once, or one that is not well formed.
    Whole,
    Part(Part),
    /// A part that starts past the file's end.
    Outside,
}

/// Reads `header` for a file of `length` bytes. A part is never longer than `most`: a browser asks
/// for the rest after it.
#[must_use]
pub fn asked(header: Option<&str>, length: u64, most: u64) -> Asked {
    let Some(range) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Asked::Whole;
    };
    let Some((from, to)) = range.split_once('-') else {
        return Asked::Whole;
    };
    let (from, to) = (from.trim(), to.trim());
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    let (first, last) = match (from.is_empty(), to.is_empty()) {
        (true, true) => return Asked::Whole,
        // The last bytes of the file.
        (true, false) => match number(to) {
            None => return Asked::Whole,
            Some(0) => return Asked::Outside,
            Some(n) => (length.saturating_sub(n), u64::MAX),
        },
        (false, true) => match number(from) {
            None => return Asked::Whole,
            Some(first) => (first, u64::MAX),
        },
        (false, false) => match (number(from), number(to)) {
            (Some(first), Some(last)) if first <= last => (first, last),
            _ => return Asked::Whole,
        },
    };
    if first >= length {
        return Asked::Outside;
    }
    let last = last
        .min(length - 1)
        .min(first.saturating_add(most.max(1) - 1));
    Asked::Part(Part { first, last })
}

#[cfg(test)]
mod tests {
    use super::{asked, Asked, Part};

    fn part(first: u64, last: u64) -> Asked {
        Asked::Part(Part { first, last })
    }

    #[test]
    fn a_player_gets_the_part_it_asks_for() {
        assert_eq!(asked(Some("bytes=0-"), 100, 1000), part(0, 99));
        assert_eq!(asked(Some("bytes=10-19"), 100, 1000), part(10, 19));
        assert_eq!(asked(Some("bytes=90-500"), 100, 1000), part(90, 99));
        assert_eq!(asked(Some("bytes=-10"), 100, 1000), part(90, 99));
        assert_eq!(asked(Some("bytes=-500"), 100, 1000), part(0, 99));
    }

    #[test]
    fn a_long_part_is_cut() {
        assert_eq!(asked(Some("bytes=5-"), 100, 10), part(5, 14));
    }

    #[test]
    fn a_part_past_the_end_is_outside() {
        assert_eq!(asked(Some("bytes=100-"), 100, 10), Asked::Outside);
        assert_eq!(asked(Some("bytes=-0"), 100, 10), Asked::Outside);
        assert_eq!(asked(Some("bytes=0-"), 0, 10), Asked::Outside);
    }

    #[test]
    fn anything_else_is_the_whole_file() {
        for header in [
            None,
            Some(""),
            Some("bytes=-"),
            Some("bytes=a-b"),
            Some("bytes=9-3"),
            Some("bytes=0-1,5-6"),
            Some("items=0-1"),
            Some("bytes=+1-2"),
        ] {
            assert_eq!(asked(header, 100, 10), Asked::Whole, "{header:?}");
        }
    }
}
