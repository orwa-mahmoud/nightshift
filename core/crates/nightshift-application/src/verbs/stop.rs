//! How a verb that changes nothing says so: a call written wrong, or a refusal with its repair.

/// Why a call did nothing: its usage, or what stands in its way and what to do about it.
pub(super) enum Stop {
    /// The call is written wrong. The words are empty when its help was asked for.
    Usage(String),
    Refuse(String, String),
}

pub(super) fn usage(message: impl Into<String>) -> Stop {
    Stop::Usage(message.into())
}

pub(super) fn refuse(what: impl Into<String>, repair: impl Into<String>) -> Stop {
    Stop::Refuse(what.into(), repair.into())
}

/// The exit statuses a verb ends with when it did nothing.
pub(super) struct Exits {
    pub usage: u8,
    pub refused: u8,
}

/// Says why `verb` did nothing, and the exit status it ends with.
pub(super) fn tell(stop: &Stop, verb: &str, exits: &Exits) -> u8 {
    match stop {
        Stop::Usage(message) => {
            if !message.is_empty() {
                eprintln!("{verb}: {message}");
            }
            exits.usage
        }
        Stop::Refuse(what, repair) => {
            super::refuse(what, Some(repair));
            exits.refused
        }
    }
}
