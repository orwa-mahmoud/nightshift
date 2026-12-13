//! A streak of one tool call failing the same way, again and again, with nothing else done in
//! between. Only the last call's fingerprints and a count are kept: never its arguments or what it
//! printed. The streak is an observation for the model, which decides what to do about it.

use std::sync::LazyLock;

use regex::Regex;
use sha2::{Digest, Sha256};

/// How many identical failures in a row bring a warning when no rule says.
pub const DEFAULT_WARN_AT: u32 = 6;
/// The shipped stopping threshold: zero, which never refuses a request.
pub const DEFAULT_STOP_AT: u32 = 0;

/// The parts of a failure's text that differ between two runs of the same failure: how long it
/// took and when it ran.
static VOLATILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b[0-9]{4}-[0-9]{2}-[0-9]{2}\b|\b[0-9]{1,2}:[0-9]{2}(?::[0-9]{2})?(?:\.[0-9]+)?\b|\b[0-9]+(?:\.[0-9]+)?\s?(?:ns|µs|us|ms|s|sec|secs|seconds|m|min|mins|minutes)\b")
        .expect("compiles")
});
/// The programs whose whole job is to wait: a call that runs one is a planned pause.
const WAITERS: [&str; 4] = ["sleep", "wait", "watch", "timeout"];

/// A short, stable name for a text: no part of the text can be read back from it.
#[must_use]
pub fn fingerprint(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.len().to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .take(16)
        .fold(String::new(), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// A failure's text with its durations, times and dates left out, so the same failure reads the
/// same however long it took.
#[must_use]
pub fn steady(output: &str) -> String {
    VOLATILE.replace_all(output, "~").into_owned()
}

/// Whether a shell command is itself a wait or a poll: one of its commands is a program that only
/// waits.
#[must_use]
pub fn waits(command: &str) -> bool {
    command
        .split(['|', ';', '&', '\n', '(', ')'])
        .filter_map(|part| part.split_whitespace().find(|w| !w.contains('=')))
        .any(|program| WAITERS.contains(&program.rsplit('/').next().unwrap_or(program)))
}

/// One completed tool call, as far as the guard needs to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// A call that failed, with a result the host reported.
    Failure {
        /// The fingerprint of the tool, its input and where it ran.
        input: String,
        /// The fingerprint of how it failed.
        result: String,
        /// The host's id for the call; empty when it gave none.
        call: String,
        /// When it started and ended, in milliseconds, where the host says how long it took.
        started_ms: Option<i64>,
        ended_ms: i64,
    },
    /// Anything else that was done: an edit, another tool, a success, a wait, a result the host
    /// did not report. It ends a streak.
    Other { call: String },
    /// A read: it changes nothing, so it neither counts nor ends a streak.
    Outside,
}

/// The streak a session keeps: where it runs, the last failing call and how often it failed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Streak {
    pub run: String,
    pub item: String,
    pub input: String,
    pub result: String,
    pub count: u32,
    /// The last call counted, so the same event seen twice counts once.
    pub call: String,
    pub ended_ms: i64,
    /// Whether a warning is owed to the model and has not been said yet.
    pub warn_due: bool,
}

impl Streak {
    /// The streak as the one line a session's file keeps.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.run,
            self.item.replace(['\t', '\n'], " "),
            self.input,
            self.result,
            self.count,
            self.call.replace(['\t', '\n'], " "),
            self.ended_ms,
            u8::from(self.warn_due)
        )
    }

    /// The streak a file's line holds; `None` for a line that is not one.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let parts: Vec<&str> = line.trim_end_matches('\n').split('\t').collect();
        let [run, item, input, result, count, call, ended_ms, warn_due] = parts.as_slice() else {
            return None;
        };
        Some(Self {
            run: (*run).to_owned(),
            item: (*item).to_owned(),
            input: (*input).to_owned(),
            result: (*result).to_owned(),
            count: count.parse().ok()?,
            call: (*call).to_owned(),
            ended_ms: ended_ms.parse().ok()?,
            warn_due: *warn_due == "1",
        })
    }

    /// Whether a request with this input fingerprint, in this run and item, is the one that keeps
    /// failing, at or past the stopping threshold. A threshold of zero never refuses.
    #[must_use]
    pub fn refuses(&self, run: &str, item: &str, input: &str, stop_at: u32) -> bool {
        stop_at > 0
            && self.count >= stop_at
            && self.run == run
            && self.item == item
            && self.input == input
    }
}

/// The streak after one more completed call in `run` and `item`. A failure that matches the
/// streak in every part extends it; any other failure starts a new one; anything else that was
/// done ends it; a read leaves it as it is. The same call seen again changes nothing, and a call
/// that started before the last one ended cannot be put in order, so it starts over. A warning
/// becomes due once, when the count reaches `warn_at`; zero never warns.
#[must_use]
pub fn step(
    before: Option<Streak>,
    run: &str,
    item: &str,
    seen: &Seen,
    warn_at: u32,
) -> Option<Streak> {
    match seen {
        Seen::Outside => before,
        Seen::Other { call } => match before {
            // The call that was just counted, reported a second time, is not something new.
            Some(streak) if !call.is_empty() && streak.call == *call => Some(streak),
            _ => None,
        },
        Seen::Failure {
            input,
            result,
            call,
            started_ms,
            ended_ms,
        } => {
            let fresh = |count| Streak {
                run: run.to_owned(),
                item: item.to_owned(),
                input: input.clone(),
                result: result.clone(),
                count,
                call: call.clone(),
                ended_ms: *ended_ms,
                warn_due: false,
            };
            let Some(streak) = before else {
                return Some(fresh(1));
            };
            if !call.is_empty() && streak.call == *call {
                return Some(streak);
            }
            let overlaps = started_ms.is_some_and(|started| started < streak.ended_ms);
            let same = streak.run == run
                && streak.item == item
                && streak.input == *input
                && streak.result == *result;
            if !same || overlaps {
                return Some(fresh(1));
            }
            let count = streak.count.saturating_add(1);
            Some(Streak {
                warn_due: streak.warn_due || (warn_at > 0 && count == warn_at),
                ..fresh(count)
            })
        }
    }
}

/// What the model is told when the same call has failed the same way `count` times. It names the
/// tool, never what was run.
#[must_use]
pub fn warning(tool: &str, count: u32) -> String {
    format!("The same {tool} call has now failed the same way {count} times in a row, with nothing else done in between. This is only an observation: you decide. Reading the failure again, changing the approach, or parking the blocker and moving to another item are all open to you.")
}

/// What the model is told when the next identical request is refused once.
#[must_use]
pub fn refusal(tool: &str, count: u32) -> String {
    format!("BLOCKED once: this exact {tool} call has failed the same way {count} times in a row, and this project's rules (loopGuard.stopAt) stop the next identical request once. The count starts again now, so the same request will run if you send it again. Consider reading the failure, changing the approach, or parking the blocker and moving on.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(n: i64, input: &str, result: &str) -> Seen {
        Seen::Failure {
            input: input.into(),
            result: result.into(),
            call: format!("call-{n}"),
            started_ms: None,
            ended_ms: n * 1000,
        }
    }

    fn other(n: i64) -> Seen {
        Seen::Other {
            call: format!("call-{n}"),
        }
    }

    /// Run the calls in order and return the final streak and how many warnings became due.
    fn play(calls: &[Seen]) -> (Option<Streak>, u32) {
        let (mut streak, mut warnings) = (None, 0);
        for seen in calls {
            streak = step(streak, "night", "1. One.", seen, DEFAULT_WARN_AT);
            if let Some(s) = streak.as_mut().filter(|s| s.warn_due) {
                warnings += 1;
                s.warn_due = false;
            }
        }
        (streak, warnings)
    }

    #[test]
    fn twenty_identical_failures_warn_once() {
        let calls: Vec<Seen> = (1..=20).map(|n| failure(n, "in", "out")).collect();
        let (streak, warnings) = play(&calls);
        assert_eq!((streak.expect("a streak").count, warnings), (20, 1));
    }

    #[test]
    fn anything_else_done_in_between_ends_the_streak() {
        // Twenty rounds of the same failing test, each after an edit.
        let cycles: Vec<Seen> = (1..=20)
            .flat_map(|n| [failure(2 * n, "in", "out"), other(2 * n + 1)])
            .collect();
        assert_eq!(play(&cycles), (None, 0));
        // A result that changes each time, and an input that does.
        let moving: Vec<Seen> = (1..=20)
            .map(|n| failure(n, "in", &format!("out-{n}")))
            .collect();
        assert_eq!(play(&moving).1, 0);
        let varied: Vec<Seen> = (1..=20)
            .map(|n| failure(n, &format!("in-{n}"), "out"))
            .collect();
        assert_eq!(play(&varied).1, 0);
        // A success between failures is something else that was done.
        let mixed: Vec<Seen> = (1..=20)
            .map(|n| {
                if n % 5 == 0 {
                    other(n)
                } else {
                    failure(n, "in", "out")
                }
            })
            .collect();
        assert_eq!(play(&mixed).1, 0);
    }

    #[test]
    fn a_read_neither_counts_nor_ends_a_streak() {
        let calls: Vec<Seen> = (1..=20)
            .flat_map(|n| [failure(n, "in", "out"), Seen::Outside])
            .collect();
        assert_eq!(play(&calls).1, 1);
        assert_eq!(play(&vec![Seen::Outside; 20]), (None, 0));
    }

    #[test]
    fn the_same_event_twice_counts_once() {
        let calls: Vec<Seen> = (1..=6)
            .flat_map(|n| [failure(n, "in", "out"), failure(n, "in", "out")])
            .collect();
        let (streak, warnings) = play(&calls);
        assert_eq!((streak.expect("a streak").count, warnings), (6, 1));
    }

    #[test]
    fn calls_that_overlap_cannot_be_ordered_and_start_over() {
        let overlapping = |n: i64| Seen::Failure {
            input: "in".into(),
            result: "out".into(),
            call: format!("call-{n}"),
            // Each started before the one before it ended.
            started_ms: Some(n * 1000 - 1500),
            ended_ms: n * 1000,
        };
        let calls: Vec<Seen> = (1..=20).map(overlapping).collect();
        let (streak, warnings) = play(&calls);
        assert_eq!((streak.expect("a streak").count, warnings), (1, 0));
    }

    #[test]
    fn another_item_or_run_never_shares_a_streak() {
        let mut streak = None;
        for n in 1..=5 {
            streak = step(
                streak,
                "night",
                "1. One.",
                &failure(n, "in", "out"),
                DEFAULT_WARN_AT,
            );
        }
        let moved = step(
            streak.clone(),
            "night",
            "2. Two.",
            &failure(6, "in", "out"),
            DEFAULT_WARN_AT,
        )
        .expect("a streak");
        assert_eq!((moved.count, moved.warn_due), (1, false));
        let other_run = step(
            streak,
            "day",
            "1. One.",
            &failure(6, "in", "out"),
            DEFAULT_WARN_AT,
        )
        .expect("a streak");
        assert_eq!(other_run.count, 1);
    }

    #[test]
    fn only_a_set_threshold_refuses_and_only_the_identical_request() {
        let mut streak = None;
        for n in 1..=12 {
            streak = step(
                streak,
                "night",
                "1. One.",
                &failure(n, "in", "out"),
                DEFAULT_WARN_AT,
            );
        }
        let streak = streak.expect("a streak");
        assert!(
            !streak.refuses("night", "1. One.", "in", DEFAULT_STOP_AT),
            "off unless set"
        );
        assert!(streak.refuses("night", "1. One.", "in", 12));
        assert!(
            !streak.refuses("night", "1. One.", "another", 12),
            "a different request proceeds"
        );
        assert!(!streak.refuses("night", "2. Two.", "in", 12));
        assert!(!streak.refuses("night", "1. One.", "in", 13));
    }

    #[test]
    fn a_streak_survives_its_file_and_holds_no_text_of_the_call() {
        let secret = "curl --token hunter2 https://example.test";
        let input = fingerprint(&["Bash", secret, "/work"]);
        let s = Streak {
            run: "night".into(),
            item: "1. One.".into(),
            input: input.clone(),
            result: fingerprint(&["1", "boom"]),
            count: 7,
            call: "call-7".into(),
            ended_ms: 7000,
            warn_due: true,
        };
        assert_eq!(Streak::parse(&s.line()), Some(s.clone()));
        assert!(!s.line().contains("hunter2") && !s.line().contains("curl"));
        assert_eq!(input.len(), 32);
        assert_ne!(
            fingerprint(&["ab", "c"]),
            fingerprint(&["a", "bc"]),
            "parts do not run together"
        );
        assert!(!warning("Bash", 6).contains("curl") && !refusal("Bash", 12).contains("curl"));
    }

    #[test]
    fn a_failure_reads_the_same_however_long_it_took() {
        assert_eq!(
            steady("test result: FAILED. 1 passed; 2 failed; finished in 0.31s at 06:14:02"),
            steady("test result: FAILED. 1 passed; 2 failed; finished in 12.07s at 06:19:40")
        );
        assert_ne!(
            steady("2 failed"),
            steady("3 failed"),
            "a count that changes is a changed result"
        );
        assert!(waits("sleep 30 && gh run view 12"));
        assert!(waits("FOO=1 /bin/sleep 5"));
        assert!(waits("gh run watch 12 | cat; wait"));
        assert!(!waits("cargo test sleepy_case"));
    }
}
