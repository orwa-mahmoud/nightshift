//! When a project's Nightshift folder is large enough to warn about: two limits in megabytes, and
//! the colour a figure takes against them.

/// Megabytes at which the figure turns yellow, when no file states another.
pub const DEFAULT_WARN_AT: u64 = 500;
/// Megabytes at which the figure turns red, when no file states another.
pub const DEFAULT_ALERT_AT: u64 = 2000;

/// Bytes in one megabyte, as sizes are counted here.
const MEGABYTE: u64 = 1_000_000;

/// How a figure stands against the limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    /// Under both limits, or both limits are off.
    None,
    /// At or over `warnAt`, and under `alertAt` or with that one off.
    Warn,
    /// At or over `alertAt`.
    Alert,
}

impl Colour {
    /// The contract's word for this colour.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Warn => "warn",
            Self::Alert => "alert",
        }
    }
}

/// The colour `bytes` takes against limits in megabytes. A limit of 0 is off. The alert wins when
/// both hold.
#[must_use]
pub fn colour(bytes: u64, warn_at: u64, alert_at: u64) -> Colour {
    if alert_at > 0 && bytes >= alert_at.saturating_mul(MEGABYTE) {
        Colour::Alert
    } else if warn_at > 0 && bytes >= warn_at.saturating_mul(MEGABYTE) {
        Colour::Warn
    } else {
        Colour::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_takes_the_colour_of_the_limit_it_reaches_and_zero_turns_that_limit_off() {
        let warn = DEFAULT_WARN_AT * MEGABYTE;
        let alert = DEFAULT_ALERT_AT * MEGABYTE;
        assert_eq!(
            colour(warn - 1, DEFAULT_WARN_AT, DEFAULT_ALERT_AT),
            Colour::None
        );
        assert_eq!(
            colour(warn, DEFAULT_WARN_AT, DEFAULT_ALERT_AT),
            Colour::Warn
        );
        assert_eq!(
            colour(alert, DEFAULT_WARN_AT, DEFAULT_ALERT_AT),
            Colour::Alert
        );
        assert_eq!(colour(alert, 0, DEFAULT_ALERT_AT), Colour::Alert);
        assert_eq!(colour(warn, DEFAULT_WARN_AT, 0), Colour::Warn);
        assert_eq!(colour(alert, 0, 0), Colour::None);
        assert_eq!(colour(150 * MEGABYTE, 100, 200), Colour::Warn);
        assert_eq!(colour(200 * MEGABYTE, 100, 200), Colour::Alert);
    }
}
