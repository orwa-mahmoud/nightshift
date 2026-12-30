//! Schedules as the app runs them while it is open: a schedule record read into what the timer
//! needs, the records of its starts, and when it is next due. Wall-clock times are a zone's, so the cadence
//! logic works through a [`Zone`] the caller supplies.

use std::sync::LazyLock;

use regex::Regex;

use crate::calendar::{civil_from_days, days_from_civil, month_days, utc_epoch};
use crate::line_ends::without_mark;
use crate::schedule::{weekdays, CONTEXT_HEADING, PROMPT_HEADING};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
/// How a run that a closed app missed ended.
const MISSED: &str = "missed";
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
    /// Start once for the times that were missed, instead of recording them missed.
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
    /// Reading alone, by an agent that is given none of the person's instruction files, skills and
    /// memories: it reviews them as text.
    Reviewer,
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

/// A record's front matter, and its prompt and context, each under its own heading. Any other heading
/// is part of the text it stands in.
#[must_use]
pub fn read_record(text: &str) -> (Fields, Fields) {
    let text = without_mark(text).replace("\r\n", "\n");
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
        let own = [PROMPT_HEADING, CONTEXT_HEADING].contains(&line.trim_end());
        if let Some(h) = line.strip_prefix("## ").filter(|_| own) {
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

fn bad(field: &str, value: &str) -> Invalid {
    Invalid {
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

/// The front matter of a record, asked field by field. A field written twice says what its last line
/// says, and an empty one is not there.
struct Header(Fields);

impl Header {
    fn get(&self, field: &str) -> Option<String> {
        self.0
            .iter()
            .rev()
            .find(|(name, _)| name == field)
            .map(|(_, value)| value.clone())
            .filter(|value| !value.is_empty())
    }

    fn required(&self, field: &str) -> Result<String, Invalid> {
        self.get(field).ok_or_else(|| bad(field, ""))
    }

    /// A field that has to say one of `words`, as it is written.
    fn required_of(&self, field: &str, words: &[&str]) -> Result<String, Invalid> {
        let value = self.required(field)?;
        if words.contains(&value.as_str()) {
            Ok(value)
        } else {
            Err(bad(field, &value))
        }
    }

    /// One of the `words` a field may say, however it is capitalized; none when it is not there. A
    /// word nobody knows is never taken for the default: a schedule meant to rest would start.
    fn one_of(&self, field: &str, words: &[&str]) -> Result<Option<String>, Invalid> {
        let Some(value) = self.get(field) else {
            return Ok(None);
        };
        let word = value.to_lowercase();
        if words.contains(&word.as_str()) {
            Ok(Some(word))
        } else {
            Err(bad(field, &value))
        }
    }

    /// A whole number from 1 on.
    fn number(&self, field: &str) -> Result<Option<i64>, Invalid> {
        let Some(value) = self.get(field) else {
            return Ok(None);
        };
        match value.parse::<i64>() {
            Ok(n) if n >= 1 && n.to_string() == value => Ok(Some(n)),
            _ => Err(bad(field, &value)),
        }
    }

    fn matching(&self, field: &str, pattern: &Regex) -> Result<Option<String>, Invalid> {
        match self.get(field) {
            Some(value) if !pattern.is_match(&value) => Err(bad(field, &value)),
            other => Ok(other),
        }
    }

    /// The words of a field that lists several, between commas.
    fn list(&self, field: &str) -> Vec<String> {
        listed(&self.get(field).unwrap_or_default())
    }

    /// The days a weekly schedule runs on, as the record keeps them.
    fn weekdays(&self) -> Result<Vec<String>, Invalid> {
        self.get("weekdays").map_or(Ok(Vec::new()), |said| {
            weekdays(&said)
                .map(|days| listed(&days))
                .ok_or_else(|| bad("weekdays", &said))
        })
    }
}

fn listed(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The fields a schedule of this cadence cannot do without.
fn needed_by(cadence: Cadence) -> &'static [&'static str] {
    match cadence {
        Cadence::Minutes | Cadence::Hours => &["every"],
        Cadence::Daily => &["time"],
        Cadence::Weekly => &["time", "weekdays"],
        Cadence::Monthly => &["time", "monthday"],
        Cadence::Once => &["date"],
    }
}

/// A schedule record.
///
/// # Errors
/// A field the timer cannot act on, by name.
pub fn parse(text: &str, file: &str, project_path: Option<&str>) -> Result<Schedule, Invalid> {
    let (header, sections) = read_record(text);
    let header = Header(header);
    let section = |name: &str| {
        sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let cadence_word = header.required("cadence")?;
    let cadence = Cadence::from_word(&cadence_word).ok_or_else(|| bad("cadence", &cadence_word))?;
    let created = header.required("created")?;
    let created_at = parse_stamp(&created).ok_or_else(|| bad("created", &created))?;
    let kind = header.required_of("kind", &["prompt", KIND_PLAN, KIND_CLEAN])?;
    let scope = header.required_of("scope", &["project", "person"])?;
    for field in needed_by(cadence) {
        header.required(field)?;
    }
    Ok(Schedule {
        id: header.required("id")?,
        name: header.required("name")?,
        active: header.one_of("status", &["active", "paused"])?.as_deref() != Some("paused"),
        every: header.number("every")?,
        time: header.matching("time", &TIME)?,
        weekdays: header.weekdays()?,
        monthday: header.number("monthday")?,
        date: header.matching("date", &DATE)?,
        timezone: header.get("timezone"),
        prompt: section("prompt"),
        plan: header.get("plan"),
        skill: header.get("skill"),
        context: section("context"),
        host: header.get("host"),
        model: header.get("model"),
        effort: header.get("effort"),
        access: header.get("access"),
        queue: header.one_of("overlap", &["skip", "queue"])?.as_deref() == Some("queue"),
        run_missed: header.one_of("missed", &["run", "skip"])?.as_deref() != Some("skip"),
        limit_minutes: header.number("limit")?,
        until: header.matching("until", &DATE)?,
        projects: header.list("projects"),
        project_path: project_path.map(str::to_owned),
        file: file.to_owned(),
        cadence,
        kind,
        scope,
        created_at,
        clean: header.get("clean"),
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
    /// Whether nothing says yet how this start ended. One recorded with its outcome ended when it
    /// was recorded.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.ended.is_none() && self.outcome.is_none()
    }

    /// The last due time this start answers for. One that was missed stands for each due time from
    /// its start through its end.
    fn answers_through(&self) -> Option<i64> {
        let missed = self.outcome.as_deref() == Some(MISSED);
        let end = self.ended.as_ref().filter(|_| missed);
        utc_epoch(end.unwrap_or(&self.started))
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

/// The last second of a pause that ends with the day `until`, on the zone's clock.
fn pause_end(until: &str, zone: &dyn Zone) -> Option<i64> {
    let mut parts = until.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let last_minute = zone.instant(Wall {
        year,
        month,
        day,
        hour: 23,
        minute: 59,
    });
    Some(last_minute + MINUTE - 1)
}

/// Whether a pause holds at `at`: one until a day, through the end of that day on the schedule's
/// clock; any other, until the schedule is resumed.
#[must_use]
pub fn paused_at(s: &Schedule, at: i64, zone: &dyn Zone) -> bool {
    match &s.until {
        Some(until) => pause_end(until, zone).is_none_or(|end| at <= end),
        None => !s.active,
    }
}

/// The first time after `after` the schedule is due and no pause holds; `None` when there is none.
#[must_use]
pub fn next_start(s: &Schedule, after: i64, zone: &dyn Zone) -> Option<i64> {
    let from = match &s.until {
        Some(until) => after.max(pause_end(until, zone)?),
        None if s.active => after,
        None => return None,
    };
    next_due(s, from, zone)
}

/// The first and the last due time that was missed by `now`; `None` when none was. They
/// count from the last one a start in `starts` answers for, or from when the schedule was `changed`,
/// the later of the two: what it said before asks for nothing any more.
#[must_use]
pub fn missed(
    s: &Schedule,
    starts: &[Start],
    changed: Option<i64>,
    now: i64,
    zone: &dyn Zone,
) -> Option<(i64, i64)> {
    let answered = starts.iter().filter_map(Start::answers_through).max();
    let from = s.created_at.max(answered.max(changed).unwrap_or(0));
    let mut due = due_between(s, from, now, zone).filter(|at| !paused_at(s, *at, zone));
    let first = due.next()?;
    Some((first, due.last().unwrap_or(first)))
}

/// The due times from `from` through `to`, oldest first.
fn due_between<'a>(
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
    use super::{
        due_between, missed, next_due, next_start, parse, parse_stamp, parse_start, paused_at,
        Wall, Zone,
    };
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
    fn a_prompt_keeps_the_headings_written_in_it() {
        let text = record("cadence: hours\nevery: 1").replace(
            "Check.\n",
            "## Goal\n\nCheck.\n\n## Rules\n\nChange nothing.\n\n## Context\n\n## Folders\n\nsrc\n",
        );
        // The second as Windows PowerShell saves it.
        for text in [text.clone(), format!("\u{feff}{text}")] {
            let s = parse(&text, "f.md", None).unwrap();
            assert_eq!(
                s.prompt.as_deref(),
                Some("## Goal\n\nCheck.\n\n## Rules\n\nChange nothing.")
            );
            assert_eq!(s.context.as_deref(), Some("## Folders\n\nsrc"));
        }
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
    }

    #[test]
    fn a_schedule_edited_by_hand_rests_when_it_says_so_and_runs_on_the_day_it_names() {
        let read = |extra: &str| parse(&record(extra), "f.md", None);
        let daily = "cadence: daily\ntime: 07:30";
        assert!(!read(&format!("{daily}\nstatus: Paused")).unwrap().active);
        for (extra, field) in [
            ("status: off", "status"),
            ("overlap: wait", "overlap"),
            ("missed: never", "missed"),
        ] {
            let refused = read(&format!("{daily}\n{extra}")).unwrap_err();
            assert_eq!(refused.field, field);
        }
        // Nothing said would mean every minute.
        assert_eq!(read("cadence: minutes").unwrap_err().field, "every");
        let weekly = "cadence: weekly\ntime: 07:30\nweekdays:";
        assert_eq!(
            read(&format!("{weekly} Monday, Thursday"))
                .unwrap()
                .weekdays,
            ["mon", "thu"]
        );
        assert_eq!(
            read(&format!("{weekly} someday")).unwrap_err().field,
            "weekdays"
        );
    }

    #[test]
    fn a_schedule_paused_until_a_day_starts_again_the_day_after() {
        let zone = Fixed(240);
        let at = |stamp: &str| parse_stamp(&format!("{stamp} (UTC+04:00)")).unwrap();
        let paused = "cadence: daily\ntime: 07:30\nstatus: paused";
        // As `ns schedule pause --until` writes it.
        let until = parse(
            &record(&format!("{paused}\nuntil: 2026-12-05")),
            "f.md",
            None,
        )
        .unwrap();
        assert!(paused_at(&until, at("2026-12-05 23:59"), &zone));
        assert!(!paused_at(&until, at("2026-12-06 00:00"), &zone));
        assert_eq!(
            next_start(&until, at("2026-12-02 09:00"), &zone),
            Some(at("2026-12-06 07:30"))
        );
        let resumed_by_hand = parse(&record(paused), "f.md", None).unwrap();
        assert_eq!(
            next_start(&resumed_by_hand, at("2026-12-02 09:00"), &zone),
            None
        );
    }

    #[test]
    fn a_missed_time_is_counted_once_and_never_from_before_the_schedule_changed() {
        let zone = Fixed(0);
        let at = |stamp: &str| parse_stamp(&format!("{stamp} (UTC+00:00)")).unwrap();
        let s = parse(&record("cadence: daily\ntime: 02:00"), "f.md", None).unwrap();
        let run = |rest: &str| {
            let text = format!("---\nid: r1\nstarted: 2026-12-02T02:00:00Z\n{rest}---\n");
            parse_start(&text, &["done", "missed"]).expect("a start")
        };
        let now = at("2026-12-06 12:00");
        let through = |first: &str| Some((at(first), at("2026-12-06 02:00")));

        let done = run("ended: 2026-12-04T02:30:00Z\noutcome: done\n");
        assert_eq!(
            missed(&s, &[done], None, now, &zone),
            through("2026-12-03 02:00")
        );
        let closed = run("ended: 2026-12-05T02:00:00Z\noutcome: missed\n");
        assert_eq!(
            missed(&s, &[closed], None, now, &zone),
            through("2026-12-06 02:00")
        );
        // Resumed, or given another time, after the last time it was due.
        let changed = Some(at("2026-12-06 09:00"));
        assert_eq!(missed(&s, &[], changed, now, &zone), None);
    }

    #[test]
    fn a_start_is_open_until_its_record_tells_its_end() {
        let open = |fields: &str| {
            let record = format!(
                "---\nid: r1\nschedule: ab12\nstarted: 2026-12-12T00:05:00Z\n{fields}---\n"
            );
            super::parse_start(&record, &["done", "failed", "skipped"])
                .expect("a start")
                .is_open()
        };
        for at_work in ["session: s1\n", "shift: night\n"] {
            assert!(open(at_work), "{at_work}");
        }
        for settled in [
            "outcome: done\n",
            "outcome: failed\n",
            "outcome: skipped\n",
            "session: s1\nended: 2026-12-12T00:06:00Z\noutcome: done\n",
        ] {
            assert!(!open(settled), "{settled}");
        }
    }
}
