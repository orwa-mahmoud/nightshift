//! The steps of an item's review, by the keys the app's contract and the event log give them.

/// What happened in the review of an item's work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Asked,
    Findings,
    ChangesRequested,
    /// Somebody took the returned work up.
    FixStarted,
    Fixed,
    /// The new revision is read, by the same Reviewer or another.
    AskedAgain,
    Approved,
    Integrated,
    /// The Reviewer ended by itself and gave no verdict.
    Ended,
    CheckFailed,
    MergeFailed,
    /// The Reviewer was stopped, or its worker failed, before it gave a verdict.
    Cancelled,
}

impl Step {
    const ALL: [Self; 12] = [
        Self::Asked,
        Self::Findings,
        Self::ChangesRequested,
        Self::FixStarted,
        Self::Fixed,
        Self::AskedAgain,
        Self::Approved,
        Self::Integrated,
        Self::Ended,
        Self::CheckFailed,
        Self::MergeFailed,
        Self::Cancelled,
    ];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::Findings => "findings",
            Self::ChangesRequested => "changesRequested",
            Self::FixStarted => "fixStarted",
            Self::Fixed => "fixed",
            Self::AskedAgain => "askedAgain",
            Self::Approved => "approved",
            Self::Integrated => "integrated",
            Self::Ended => "ended",
            Self::CheckFailed => "checkFailed",
            Self::MergeFailed => "mergeFailed",
            Self::Cancelled => "cancelled",
        }
    }

    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}
