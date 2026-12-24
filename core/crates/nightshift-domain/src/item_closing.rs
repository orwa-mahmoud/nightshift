//! Closing an item nobody will work any more, because it was done already or is not needed. Its box
//! stays as the shift left it; a line under it says how it was closed and when:
//! `- Closed as already done on 2026-12-24`.

/// Why an item is closed without being worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    AlreadyDone,
    NotNeeded,
}

/// How the line under a closed item opens.
const OPENS: &str = "Closed as ";
/// What stands between the closing's words and its day.
const ON: &str = " on ";

impl Closing {
    pub const ALL: [Self; 2] = [Self::AlreadyDone, Self::NotNeeded];

    /// The word a command and a note take.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::AlreadyDone => "already-done",
            Self::NotNeeded => "not-needed",
        }
    }

    /// The closing `key` names.
    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// As a sentence says it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::AlreadyDone => "already done",
            Self::NotNeeded => "not needed",
        }
    }
}

/// What the line under an item closed on the day `date` says.
#[must_use]
pub fn note(closing: Closing, date: &str) -> String {
    format!("{OPENS}{}{ON}{date}", closing.words())
}

/// The closing the line `line` under an item says; `None` for any other line.
fn read(line: &str) -> Option<Closing> {
    let said = line.trim().strip_prefix("- ")?.strip_prefix(OPENS)?;
    let (words, date) = said.split_once(ON)?;
    let day = !date.is_empty() && date.chars().all(|c| c.is_ascii_digit() || c == '-');
    Closing::ALL.into_iter().find(|c| day && c.words() == words)
}

/// How the lines `body` under an item say it was closed; `None` for one that was not.
#[must_use]
pub fn in_body(body: &[&str]) -> Option<Closing> {
    body.iter().rev().find_map(|line| read(line))
}

#[cfg(test)]
mod tests {
    use super::{in_body, note, Closing};

    #[test]
    fn a_closing_is_read_back_and_an_items_own_words_are_not_one() {
        for closing in Closing::ALL {
            let line = format!("  - {}\r", note(closing, "2026-12-24"));
            assert_eq!(in_body(&["  - Do it.", &line]), Some(closing));
            assert_eq!(Closing::of(closing.key()), Some(closing));
        }
        let own = [
            "  - Closed as not needed on the old page.",
            "Closed as done",
        ];
        assert_eq!(in_body(&own), None);
    }
}
