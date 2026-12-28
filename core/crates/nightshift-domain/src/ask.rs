//! A decision put to the owner live: the shift's mode, what happens when no answer comes in time,
//! and the card a parked decision's own file carries, so its deadline and its answer read the same
//! after a restart and from every window.

use crate::record;

/// The header fields a decision file keeps for its card.
pub const UNTIL: &str = "ask-until";
pub const ON_TIMEOUT: &str = "on-timeout";
pub const STATE: &str = "ask-state";
/// The id of the submission that answered, so the same submission sent again changes nothing.
pub const SUBMISSION: &str = "submission";
/// Set on an answer that came after the default had shipped.
pub const FOLLOW_UP: &str = "follow-up";
/// The status of a decision put off into a draft.
pub const PUT_OFF: &str = "later";

/// Whether a parked decision is put to the owner live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The decision is parked with its default, and the default ships.
    #[default]
    Default,
    /// The decision opens a card in the app and waits for the owner.
    Ask,
}

impl Mode {
    pub const WORDS: [&'static str; 2] = ["default", "ask"];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Ask => "ask",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "default" => Some(Self::Default),
            "ask" => Some(Self::Ask),
            _ => None,
        }
    }
}

/// What happens to a decision nobody answered in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnTimeout {
    /// Its default ships, and a later answer is a follow-up.
    #[default]
    Default,
    /// It stays undecided while other work goes on.
    Defer,
    /// The shift waits for the answer.
    Wait,
}

impl OnTimeout {
    pub const WORDS: [&'static str; 3] = ["default", "defer", "wait"];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Defer => "defer",
            Self::Wait => "wait",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "default" => Some(Self::Default),
            "defer" => Some(Self::Defer),
            "wait" => Some(Self::Wait),
            _ => None,
        }
    }
}

/// Where a card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardState {
    /// Parked, and the shift has not yet been told it is on the owner's screen.
    New,
    /// On the owner's screen, the shift told.
    Shown,
    /// Nobody answered in time and the default shipped.
    DefaultApplied,
    /// Nobody answered in time; it stays undecided.
    Deferred,
    /// Nobody answered in time; the shift waits.
    Waiting,
}

impl CardState {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Shown => "shown",
            Self::DefaultApplied => "default-applied",
            Self::Deferred => "deferred",
            Self::Waiting => "waiting",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Self {
        match word {
            "shown" => Self::Shown,
            "default-applied" => Self::DefaultApplied,
            "deferred" => Self::Deferred,
            "waiting" => Self::Waiting,
            _ => Self::New,
        }
    }

    /// The state a card passes to when its time runs out with no answer.
    #[must_use]
    pub fn after(on_timeout: OnTimeout) -> Self {
        match on_timeout {
            OnTimeout::Default => Self::DefaultApplied,
            OnTimeout::Defer => Self::Deferred,
            OnTimeout::Wait => Self::Waiting,
        }
    }
}

/// The card a decision file carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    /// UNIX seconds: when the time to answer runs out.
    pub until: i64,
    pub on_timeout: OnTimeout,
    pub state: CardState,
}

impl Card {
    /// The card of a decision file; `None` for one that was never put to the owner live.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        let until = record::get(text, UNTIL).parse().ok()?;
        Some(Self {
            until,
            on_timeout: OnTimeout::parse(&record::get(text, ON_TIMEOUT)).unwrap_or_default(),
            state: CardState::parse(&record::get(text, STATE)),
        })
    }

    /// Whether the time to answer has run out at `now`.
    #[must_use]
    pub fn expired(&self, now: i64) -> bool {
        now >= self.until
    }

    /// Whether an answer at `now` comes after the default shipped: the card says so, or its time
    /// ran out under the rule that ships the default, whether or not the shift has yet been told.
    #[must_use]
    pub fn default_shipped(&self, now: i64) -> bool {
        self.state == CardState::DefaultApplied
            || (self.on_timeout == OnTimeout::Default && self.expired(now))
    }
}

/// A new decision file's text with its card: when its time runs out and what happens then.
#[must_use]
pub fn stamped(text: &str, until: i64, on_timeout: OnTimeout) -> Option<String> {
    let text = record::set(text, UNTIL, &until.to_string())?;
    let text = record::set(&text, ON_TIMEOUT, on_timeout.word())?;
    record::set(&text, STATE, CardState::New.word())
}

/// What the shift is told when a decision goes on the owner's screen.
#[must_use]
pub fn shown_notice(title: &str, id: &str, until: &str, on_timeout: OnTimeout) -> String {
    let then = match on_timeout {
        OnTimeout::Default => "With no answer by then, apply your default; an answer that comes later will reach you as a message, to rework what the default touched.".to_owned(),
        OnTimeout::Defer => "With no answer by then, leave it undecided, build nothing on a guess for it, and carry on with other work; the answer will reach you as a message.".to_owned(),
        OnTimeout::Wait => format!("This shift waits for the owner: work other items meanwhile, and with nothing else to do run `ns decide {id} wait` until it is answered."),
    };
    format!("The decision '{title}' ({id}) is on the owner's screen until {until}. Keep working on other items until it is answered. {then}")
}

/// What the shift is told when a card's time runs out with no answer.
#[must_use]
pub fn expired_notice(title: &str, id: &str, minutes: i64, on_timeout: OnTimeout) -> String {
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    match on_timeout {
        OnTimeout::Default => format!("No answer from the owner on '{title}' ({id}) after {minutes} {unit}. Apply your default. The decision stays open, and a later answer will reach you as a follow-up message."),
        OnTimeout::Defer => format!("No answer from the owner on '{title}' ({id}) after {minutes} {unit}. It stays undecided: do not apply a default, and carry on with work that does not depend on it. The answer will reach you as a message."),
        OnTimeout::Wait => format!("No answer from the owner yet on '{title}' ({id}) after {minutes} {unit}. This shift waits for it: carry on with work that does not depend on it, and with nothing else to do run `ns decide {id} wait` until it is answered."),
    }
}

/// The message that carries the owner's answer to the shift.
#[must_use]
pub fn answer_message(title: &str, id: &str, status: &str, note: &str, late: bool) -> String {
    if status == PUT_OFF {
        let mut text = format!("The owner put off the decision '{title}' ({id}): your default stands, and the question waits as a draft for a later shift. Do not ask it again.");
        if !note.trim().is_empty() {
            text.push(' ');
            text.push_str(note.trim());
        }
        return text;
    }
    let mut text = format!("Answer to the decision '{title}' ({id}): {status}.");
    if !note.trim().is_empty() {
        text.push(' ');
        text.push_str(note.trim());
    }
    let stands = note.trim().is_empty() && matches!(status, "approved" | "ignored");
    if late && stands {
        text.push_str(" Your default stands: there is nothing to rework.");
    } else if late {
        text.push_str(" This answer came after the default was applied: it is a follow-up. Rework what the default touched where the answer differs, and say so in the item's receipt.");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "---\nkind: decision\nstatus: open\n---\n# Which store?\n";

    #[test]
    fn a_card_reads_back_from_the_file_that_carries_it() {
        assert_eq!(
            Card::of(FILE),
            None,
            "a decision never put to the owner has no card"
        );
        let text = stamped(FILE, 1_700_000_600, OnTimeout::Defer).expect("the header takes it");
        let card = Card::of(&text).expect("it has a card");
        assert_eq!(
            (card.until, card.on_timeout, card.state),
            (1_700_000_600, OnTimeout::Defer, CardState::New)
        );
        assert!(!card.expired(1_700_000_599));
        assert!(card.expired(1_700_000_600));
    }

    #[test]
    fn only_the_rule_that_ships_the_default_makes_an_answer_late() {
        let card = |on_timeout, state| Card {
            until: 100,
            on_timeout,
            state,
        };
        // In time, whatever the rule.
        assert!(!card(OnTimeout::Default, CardState::Shown).default_shipped(99));
        // Out of time under the default rule: late, even before the shift was told.
        assert!(card(OnTimeout::Default, CardState::Shown).default_shipped(100));
        assert!(card(OnTimeout::Default, CardState::DefaultApplied).default_shipped(500));
        // Deferred or waiting: a later answer still answers the decision.
        assert!(!card(OnTimeout::Defer, CardState::Deferred).default_shipped(500));
        assert!(!card(OnTimeout::Wait, CardState::Waiting).default_shipped(500));
    }

    #[test]
    fn every_word_reads_back() {
        for word in Mode::WORDS {
            assert_eq!(Mode::parse(word).map(Mode::word), Some(word));
        }
        for word in OnTimeout::WORDS {
            assert_eq!(OnTimeout::parse(word).map(OnTimeout::word), Some(word));
        }
        assert_eq!(Mode::parse("loud"), None);
        for state in [
            CardState::New,
            CardState::Shown,
            CardState::DefaultApplied,
            CardState::Deferred,
            CardState::Waiting,
        ] {
            assert_eq!(CardState::parse(state.word()), state);
        }
    }
}
