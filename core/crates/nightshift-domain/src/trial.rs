//! What one tiny request to an agent says about it: ready, signed out, out of usage, or why not.

use std::sync::LazyLock;

use regex::Regex;

/// The request: short to send, and short to answer.
pub const REQUEST: &str = "Reply with the one word ready. Use no tools.";
const SAID_MAX: usize = 200;

/// Words an agent refuses with when its usage is spent. They are looked for first: a quota is often
/// refused with the words of a sign-in beside it.
static SPENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(usage|rate|session|weekly|monthly|hour|spend(ing)?) limit|hit your limit|quota|out of (usage|credits|extra usage)|credit balance|resource.?exhausted|\b429\b").expect("compiles")
});
static SIGNED_OUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)authenticat|unauthori[sz]ed|not (logged|signed) in|(log|sign)[ -]?in\b|/login|api.?key|oauth|\b401\b").expect("compiles")
});

/// What came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Ready,
    SignedOut,
    OutOfUsage,
    /// Nothing within the time it had.
    Silent,
    Failed,
}

impl Answer {
    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::SignedOut => "signedOut",
            Self::OutOfUsage => "outOfUsage",
            Self::Silent => "silent",
            Self::Failed => "failed",
        }
    }
}

/// The mark a notice opens with: a remark beside the answer, whose words are no reason for it.
const NOTICE: char = '\u{26a0}';

/// The lines that answer: all but the notices.
fn answering(printed: &str) -> String {
    printed
        .lines()
        .filter(|line| !line.trim_start().starts_with(NOTICE))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What an agent's CLI left: what it printed, and its exit code, `None` when it was ended for
/// taking too long.
#[must_use]
pub fn read(printed: &str, exit: Option<i32>) -> Answer {
    let printed = answering(printed);
    match exit {
        Some(0) if !printed.trim().is_empty() => Answer::Ready,
        _ if SPENT.is_match(&printed) => Answer::OutOfUsage,
        _ if SIGNED_OUT.is_match(&printed) => Answer::SignedOut,
        None => Answer::Silent,
        _ => Answer::Failed,
    }
}

/// The line the agent said why on: the one the answer was read from, else its last one with words.
#[must_use]
pub fn said(printed: &str, answer: Answer) -> Option<String> {
    let words = match answer {
        Answer::Ready => return None,
        Answer::OutOfUsage => Some(&*SPENT),
        Answer::SignedOut => Some(&*SIGNED_OUT),
        Answer::Silent | Answer::Failed => None,
    };
    let printed = answering(printed);
    let lines = || {
        printed
            .lines()
            .map(str::trim)
            .filter(|l| l.chars().any(char::is_alphanumeric))
    };
    words
        .and_then(|w| lines().find(|l| w.is_match(l)))
        .or_else(|| lines().next_back())
        .map(|l| {
            crate::observed::without_secrets(l)
                .chars()
                .take(SAID_MAX)
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::{read, said, Answer};

    #[test]
    fn an_answer_is_read_from_what_each_agent_really_prints() {
        for (printed, exit, want) in [
            ("ready\n", Some(0), Answer::Ready),
            (
                "Failed to authenticate: OAuth session expired and could not be refreshed",
                Some(1),
                Answer::SignedOut,
            ),
            (
                "Error: Not logged in. Run agent login",
                Some(1),
                Answer::SignedOut,
            ),
            (
                "You've hit your session limit · resets 3pm",
                Some(1),
                Answer::OutOfUsage,
            ),
            (
                "You've hit your 5-hour limit · resets 1:30am (Asia/Dubai)",
                Some(1),
                Answer::OutOfUsage,
            ),
            (
                "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)",
                Some(1),
                Answer::Failed,
            ),
            (
                "401 insufficient_quota: check your plan",
                Some(1),
                Answer::OutOfUsage,
            ),
            ("Please visit the URL to log in:", None, Answer::SignedOut),
            ("", None, Answer::Silent),
            ("", Some(0), Answer::Failed),
            ("panic: no such model", Some(2), Answer::Failed),
            (
                "⚠ claude.ai connectors are disabled because ANTHROPIC_API_KEY is set and takes precedence over your login\nAPI Error: 500",
                Some(1),
                Answer::Failed,
            ),
        ] {
            assert_eq!(read(printed, exit), want, "{printed}");
        }
        assert_eq!(
            said("starting\nNot logged in\nbye", Answer::SignedOut).as_deref(),
            Some("Not logged in")
        );
        assert_eq!(
            said("⚠ connectors are off: ANTHROPIC_API_KEY takes precedence over your login\nInvalid API key", Answer::SignedOut).as_deref(),
            Some("Invalid API key")
        );
        assert_eq!(
            said("a\npanic: no such model\n\n", Answer::Failed).as_deref(),
            Some("panic: no such model")
        );
    }
}
