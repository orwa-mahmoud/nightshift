//! An outage of a shift: its session stopped, and the watchman could not bring it back for a while.
//! The shift log tells one in two lines, its start and its end, however many times the watchman
//! tried. [`fold`] gives a log written with several lines for each try the same two.

use std::sync::LazyLock;

use regex::Regex;

use crate::leaving::Why;

/// The cause of an outage under a usage limit.
pub const USAGE_LIMIT: &str = "a usage limit";
/// The cause of an outage while the agent's CLI is signed out.
pub const SIGNED_OUT: &str = "signed out";
/// The cause of an outage while the network cannot be used: no connection, DNS, or the API
/// cannot be reached. Another host or model cannot clear it.
pub const NETWORK: &str = "the network";
const NO_HEADWAY: &str = "the session started for it did no work";
/// How an outage ended that the watchman ended.
pub const BROUGHT_BACK: &str = "the watchman brought the session back";
/// Deaths in a row of one cause before the person is told, when no rule says.
pub const DEFAULT_TELL_AFTER_DEATHS: i64 = 3;

/// Words a CLI or the system uses when the network is the failure: no connection, DNS, or the
/// API cannot be reached. An answer the API did give (500, overloaded, authentication) is not
/// among them.
static NETWORK_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:",
        r"no connection|not connected|network(?: is)? unreachable|network error|",
        r"no internet|check your internet|poor internet|unable to connect|connection error|",
        r"error sending request|",
        r"dns|enotfound|eai_again|getaddrinfo|",
        r"could not resolve|name or service not known|nodename nor servname|",
        r"temporary failure in name resolution|",
        r"can(?:no)?t reach|cannot be reached|failed to connect|couldn'?t connect|",
        r"connection ?(?:refused|reset|timed out)|",
        r"econnrefused|econnreset|etimedout|enetunreach|ehostunreach|",
        r"no route to host|fetch failed",
        r")\b"
    ))
    .expect("compiles")
});

/// Whether `words` say the network failed, so trying another model cannot help.
#[must_use]
pub fn is_network(words: &str) -> bool {
    NETWORK_WORDS.is_match(words)
}

const WATCHMAN: &str = "watchman: ";
/// The longest wait between two tries, in minutes, unless the watch itself looks less often.
const LONGEST_WAIT: u64 = 60;

/// Why a try failed, from the last words of the session it started.
#[must_use]
pub fn cause(last_words: &str) -> String {
    let said = last_words.trim();
    match Why::of_exit(1, said) {
        Why::OutOfUsage => USAGE_LIMIT.to_owned(),
        Why::SignedOut => SIGNED_OUT.to_owned(),
        _ if is_network(said) => NETWORK.to_owned(),
        // A record of the session's stream is nothing it said.
        _ if said.is_empty() || said.starts_with('{') => NO_HEADWAY.to_owned(),
        _ => format!("“{said}”"),
    }
}

/// Whether two causes are one, whatever ids, times and counts their words carry.
#[must_use]
pub fn is_same_cause(one: &str, other: &str) -> bool {
    static VARIES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[0-9a-f]{8}[0-9a-f-]*|[A-Za-z_-]*[0-9][A-Za-z0-9_-]{11,}|[0-9]+")
            .expect("compiles")
    });
    one == other || VARIES.replace_all(one, "#") == VARIES.replace_all(other, "#")
}

/// The minutes to wait after `rounds` rounds of tries failed for one cause: the watch's own
/// `interval` after the first, then twice as long each time.
#[must_use]
pub fn wait_minutes(interval: u64, rounds: u32) -> u64 {
    let factor = 1_u64
        .checked_shl(rounds.saturating_sub(1))
        .unwrap_or(u64::MAX);
    interval
        .saturating_mul(factor)
        .min(LONGEST_WAIT.max(interval))
}

/// The line that starts an outage.
#[must_use]
pub fn started_line(cause: &str) -> String {
    format!("{WATCHMAN}outage started — the shift's session could not be put back to work. Cause: {cause}. The watchman tries again, less often while the cause stays the same")
}

/// An outage that is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outage {
    /// Its first and last moment, as the shift log writes a time.
    pub from: String,
    pub to: String,
    pub tries: usize,
    pub cause: String,
    /// How it ended.
    pub ended: String,
}

impl Outage {
    /// The line that ends it.
    #[must_use]
    pub fn line(&self) -> String {
        let tries = if self.tries == 1 { "try" } else { "tries" };
        format!(
            "{WATCHMAN}outage over — from {} to {}, {} {tries}. Cause: {}. It ended: {}",
            self.from, self.to, self.tries, self.cause, self.ended
        )
    }

    /// The outage a shift log's line says is over.
    #[must_use]
    pub fn of_line(line: &str) -> Option<Self> {
        static OVER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"watchman: outage over — from (.+?) to (.+?), (\d+) (?:try|tries)\. Cause: (.+)\. It ended: (.+)$")
                .expect("compiles")
        });
        let c = OVER.captures(line.trim_end())?;
        Some(Self {
            from: c[1].to_owned(),
            to: c[2].to_owned(),
            tries: c[3].parse().ok()?,
            cause: c[4].to_owned(),
            ended: c[5].to_owned(),
        })
    }
}

/// What one line of an older log says about an outage.
enum Said<'a> {
    /// A step of a try, which the summary stands for.
    Step,
    /// The start of a try.
    Try,
    /// The end of a round of tries, with the session's last words when the line has them.
    RoundFailed(Option<&'a str>),
    /// A round the usage limit ended.
    Limit,
    /// The watchman could not try at all, and why.
    Refused(&'a str),
    /// A try that started no session, and why.
    NotStarted(&'a str),
    /// A revival that worked.
    Revived,
    /// Something else that ends it: work on the shift, or the end of the watch.
    Ends,
    /// Another line of the watchman's.
    Watchman,
    /// A line that says nothing about it.
    Aside,
}

const TRY: &str = "resume attempt ";
const FIRST_TRY: &str = "resume attempt 1 ";
const STEPS: [&str; 9] = [
    "reviving under launch scope ",
    "revival child returned without moving the shift",
    "probable wedge",
    "the session's turn ended at a usage limit and nothing continued it",
    "idle-after-limit — the conversation's turn ended at a usage limit",
    "process lease transfer failed",
    "could not mint a CLI worker",
    "the last turn ended on an API error",
    "Codex usage limit reset time is unknown",
];
const REVIVED: [&str; 3] = [
    "resumed session returned",
    "revival returned",
    "revived in a CLI worker",
];

const ENDS: [&str; 3] = [
    "standing down",
    "moved the coordinator",
    "holding the remaining attempts",
];
const SIGNED_OUT_SAID: &str = " is signed out, so the shift waits";

/// A line without the time it opens with, and that time.
fn stamped(line: &str) -> Option<(&str, &str)> {
    static STAMP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:- )?(\d{4}-\d{2}-\d{2} \d{2}:\d{2}(?::\d{2})?(?: \(UTC[+-]\d{2}:\d{2}\))?) · (.+)$")
            .expect("compiles")
    });
    let c = STAMP.captures(line.trim_end())?;
    Some((c.get(1)?.as_str(), c.get(2)?.as_str()))
}

/// The time a line of the shift log opens with; `None` for a line that opens with none.
#[must_use]
pub fn written_at(line: &str) -> Option<&str> {
    stamped(line).map(|(at, _)| at)
}

fn said(text: &str) -> Said<'_> {
    static FAILED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"all \d+ attempts failed(?: \((.*)\))? — (?:knocking|backing)")
            .expect("compiles")
    });
    if text.starts_with("cleaner: ") {
        return Said::Aside;
    }
    if text.contains(" CLI could not be started: ") {
        return Said::NotStarted(text);
    }
    let Some(line) = text.strip_prefix(WATCHMAN) else {
        return Said::Ends;
    };
    if line.starts_with("outage ") {
        return Said::Aside;
    }
    if let Some(c) = FAILED.captures(line) {
        // “api down?” is the watchman's own guess, not a cause.
        return Said::RoundFailed(c.get(1).map(|m| m.as_str()).filter(|w| *w != "api down?"));
    }
    if line.starts_with("the revival met the usage limit again") {
        Said::Limit
    } else if let Some(why) = line.strip_suffix(". Recovery cannot restore this configured scope.")
    {
        Said::Refused(why)
    } else if line.contains(TRY) {
        Said::Try
    } else if STEPS.iter().any(|s| line.starts_with(s)) {
        Said::Step
    } else if REVIVED.iter().any(|s| line.starts_with(s)) {
        Said::Revived
    } else if ENDS.iter().any(|s| line.contains(s)) {
        Said::Ends
    } else {
        Said::Watchman
    }
}

/// The lines of one stretch in which nobody but the watchman wrote about the shift.
#[derive(Default)]
struct Stretch<'a> {
    /// The lines as they are, for a stretch that repeats nothing.
    lines: Vec<&'a str>,
    /// Those of them the summary does not stand for.
    kept: Vec<&'a str>,
    outages: Vec<Found<'a>>,
    /// The tries since the last round ended, with the first and the last one's time.
    tries: usize,
    since: Option<&'a str>,
    tried: &'a str,
    unstarted: Option<&'a str>,
}

struct Found<'a> {
    from: &'a str,
    to: &'a str,
    tries: usize,
    rounds: usize,
    cause: String,
    /// How many of the kept lines came before it.
    after: usize,
}

impl<'a> Stretch<'a> {
    fn round_failed(&mut self, at: &'a str, cause: String) {
        let from = self.since.take().unwrap_or(at);
        let tries = std::mem::take(&mut self.tries).max(1);
        let cause = self.unstarted.take().map_or(cause, str::to_owned);
        match self.outages.last_mut() {
            Some(open) if is_same_cause(&open.cause, &cause) => {
                open.to = at;
                open.tries += tries;
                open.rounds += 1;
            }
            _ => self.outages.push(Found {
                from,
                to: at,
                tries,
                rounds: 1,
                cause,
                after: self.kept.len(),
            }),
        }
    }

    /// Why a round failed that has no line for its end.
    fn unsaid(&self) -> String {
        let is_signed_out = self.kept.iter().any(|l| l.contains(SIGNED_OUT_SAID));
        if is_signed_out {
            SIGNED_OUT
        } else {
            NO_HEADWAY
        }
        .to_owned()
    }

    fn take(&mut self, line: &'a str) {
        self.lines.push(line);
        let Some((at, text)) = stamped(line) else {
            self.kept.push(line);
            return;
        };
        match said(text) {
            Said::Try => {
                if self.tries > 0 && text.contains(FIRST_TRY) {
                    self.round_failed(self.tried, self.unsaid());
                }
                self.tries += 1;
                self.since.get_or_insert(at);
                self.tried = at;
            }
            Said::Step => {
                self.since.get_or_insert(at);
            }
            Said::RoundFailed(words) => self.round_failed(at, cause(words.unwrap_or_default())),
            Said::Limit => self.round_failed(at, USAGE_LIMIT.to_owned()),
            Said::Refused(why) => self.round_failed(at, why.to_owned()),
            Said::NotStarted(why) => self.unstarted = Some(why),
            Said::Watchman => {
                let told = |k: &&str| stamped(k).is_some_and(|(_, t)| is_same_cause(t, text));
                if !self.kept.iter().any(told) {
                    self.kept.push(line);
                }
            }
            Said::Revived | Said::Ends | Said::Aside => self.kept.push(line),
        }
    }

    /// Write the stretch, which ended as `ended` says, and start another.
    fn close(&mut self, out: &mut Vec<String>, ended: &str) {
        let s = std::mem::take(self);
        if !s.outages.iter().any(|o| o.rounds > 1) {
            out.extend(s.lines.iter().map(ToString::to_string));
            return;
        }
        let last = s.outages.len() - 1;
        let mut kept = 0;
        for (i, o) in s.outages.iter().enumerate() {
            out.extend(s.kept[kept..o.after].iter().map(ToString::to_string));
            kept = o.after;
            out.push(format!("{} · {}", o.from, started_line(&o.cause)));
            // What came while it lasted stays between its two lines.
            let next = s.outages.get(i + 1).map_or(s.kept.len(), |n| n.after);
            out.extend(s.kept[kept..next].iter().map(ToString::to_string));
            kept = next;
            let over = Outage {
                from: o.from.to_owned(),
                to: o.to.to_owned(),
                tries: o.tries + if i == last { s.tries } else { 0 },
                cause: o.cause.clone(),
                ended: if i == last {
                    ended.to_owned()
                } else {
                    changed_to(&s.outages[i + 1].cause)
                },
            };
            out.push(format!("{} · {}", o.to, over.line()));
        }
    }
}

/// How an outage ended that went on for another cause.
#[must_use]
pub fn changed_to(cause: &str) -> String {
    format!("the cause changed to {cause}")
}

/// Enough of `text` to know the line by.
fn start_of(text: &str) -> String {
    const LONGEST: usize = 80;
    if text.chars().count() <= LONGEST {
        return text.to_owned();
    }
    text.chars().take(LONGEST).chain(['…']).collect()
}

/// `log` with the watchman's repeated lines about one outage folded into its start and its end.
/// Every revival that worked and every line somebody else wrote stays, in its order. A log with
/// nothing repeated comes back as it is.
#[must_use]
pub fn fold(log: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut stretch = Stretch::default();
    for line in log.lines() {
        let ended = stamped(line).and_then(|(_, text)| match said(text) {
            Said::Revived => Some(BROUGHT_BACK.to_owned()),
            Said::Ends => Some(format!("the log goes on with “{}”", start_of(text))),
            _ => None,
        });
        if let Some(ended) = ended {
            stretch.close(&mut out, &ended);
            out.push(line.to_owned());
        } else {
            stretch.take(line);
        }
    }
    stretch.close(&mut out, "the log ends here");
    let mut text = out.join("\n");
    if log.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{
        cause, fold, is_network, is_same_cause, wait_minutes, Outage, NETWORK, NO_HEADWAY,
        SIGNED_OUT, USAGE_LIMIT,
    };

    /// One round of three tries that failed, as an older watchman logged it at `hour`.
    fn round(hour: &str, end: &str) -> String {
        let start = format!("2026-10-04 {hour}:00 · watchman: probable wedge — a session sits at an errored prompt with nobody there; reviving its conversation\n");
        let tries = [1, 2, 3].map(|n| format!("2026-10-04 {hour}:0{n} · watchman: site quiet 10m+ with open boxes — resume attempt {n} (--continue fallback)\n2026-10-04 {hour}:0{n} · watchman: reviving under launch scope host-default\n2026-10-04 {hour}:0{n} · watchman: revival child returned without moving the shift — not counting it as a resume\n")).concat();
        start + &tries + &format!("2026-10-04 {hour}:09 · watchman: {end}\n")
    }

    fn overs(text: &str) -> Vec<Outage> {
        text.lines().filter_map(Outage::of_line).collect()
    }

    #[test]
    fn an_old_log_keeps_the_work_the_revivals_and_the_cleaner_and_says_each_outage_in_two_lines() {
        let failed = |n: u32| {
            format!("all 3 attempts failed (model not found, request req_01{n}abcdefghij) — knocking again in 10m")
        };
        let kept = [
            "2026-10-04 00:10 · item 1 started",
            "2026-10-04 01:30 · cleaner: removed 2 leftover(s), reclaimed 9 bytes, skipped 0, failed 0",
            "2026-10-04 05:00 · watchman: resumed session returned — the night is one thread: claude --resume s1",
            "2026-10-04 05:10 · item 1 ticked · abc",
        ];
        let log = [
            "# Shift log\n\n",
            kept[0],
            "\n",
            &round("01", &failed(1)),
            kept[1],
            "\n",
            &round("02", &failed(2)),
            &round("03", &failed(3)),
            &round(
                "04",
                "the revival met the usage limit again — waiting for the reset, then trying again",
            ),
            kept[2],
            "\n",
            kept[3],
            "\n",
        ]
        .concat();
        let text = fold(&log);
        for line in kept {
            assert!(
                text.lines().any(|l| l == line),
                "{line} is gone from {text}"
            );
        }
        assert!(text.starts_with("# Shift log\n\n"));
        assert_eq!(text.lines().count(), 2 + kept.len() + 4, "{text}");
        let over = overs(&text);
        assert_eq!(over.len(), 2);
        assert_eq!((over[0].tries, over[1].tries), (9, 3));
        assert_eq!(
            (over[0].from.as_str(), over[0].to.as_str()),
            ("2026-10-04 01:00", "2026-10-04 03:09")
        );
        assert!(over[0].cause.contains("model not found"));
        assert_eq!(over[1].cause, USAGE_LIMIT);
        assert_eq!(fold(&text), text, "folding twice changes nothing");
    }

    #[test]
    fn a_signed_out_night_is_one_outage_though_its_rounds_have_no_last_line() {
        let told = "2026-10-04 01:05 · watchman: Claude Code is signed out, so the shift waits: run `claude auth login`\n";
        let tries = |hour| {
            round(hour, "x")
                .lines()
                .take(4)
                .fold(String::new(), |all, l| all + l + "\n")
        };
        let text = fold(&format!(
            "{}{told}{}{}",
            tries("01"),
            tries("02"),
            tries("03")
        ));
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(text.contains(told));
        let over = overs(&text);
        assert_eq!((over[0].tries, over[0].cause.as_str()), (3, SIGNED_OUT));
    }

    #[test]
    fn a_log_that_repeats_nothing_stays_as_it_is() {
        let log = round(
            "01",
            "all 3 attempts failed (api down?) — knocking again in 10m",
        ) + "2026-10-04 05:00 · watchman: revival returned — the night continues\n";
        assert_eq!(fold(&log), log);
        assert_eq!(fold(""), "");
    }

    #[test]
    fn work_between_two_outages_keeps_them_apart() {
        let end = "all 3 attempts failed (api down?) — knocking again in 10m";
        let two = round("01", end) + &round("02", end);
        let log = format!(
            "{two}2026-10-04 03:00 · item 2 started\n{}{}",
            round("04", end),
            round("05", end)
        );
        let over = overs(&fold(&log));
        assert_eq!(over.len(), 2);
        assert!(over.iter().all(|o| o.tries == 6 && o.cause == NO_HEADWAY));
    }

    #[test]
    fn a_cause_is_the_same_whatever_ids_and_times_it_names() {
        let (one, other) = (
            cause("API Error 404 model not found (request req_011CabcDEF22xyz)"),
            cause("API Error 404 model not found (request req_022CxyzABC99fgh)"),
        );
        assert!(is_same_cause(&one, &other));
        assert!(!is_same_cause(&one, &cause("Connection refused")));
        assert_eq!(
            cause("You've hit your usage limit · resets 3pm"),
            USAGE_LIMIT
        );
        assert_eq!(cause("{\"type\":\"system\"}"), NO_HEADWAY);
        assert_eq!(
            cause("API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)"),
            NETWORK
        );
    }

    #[test]
    fn a_network_error_is_told_apart_from_an_answer_the_api_gave() {
        for words in [
            "no connection",
            "network unreachable",
            "API Error: Can't reach the API server (ENOTFOUND)",
            "Could not resolve host: api.example",
            "connect ECONNREFUSED 127.0.0.1:443",
            "API Error: Connection error.",
            "Unable to connect to API (ConnectionRefused)",
            "stream disconnected before completion: error sending request for url",
        ] {
            assert!(is_network(words), "{words}");
            assert_eq!(cause(words), NETWORK, "{words}");
        }
        for words in [
            "API Error: 500 Internal Server Error",
            "overloaded_error",
            "API Error: 401 authentication_error: Invalid API key",
            "Please run /login",
            "model not found",
        ] {
            assert!(!is_network(words), "{words}");
            assert_ne!(cause(words), NETWORK, "{words}");
        }
    }

    #[test]
    fn the_wait_doubles_up_to_an_hour_or_the_watchs_own_interval() {
        let waits: Vec<u64> = [1, 2, 3, 4, 90].map(|n| wait_minutes(10, n)).into();
        assert_eq!(waits, [10, 20, 40, 60, 60]);
        assert_eq!(wait_minutes(90, 5), 90);
    }
}
