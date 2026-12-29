//! Closing an item nobody will work any more, because it was done already or is not needed. Its box
//! stays as the shift left it; a line under it says how it was closed and when:
//! `- Closed as already done on 2026-12-24`. An owner who marks an open item of a paused shift
//! writes `- Closed as already done by the owner on 2026-12-24`, so the mark is never taken for
//! the agent's own tick.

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
/// What an owner's mark of a paused shift puts after the closing's words.
const BY_OWNER: &str = " by the owner";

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

/// What the line under an item the owner marked already done on the day `date` says.
#[must_use]
pub fn owner_note(date: &str) -> String {
    format!(
        "{OPENS}{}{BY_OWNER}{ON}{date}",
        Closing::AlreadyDone.words()
    )
}

/// The closing the line `line` under an item says, and whether the owner marked it; `None` for
/// any other line.
fn read(line: &str) -> Option<(Closing, bool)> {
    let said = line.trim().strip_prefix("- ")?.strip_prefix(OPENS)?;
    let (words, date) = said.split_once(ON)?;
    let day = !date.is_empty() && date.chars().all(|c| c.is_ascii_digit() || c == '-');
    if !day {
        return None;
    }
    if let Some(closing) = Closing::ALL.into_iter().find(|c| c.words() == words) {
        return Some((closing, false));
    }
    let owner = words.strip_suffix(BY_OWNER)?;
    (owner == Closing::AlreadyDone.words()).then_some((Closing::AlreadyDone, true))
}

/// How the lines `body` under an item say it was closed; `None` for one that was not.
#[must_use]
pub fn in_body(body: &[&str]) -> Option<Closing> {
    body.iter()
        .rev()
        .find_map(|line| read(line).map(|(c, _)| c))
}

/// Whether the lines `body` under an item say the owner marked it already done.
#[must_use]
pub fn owner_marked(body: &[&str]) -> bool {
    body.iter()
        .rev()
        .find_map(|line| read(line))
        .is_some_and(|(_, owner)| owner)
}

/// Whether `line` says the item above it was closed without being worked.
#[must_use]
pub fn is_closing(line: &str) -> bool {
    read(line).is_some()
}

/// Whether `line` is the owner's mark of an item as already done.
#[must_use]
pub fn is_owner_mark(line: &str) -> bool {
    read(line).is_some_and(|(_, owner)| owner)
}

/// What a command says of the item `label`, closed without being worked.
#[must_use]
pub fn closed_without_work(label: &str) -> String {
    format!("{label} was closed without being worked")
}

/// What to do about an item closed without being worked.
pub const LEAVE_CLOSED: &str =
    "leave it closed: the owner marked it already done, or Archive closed it";

#[cfg(test)]
mod tests {
    use super::{in_body, is_owner_mark, note, owner_marked, owner_note, Closing};

    #[test]
    fn a_closing_is_read_back_and_an_items_own_words_are_not_one() {
        for closing in Closing::ALL {
            let line = format!("  - {}\r", note(closing, "2026-12-24"));
            assert_eq!(in_body(&["  - Do it.", &line]), Some(closing));
            assert_eq!(Closing::of(closing.key()), Some(closing));
            assert!(!owner_marked(&["  - Do it.", &line]));
        }
        let own = [
            "  - Closed as not needed on the old page.",
            "Closed as done",
        ];
        assert_eq!(in_body(&own), None);
    }

    #[test]
    fn an_owners_mark_is_already_done_and_is_told_from_an_archive_closing() {
        let line = format!("  - {}", owner_note("2026-12-29"));
        assert_eq!(in_body(&[&line]), Some(Closing::AlreadyDone));
        assert!(owner_marked(&[&line]));
        assert!(is_owner_mark(&line));
        assert!(!is_owner_mark(&format!(
            "  - {}",
            note(Closing::AlreadyDone, "2026-12-29")
        )));
    }
}
