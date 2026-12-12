//! Schedule and run records: the checks their fields pass, how a cadence reads, and the Markdown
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
    if v.is_empty() || v.len() > 9 || !v.bytes().all(|c| c.is_ascii_digit()) {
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

/// Whether text carries no line that is one of a record's own headings.
#[must_use]
pub fn no_marker(s: &str) -> bool {
    !s.lines().any(|l| l == "## Prompt" || l == "## Context")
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

/// A skill name: a letter or digit, then up to 63 letters, digits, `_` or `-`.
#[must_use]
pub fn skill_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphanumeric()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(c))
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
/// then optionally `## Context`, each followed by one blank line. `None` when the body has no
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
    for line in body.split_terminator('\n') {
        let mut line_phase = phase;
        loop {
            match line_phase {
                Phase::Title => phase = Phase::AfterTitle,
                Phase::AfterTitle if line.is_empty() => phase = Phase::Mark,
                Phase::AfterTitle => {
                    line_phase = Phase::Mark;
                    continue;
                }
                Phase::Mark if line == "## Prompt" => phase = Phase::AfterPrompt,
                Phase::Mark => return None,
                Phase::AfterPrompt if line.is_empty() => phase = Phase::Prompt,
                Phase::AfterPrompt => {
                    line_phase = Phase::Prompt;
                    continue;
                }
                Phase::Prompt if line == "## Context" => phase = Phase::AfterContext,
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
        assert_eq!(prompt_parts("# Plan only\n"), None);
    }
}
