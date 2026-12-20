//! Schedules as the app runs them while it is open: a schedule record read into what the timer
//! needs, the records of its starts, and when it is next due. Wall-clock times are a zone's, so the cadence
//! logic works through a [`Zone`] the caller supplies.

use std::sync::LazyLock;

use regex::Regex;

use crate::calendar::{civil_from_days, days_from_civil, month_days};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
/// How far ahead to look for the next due day before deciding there is none.
const SEARCH_DAYS: i64 = 400;
/// The weekday names a weekly schedule lists, Sunday first.
pub const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

static TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([01][0-9]|2[0-3]):([0-5][0-9])$").expect("compiles"));
static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("compiles"));
/// `2026-12-06 06:30 (UTC+04:00)`, the plugin's local stamp; a log's carries its seconds.
static STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2}) ([0-9]{2}):([0-9]{2})(?::([0-9]{2}))? \(UTC([+-])([0-9]{2}):([0-9]{2})\)$").expect("compiles")
});
static RECORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^---\n((?s:.*?))\n---\n?((?s:.*))$").expect("compiles"));

/// A time on a wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wall {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}

/// A time zone's clock.
pub trait Zone {
    /// The wall clock at an instant, in epoch seconds.
    fn wall(&self, epoch: i64) -> Wall;
    /// The instant a wall-clock time happens. A time the clocks skip happens as far past it as the
    /// clocks jumped; a time that happens twice is the earlier.
    fn instant(&self, wall: Wall) -> i64;
}

/// How often a schedule is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Minutes,
    Hours,
    Daily,
    Weekly,
    Monthly,
    Once,
}

impl Cadence {
    fn from_word(w: &str) -> Option<Self> {
        Some(match w {
            "minutes" => Self::Minutes,
            "hours" => Self::Hours,
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            "once" => Self::Once,
            _ => return None,
        })
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Once => "once",
        }
    }
}

/// A schedule as its record holds it: the fields the app's timer acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    /// `project` or `person`.
    pub scope: String,
    /// The project a project schedule belongs to.
    pub project_path: Option<String>,
    pub name: String,
    pub active: bool,
    pub cadence: Cadence,
    pub every: Option<i64>,
    /// `HH:MM`, the person's local time unless `timezone` names a zone.
    pub time: Option<String>,
    pub weekdays: Vec<String>,
    pub monthday: Option<i64>,
    pub date: Option<String>,
    pub timezone: Option<String>,
    /// `prompt` or `plan`.
    pub kind: String,
    pub prompt: Option<String>,
    pub plan: Option<String>,
    pub skill: Option<String>,
    pub context: Option<String>,
    pub host: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The access the agent works with: `full` lifts its sandbox; anything else keeps it to the
    /// project.
    pub access: Option<String>,
    /// Queue a start that comes due while a prompt still works, instead of skipping it.
    pub queue: bool,
    /// Start once for the times a closed app missed, instead of recording them missed.
    pub run_missed: bool,
    pub limit_minutes: Option<i64>,
    /// Paused until this day, inclusive.
    pub until: Option<String>,
    pub projects: Vec<String>,
    /// When it was made, in epoch seconds.
    pub created_at: i64,
    pub file: String,
    /// For a cleanup schedule: `apply` removes what Cleaner finds, `preview` records it.
    pub clean: Option<String>,
}

/// The kind of a schedule that starts a plan's shift.
pub const KIND_PLAN: &str = "plan";
/// The kind of a schedule that runs Cleaner on its project, with no agent.
pub const KIND_CLEAN: &str = "clean";

/// What an agent may reach while it works with no one to ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// The project and its git history: it edits, tests and commits there, and what reaches
    /// past it, the network included, is refused.
    Project,
    /// Anything the person's account can: the agent's sandbox is lifted.
    Full,
}

impl Access {
    /// The access a schedule's `access` names: `full`, else the project.
    #[must_use]
    pub fn of(word: Option<&str>) -> Self {
        if word == Some("full") {
            Self::Full
        } else {
            Self::Project
        }
    }
}

impl Schedule {
    /// Whether the schedule starts a plan's shift rather than a prompt's conversation.
    #[must_use]
    pub fn starts_plan(&self) -> bool {
        self.kind == KIND_PLAN
    }
}

/// A record's `key: value` lines, or its sections by lowercase heading, in order.
pub type Fields = Vec<(String, String)>;

/// A record's front matter and its `## Section` bodies.
#[must_use]
pub fn read_record(text: &str) -> (Fields, Fields) {
    let text = text.replace("\r\n", "\n");
    let Some(c) = RECORD.captures(&text) else {
        return (Vec::new(), Vec::new());
    };
    let header = c[1]
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            (!k.is_empty()).then(|| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    for line in c[2].split('\n') {
        if let Some(h) = line.strip_prefix("## ").filter(|h| !h.is_empty()) {
            if let Some((name, lines)) = current.take() {
                sections.push((name, lines.join("\n").trim().to_owned()));
            }
            current = Some((h.trim().to_lowercase(), Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((name, lines)) = current {
        sections.push((name, lines.join("\n").trim().to_owned()));
    }
    (header, sections)
}

/// The instant of a local stamp, `2026-12-06 06:30 (UTC+04:00)`.
#[must_use]
pub fn parse_stamp(value: &str) -> Option<i64> {
    let c = STAMP.captures(value)?;
    let n = |i: usize| c[i].parse::<i64>().ok();
    let (y, mo, d) = (n(1)?, n(2)?, n(3)?);
    if !(1..=12).contains(&mo) || !(1..=month_days(y, mo)).contains(&d) {
        return None;
    }
    let seconds = c.get(6).map_or(Some(0), |s| s.as_str().parse().ok())?;
    let offset = if &c[7] == "-" { -1 } else { 1 } * (n(8)? * 60 + n(9)?);
    Some(
        days_from_civil(y, mo, d) * 86_400 + n(4)? * HOUR + n(5)? * MINUTE + seconds
            - offset * MINUTE,
    )
}

/// A schedule record the app cannot act on: the field and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    pub field: String,
    pub value: String,
}

impl Invalid {
    /// In words a person reads.
    #[must_use]
    pub fn reason(&self, file: &str) -> String {
        format!(
            "the schedule {file} has a {} the app cannot read: {:?}",
            self.field, self.value
        )
    }
}

/// A schedule record.
///
/// # Errors
/// A field the timer cannot act on, by name.
pub fn parse(text: &str, file: &str, project_path: Option<&str>) -> Result<Schedule, Invalid> {
    let (header, sections) = read_record(text);
    let get = |k: &str| {
        header
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let bad = |field: &str, value: &str| Invalid {
        field: field.to_owned(),
        value: value.to_owned(),
    };
    let required = |k: &str| get(k).ok_or_else(|| bad(k, ""));
    let section = |k: &str| {
        sections
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    let cadence_word = required("cadence")?;
    let cadence = Cadence::from_word(&cadence_word).ok_or_else(|| bad("cadence", &cadence_word))?;
    let number = |k: &str| -> Result<Option<i64>, Invalid> {
        let Some(v) = get(k) else { return Ok(None) };
        match v.parse::<i64>() {
            Ok(n) if n >= 1 && n.to_string() == v => Ok(Some(n)),
            _ => Err(bad(k, &v)),
        }
    };
    let checked = |k: &str, pattern: &Regex| -> Result<Option<String>, Invalid> {
        match get(k) {
            Some(v) if !pattern.is_match(&v) => Err(bad(k, &v)),
            other => Ok(other),
        }
    };
    let created_text = required("created")?;
    let created_at = parse_stamp(&created_text).ok_or_else(|| bad("created", &created_text))?;
    let kind = required("kind")?;
    if kind != "prompt" && kind != KIND_PLAN && kind != KIND_CLEAN {
        return Err(bad("kind", &kind));
    }
    let scope = required("scope")?;
    if scope != "project" && scope != "person" {
        return Err(bad("scope", &scope));
    }
    let list = |k: &str| -> Vec<String> {
        get(k)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .map(str::to_owned)
            .collect()
    };
    Ok(Schedule {
        id: required("id")?,
        name: required("name")?,
        active: get("status").as_deref() != Some("paused"),
        every: number("every")?,
        time: checked("time", &TIME)?,
        weekdays: list("weekdays")
            .into_iter()
            .map(|d| d.to_lowercase())
            .collect(),
        monthday: number("monthday")?,
        date: checked("date", &DATE)?,
        timezone: get("timezone"),
        prompt: section("prompt"),
        plan: get("plan"),
        skill: get("skill"),
        context: section("context"),
        host: get("host"),
        model: get("model"),
        effort: get("effort"),
        access: get("access"),
        queue: get("overlap").as_deref() == Some("queue"),
        run_missed: get("missed").as_deref() != Some("skip"),
        limit_minutes: number("limit")?,
        until: checked("until", &DATE)?,
        projects: list("projects"),
        project_path: project_path.map(str::to_owned),
        file: file.to_owned(),
        cadence,
        kind,
        scope,
        created_at,
        clean: get("clean").filter(|c| !c.is_empty()),
    })
}

/// The record of one start of a schedule: `session` names the conversation a prompt's start began,
/// `shift` the shift a plan's did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub id: String,
    pub started: String,
    pub ended: Option<String>,
    pub outcome: Option<String>,
    pub tokens: Option<u64>,
    pub session: Option<String>,
    pub shift: Option<String>,
}

impl Start {
    /// Whether the app stopped before it could say how this start ended. One recorded with its
    /// outcome ended when it was recorded, and a plan's shift goes on without the app.
    #[must_use]
    pub fn left_open(&self) -> bool {
        self.ended.is_none() && self.outcome.is_none() && self.shift.is_none()
    }
}

/// The record of a start; `None` for one that does not say when. `outcomes` are the words one may
/// end in.
#[must_use]
pub fn parse_start(text: &str, outcomes: &[&str]) -> Option<Start> {
    let (header, _) = read_record(text);
    let get = |k: &str| {
        header
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    Some(Start {
        id: get("id").unwrap_or_default(),
        started: get("started")?,
        ended: get("ended"),
        outcome: get("outcome").filter(|o| outcomes.contains(&o.as_str())),
        tokens: get("tokens").and_then(|t| {
            t.trim()
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|d| d.parse().ok())
        }),
        session: get("session"),
        shift: get("shift"),
    })
}

fn hour_minute(time: Option<&str>) -> (i64, i64) {
    let t = time.unwrap_or("00:00");
    (
        t.get(0..2).and_then(|h| h.parse().ok()).unwrap_or(0),
        t.get(3..5).and_then(|m| m.parse().ok()).unwrap_or(0),
    )
}

/// The first time after `after` the schedule is due, or `None` when it never is again. A monthly
/// schedule on a day a month lacks runs on that month's last day; an interval counts from when
/// the schedule was made.
#[must_use]
pub fn next_due(s: &Schedule, after: i64, zone: &dyn Zone) -> Option<i64> {
    if matches!(s.cadence, Cadence::Minutes | Cadence::Hours) {
        let step = s.every.unwrap_or(1)
            * if s.cadence == Cadence::Minutes {
                MINUTE
            } else {
                HOUR
            };
        let steps = ((after - s.created_at).div_euclid(step) + 1).max(1);
        return Some(s.created_at + steps * step);
    }
    let (hour, minute) = hour_minute(s.time.as_deref());
    if s.cadence == Cadence::Once {
        let mut parts = s.date.as_deref()?.split('-').map(|p| p.parse::<i64>().ok());
        let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
        let due = zone.instant(Wall {
            year,
            month,
            day,
            hour,
            minute,
        });
        return (due > after).then_some(due);
    }
    let start = zone.wall(after);
    let first = days_from_civil(start.year, start.month, start.day);
    for days in first..=first + SEARCH_DAYS {
        let (year, month, day) = civil_from_days(days);
        let weekday = WEEKDAYS[usize::try_from((days + 4).rem_euclid(7)).unwrap_or(0)];
        let matches = match s.cadence {
            Cadence::Weekly => s.weekdays.iter().any(|w| w == weekday),
            Cadence::Monthly => day == s.monthday.unwrap_or(1).min(month_days(year, month)),
            _ => true,
        };
        if matches {
            let due = zone.instant(Wall {
                year,
                month,
                day,
                hour,
                minute,
            });
            if due > after {
                return Some(due);
            }
        }
    }
    None
}

/// Whether a pause holds at `at`: a paused schedule, or one paused until a day, through the end of
/// that day on its clock.
#[must_use]
pub fn paused_at(s: &Schedule, at: i64, zone: &dyn Zone) -> bool {
    if !s.active {
        return true;
    }
    let Some(until) = &s.until else {
        return false;
    };
    let w = zone.wall(at);
    format!("{:04}-{:02}-{:02}", w.year, w.month, w.day) <= *until
}

/// The due times from `from` through `to`, oldest first: what a closed app missed.
pub fn due_between<'a>(
    s: &'a Schedule,
    from: i64,
    to: i64,
    zone: &'a dyn Zone,
) -> impl Iterator<Item = i64> + 'a {
    std::iter::successors(next_due(s, from, zone), move |&due| next_due(s, due, zone))
        .take_while(move |&due| due <= to)
}

#[cfg(test)]
mod tests {
    use super::{due_between, next_due, parse, parse_stamp, paused_at, Wall, Zone};
    use crate::calendar::{civil_from_days, days_from_civil};

    /// A zone with a fixed offset, in minutes.
    struct Fixed(i64);

    impl Zone for Fixed {
        fn wall(&self, epoch: i64) -> Wall {
            let local = epoch + self.0 * 60;
            let (year, month, day) = civil_from_days(local.div_euclid(86_400));
            let secs = local.rem_euclid(86_400);
            Wall {
                year,
                month,
                day,
                hour: secs / 3600,
                minute: (secs % 3600) / 60,
            }
        }
        fn instant(&self, w: Wall) -> i64 {
            days_from_civil(w.year, w.month, w.day) * 86_400 + w.hour * 3600 + w.minute * 60
                - self.0 * 60
        }
    }

    fn record(extra: &str) -> String {
        format!("---\nid: ab12\nscope: person\nname: Morning\nkind: prompt\ncreated: 2026-12-01 07:00 (UTC+04:00)\n{extra}\n---\n## Prompt\n\nCheck.\n")
    }

    #[test]
    fn every_time_a_closed_app_missed_is_counted_however_many_there_are() {
        let s = parse(&record("cadence: minutes\nevery: 1"), "f.md", None).unwrap();
        let zone = Fixed(240);
        let from = parse_stamp("2026-12-02 07:00 (UTC+04:00)").unwrap();
        let to = from + 2 * 86_400;
        let missed: Vec<i64> = due_between(&s, from, to, &zone).collect();
        assert_eq!(missed.len(), 2 * 24 * 60);
        assert!(missed.windows(2).all(|w| w[1] - w[0] == 60));
        assert!(missed.iter().all(|t| *t > from && *t <= to));
    }

    #[test]
    fn a_weekly_schedule_is_due_on_its_next_listed_day() {
        let s = parse(
            &record("cadence: weekly\ntime: 07:30\nweekdays: mon, thu"),
            "f.md",
            None,
        )
        .unwrap();
        assert_eq!(s.prompt.as_deref(), Some("Check."));
        let zone = Fixed(240);
        // 2026-12-01 is a Tuesday; the next Monday or Thursday at 07:30 is Thursday the 3rd.
        let after = parse_stamp("2026-12-01 08:00 (UTC+04:00)").unwrap();
        assert_eq!(
            next_due(&s, after, &zone),
            parse_stamp("2026-12-03 07:30 (UTC+04:00)")
        );
    }

    #[test]
    fn a_monthly_day_a_month_lacks_runs_on_its_last_day_and_intervals_count_from_creation() {
        let s = parse(
            &record("cadence: monthly\ntime: 06:00\nmonthday: 31"),
            "f.md",
            None,
        )
        .unwrap();
        let after = parse_stamp("2027-02-01 00:00 (UTC+00:00)").unwrap();
        assert_eq!(
            next_due(&s, after, &Fixed(0)),
            parse_stamp("2027-02-28 06:00 (UTC+00:00)")
        );
        let every = parse(&record("cadence: hours\nevery: 2"), "f.md", None).unwrap();
        let created = every.created_at;
        assert_eq!(
            next_due(&every, created + 1, &Fixed(0)),
            Some(created + 7200)
        );
    }

    #[test]
    fn a_field_the_timer_cannot_act_on_is_named_and_a_pause_holds_through_its_day() {
        assert_eq!(
            parse(&record("cadence: yearly"), "f.md", None)
                .unwrap_err()
                .field,
            "cadence"
        );
        assert_eq!(
            parse(&record("cadence: daily\ntime: 7:30"), "f.md", None)
                .unwrap_err()
                .field,
            "time"
        );
        let s = parse(&record("cadence: daily\nuntil: 2026-12-05"), "f.md", None).unwrap();
        assert!(paused_at(
            &s,
            parse_stamp("2026-12-05 23:59 (UTC+04:00)").unwrap(),
            &Fixed(240)
        ));
        assert!(!paused_at(
            &s,
            parse_stamp("2026-12-06 00:00 (UTC+04:00)").unwrap(),
            &Fixed(240)
        ));
    }

    #[test]
    fn only_a_prompt_with_no_word_of_its_end_was_left_open() {
        let left_open = |fields: &str| {
            let record = format!(
                "---\nid: r1\nschedule: ab12\nstarted: 2026-12-12T00:05:00Z\n{fields}---\n"
            );
            super::parse_start(&record, &["done", "failed", "skipped"])
                .expect("a start")
                .left_open()
        };
        assert!(left_open("session: s1\n"));
        for settled in [
            "outcome: done\n",
            "outcome: failed\n",
            "outcome: skipped\n",
            "session: s1\nended: 2026-12-12T00:06:00Z\noutcome: done\n",
            "shift: night\n",
        ] {
            assert!(!left_open(settled), "{settled}");
        }
    }
}
