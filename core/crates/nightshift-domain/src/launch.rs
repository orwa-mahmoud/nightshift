//! How a launch of an agent's CLI ended, as far as its own report says: whether it failed in a
//! way that will not get better by trying again, or failed at once having done nothing. A figure
//! the CLI does not report is unknown, and an unknown never counts as nothing done.

/// The longest a launch may have run and still count as having failed at once.
pub const STERILE_SECONDS: f64 = 30.0;
/// How many launches in a row may fail at once before the coordinator moves, when no rule says.
pub const DEFAULT_FALLBACK_AFTER: i64 = 3;
/// Minutes a destination that kept failing is left alone, when no rule says.
pub const DEFAULT_COOLDOWN_MINUTES: i64 = 30;

/// What a CLI reported about one launch. Each figure is `None` when the CLI did not report it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub error: Option<bool>,
    pub turns: Option<u64>,
    pub tokens: Option<u64>,
    pub seconds: Option<f64>,
    /// The words of an error that trying again cannot fix: a lost sign-in, no credit, an endpoint
    /// that is gone.
    pub terminal: Option<String>,
}

/// How a launch counts toward moving the coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// It did some work, or not enough is known to say it did none.
    None,
    /// It reported an error, at most one turn, no tokens, and ended within seconds.
    Sterile,
    /// The host reported an error that will not clear by itself; the words are the host's.
    Terminal(String),
}

/// How a launch counts. A terminal error counts whatever else was reported. A sterile launch
/// needs every one of its four facts reported: one that is missing is not taken as zero.
#[must_use]
pub fn classify(report: &Report) -> Failure {
    if let Some(words) = report.terminal.as_ref().filter(|w| !w.trim().is_empty()) {
        return Failure::Terminal(words.trim().to_owned());
    }
    let sterile = report.error == Some(true)
        && report.turns.is_some_and(|t| t <= 1)
        && report.tokens == Some(0)
        && report.seconds.is_some_and(|s| s <= STERILE_SECONDS);
    if sterile {
        Failure::Sterile
    } else {
        Failure::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed() -> Report {
        Report {
            error: Some(true),
            turns: Some(0),
            tokens: Some(0),
            seconds: Some(1.2),
            terminal: None,
        }
    }

    #[test]
    fn a_launch_is_sterile_only_when_every_fact_says_so() {
        assert_eq!(classify(&failed()), Failure::Sterile);
        assert_eq!(
            classify(&Report {
                turns: Some(1),
                ..failed()
            }),
            Failure::Sterile
        );
        for productive in [
            Report {
                error: Some(false),
                ..failed()
            },
            Report {
                turns: Some(2),
                ..failed()
            },
            Report {
                tokens: Some(40),
                ..failed()
            },
            Report {
                seconds: Some(240.0),
                ..failed()
            },
        ] {
            assert_eq!(classify(&productive), Failure::None, "{productive:?}");
        }
    }

    #[test]
    fn a_figure_the_cli_does_not_report_never_counts_as_zero() {
        for missing in [
            Report {
                tokens: None,
                ..failed()
            },
            Report {
                turns: None,
                ..failed()
            },
            Report {
                seconds: None,
                ..failed()
            },
            Report {
                error: None,
                ..failed()
            },
            Report::default(),
        ] {
            assert_eq!(classify(&missing), Failure::None, "{missing:?}");
        }
    }

    #[test]
    fn a_terminal_error_counts_with_or_without_figures() {
        let lost = Some("Please run /login".to_owned());
        assert_eq!(
            classify(&Report {
                terminal: lost.clone(),
                ..Report::default()
            }),
            Failure::Terminal("Please run /login".into())
        );
        // It used tokens and ran for minutes before the host said so: it still counts at once.
        assert_eq!(
            classify(&Report {
                terminal: lost,
                tokens: Some(9000),
                turns: Some(12),
                seconds: Some(600.0),
                error: Some(true)
            }),
            Failure::Terminal("Please run /login".into())
        );
        assert_eq!(
            classify(&Report {
                terminal: Some("  ".into()),
                ..Report::default()
            }),
            Failure::None
        );
    }
}
