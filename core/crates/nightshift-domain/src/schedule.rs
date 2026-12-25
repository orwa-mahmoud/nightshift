//! The records of schedules and of their starts: the checks their fields pass, how a cadence reads, and the Markdown
//! each record is written as.

/// A real calendar date, `YYYY-MM-DD`.
#[must_use]
pub fn date_ok(d: &str) -> bool {
    let b = d.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let (Some(y), Some(m), Some(day)) = (num(&d[..4]), num(&d[5..7]), num(&d[8..])) else {
        return false;
    };
    if !(1..=12).contains(&m) || day < 1 {
        return false;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let max = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= max
}

fn two_digits(s: &str, max: u32) -> bool {
    s.len() == 2
        && s.bytes().all(|c| c.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|n| n <= max)
}

/// A 24-hour `HH:MM`.
#[must_use]
pub fn time_ok(t: &str) -> bool {
    t.len() == 5 && t.as_bytes()[2] == b':' && two_digits(&t[..2], 23) && two_digits(&t[3..], 59)
}

/// A UTC moment, `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn utc_ok(v: &str) -> bool {
    let Some(rest) = v.strip_suffix('Z') else {
        return false;
    };
    let Some((d, t)) = rest.split_once('T') else {
        return false;
    };
    date_ok(d)
        && t.len() == 8
        && time_ok(&t[..5])
        && t.as_bytes()[5] == b':'
        && two_digits(&t[6..], 59)
}

/// A record id: a letter and three letters or digits.
#[must_use]
pub fn id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 4
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// The whole number `v` within `min..=max`, without leading zeros.
#[must_use]
pub fn whole(v: &str, min: u64, max: u64) -> Option<String> {
    if v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: u64 = v.parse().ok()?;
    (min..=max).contains(&n).then(|| n.to_string())
}

/// One line of text, not empty, at most `max` characters, with no control character.
#[must_use]
pub fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// The heading a record's prompt stands under.
pub const PROMPT_HEADING: &str = "## Prompt";
/// The heading a record's context stands under.
pub const CONTEXT_HEADING: &str = "## Context";

/// Whether text carries no line that is one of a record's own headings.
#[must_use]
pub fn no_marker(s: &str) -> bool {
    !s.lines()
        .any(|l| l == PROMPT_HEADING || l == CONTEXT_HEADING)
}

fn trim_blank(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// Weekdays in week order, as their three-letter names joined by commas.
#[must_use]
pub fn weekdays(list: &str) -> Option<String> {
    const ORDER: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let mut have = [false; 7];
    for part in list.split(',') {
        let low = trim_blank(part).to_lowercase();
        let day = match low.as_str() {
            "mon" | "monday" => 0,
            "tue" | "tues" | "tuesday" => 1,
            "wed" | "wednesday" => 2,
            "thu" | "thur" | "thurs" | "thursday" => 3,
            "fri" | "friday" => 4,
            "sat" | "saturday" => 5,
            "sun" | "sunday" => 6,
            _ => return None,
        };
        have[day] = true;
    }
    let out: Vec<&str> = ORDER
        .iter()
        .zip(have)
        .filter(|(_, h)| *h)
        .map(|(d, _)| *d)
        .collect();
    (!out.is_empty()).then(|| out.join(","))
}

/// A comma-separated list of project paths, each trimmed, none empty or longer than 512.
#[must_use]
pub fn projects(list: &str) -> Option<String> {
    let parts: Vec<&str> = list.split(',').map(trim_blank).collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || p.chars().count() > 512 || p.contains(['\r', '\n']))
    {
        return None;
    }
    Some(parts.join(","))
}

/// A time zone name such as `America/New_York`.
#[must_use]
pub fn zone_ok(z: &str) -> bool {
    let word = |w: &str| {
        let b = w.as_bytes();
        !b.is_empty()
            && (b[0].is_ascii_alphanumeric() || b[0] == b'_')
            && b[1..]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"_+-".contains(c))
    };
    z.chars().count() <= 64 && z.split('/').all(word)
}

/// The most characters of a skill's name a schedule keeps.
const SKILL_NAME_MAX: usize = 200;

/// A skill's name, as its own `SKILL.md` or the agent that has it writes it: one line.
#[must_use]
pub fn skill_ok(s: &str) -> bool {
    plain(s, SKILL_NAME_MAX)
}

/// When a cadence runs, in words; `None` for a cadence that is not one.
#[must_use]
pub fn when(
    cadence: &str,
    every: &str,
    time: &str,
    weekdays: &str,
    monthday: &str,
    date: &str,
) -> Option<String> {
    let plural = |unit: &str| {
        if every == "1" {
            format!("every 1 {unit}")
        } else {
            format!("every {every} {unit}s")
        }
    };
    Some(match cadence {
        "minutes" => plural("minute"),
        "hours" => plural("hour"),
        "daily" => format!("daily at {time}"),
        "weekly" => format!("weekly on {weekdays} at {time}"),
        "monthly" => format!("monthly on {monthday} at {time}"),
        "once" if time.is_empty() => format!("once on {date}"),
        "once" => format!("once on {date} at {time}"),
        _ => return None,
    })
}

/// A prompt record's prompt and context, read from its body: the title line, then `## Prompt`,
/// then optionally `## Context`, each followed by one blank line, whatever ends its lines have. `None` when the body has no
/// prompt heading.
#[must_use]
pub fn prompt_parts(body: &str) -> Option<(String, String)> {
    #[derive(Clone, Copy, PartialEq)]
    enum Phase {
        Title,
        AfterTitle,
        Mark,
        AfterPrompt,
        Prompt,
        AfterContext,
        Context,
    }
    let mut phase = Phase::Title;
    let (mut prompt, mut context): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for line in body.lines() {
        let mut line_phase = phase;
        loop {
            match line_phase {
                Phase::Title => phase = Phase::AfterTitle,
                Phase::AfterTitle if line.is_empty() => phase = Phase::Mark,
                Phase::AfterTitle => {
                    line_phase = Phase::Mark;
                    continue;
                }
                Phase::Mark if line == PROMPT_HEADING => phase = Phase::AfterPrompt,
                Phase::Mark => return None,
                Phase::AfterPrompt if line.is_empty() => phase = Phase::Prompt,
                Phase::AfterPrompt => {
                    line_phase = Phase::Prompt;
                    continue;
                }
                Phase::Prompt if line == CONTEXT_HEADING => phase = Phase::AfterContext,
                Phase::Prompt => {
                    phase = Phase::Prompt;
                    prompt.push(line);
                }
                Phase::AfterContext if line.is_empty() => phase = Phase::Context,
                Phase::AfterContext => {
                    line_phase = Phase::Context;
                    continue;
                }
                Phase::Context => {
                    phase = Phase::Context;
                    context.push(line);
                }
            }
            break;
        }
    }
    if matches!(phase, Phase::Title | Phase::AfterTitle | Phase::Mark) {
        return None;
    }
    Some((prompt.join("\n"), context.join("\n")))
}

/// `key: value`, or nothing for an empty value.
#[must_use]
pub fn opt_line(key: &str, value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        format!("{key}: {value}\n")
    }
}

/// `key: value` as `show` prints it: a value of several lines goes under its key.
#[must_use]
pub fn print_line(key: &str, value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else if value.contains('\n') {
        format!("{key}:\n{value}\n")
    } else {
        format!("{key}: {value}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_checked_as_records_keep_them() {
        assert!(date_ok("2028-02-29") && !date_ok("2027-02-29") && !date_ok("2026-13-01"));
        assert!(time_ok("23:59") && !time_ok("24:00") && !time_ok("9:00"));
        assert!(utc_ok("2026-12-12T08:00:00Z") && !utc_ok("2026-12-12 08:00:00"));
        assert_eq!(whole("007", 1, 31).as_deref(), Some("7"));
        assert_eq!(whole("32", 1, 31), None);
        let tokens = "1200000000";
        assert_eq!(whole(tokens, 0, 1_000_000_000_000).as_deref(), Some(tokens));
        assert_eq!(
            weekdays(" Friday,mon , wed").as_deref(),
            Some("mon,wed,fri")
        );
        assert_eq!(weekdays("mon,,tue"), None);
        assert!(zone_ok("America/New_York") && !zone_ok("/UTC"));
        assert!(!plain("two\nlines", 200), "a name is one line");
    }

    #[test]
    fn a_prompt_record_reads_back_its_prompt_and_context() {
        let body = "# Nightly\n\n## Prompt\n\nfix the tests\nthen lint\n## Context\n\nthe repo\n";
        assert_eq!(
            prompt_parts(body),
            Some(("fix the tests\nthen lint".into(), "the repo".into()))
        );
        // As Git writes the file on Windows.
        assert_eq!(
            prompt_parts(&body.replace('\n', "\r\n")),
            prompt_parts(body)
        );
        assert_eq!(prompt_parts("# Plan only\n"), None);
    }
}

/// The Task Scheduler name of a workspace's scheduled start: `Nightshift-<folder>-<hash>`, the
/// folder's name with every run of other characters as `-`, and the first six bytes of the
/// SHA-256 of the workspace path in upper case, so the same folder always names the same task.
#[must_use]
pub fn task_name(workspace: &str) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    let folder = workspace
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let mut base = String::new();
    for c in folder.chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "project" } else { base };
    let digest = Sha256::digest(workspace.to_uppercase().as_bytes());
    let hash = digest[..6].iter().fold(String::new(), |mut h, b| {
        crate::put!(h, "{b:02x}");
        h
    });
    format!("Nightshift-{base}-{hash}")
}

#[cfg(test)]
mod task_tests {
    use super::task_name;

    #[test]
    fn a_workspace_names_one_task() {
        let a = task_name("C:\\Users\\me\\My Project!");
        assert!(a.starts_with("Nightshift-My-Project-"), "{a}");
        assert_eq!(a.len(), "Nightshift-My-Project-".len() + 12);
        assert_eq!(a, task_name("C:\\Users\\me\\My Project!"));
        assert_eq!(task_name("c:\\users\\me\\my project!")[22..], a[22..]);
        assert!(task_name("/").starts_with("Nightshift-project-"));
    }
}
