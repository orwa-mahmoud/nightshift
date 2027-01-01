//! What the person is told of their computer by itself: the conversations, the disk and what runs,
//! against the limits they set. Nothing is stopped or deleted for an alert.

pub mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use nightshift_domain::alerts::{Aside, Kind, Level, Rule, Subject};
use serde_json::{json, Map, Value};

use super::agent_sessions;
use super::contract::value;
use super::control_room::{ControlRoom, Running, Watched};
use super::settings;
use crate::system::{fs, write};

/// The file in the app's folder that keeps what was put aside.
const FILE: &str = "alerts-aside.json";
/// How long the sizes of the sessions are believed while no page asks for them.
const SESSIONS_FOR: i64 = 5 * 60 * 1000;
const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

/// A process by its number and the time it began.
type Process = (u32, Option<i64>);

/// Something past a limit.
struct Passed {
    subject: Subject,
    level: Level,
    after: Option<u64>,
    process: Option<Process>,
}

/// What was put aside, by kind and by what it is about.
type Put = BTreeMap<(String, String), Aside>;

fn file() -> Result<PathBuf, String> {
    settings::folder().map(|folder| folder.join(FILE))
}

fn level_key(level: Level) -> &'static str {
    let key = match level {
        Level::Notice => "notice",
        Level::Warning => "warning",
    };
    value("ALERT_LEVELS", key)
}

/// What was put aside and is not over at `at`.
fn read_aside(at: i64) -> Result<Put, String> {
    let path = file()?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Put::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let kept: Vec<Value> =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let one = |one: &Value| {
        let text = |field: &str| Some(one[field].as_str()?.to_owned());
        let level = if one["level"] == level_key(Level::Warning) {
            Level::Warning
        } else {
            Level::Notice
        };
        let aside = Aside {
            amount: one["amount"].as_u64()?,
            level,
            until: one["until"].as_i64()?,
        };
        Some(((text("kind")?, text("id")?), aside))
    };
    let kept = kept.iter().filter_map(one);
    Ok(kept.filter(|(_, aside)| aside.until > at).collect())
}

fn keep_aside(all: &Put) -> Result<(), String> {
    let all: Vec<Value> = all
        .iter()
        .map(|((kind, id), aside)| {
            json!({ "kind": kind, "id": id, "amount": aside.amount, "level": level_key(aside.level), "until": aside.until })
        })
        .collect();
    let path = file()?;
    write::replace(&path, &format!("{}\n", Value::Array(all)))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn key_of(subject: &Subject) -> (String, String) {
    (subject.kind.key().to_owned(), subject.id.clone())
}

/// The sessions of `all` not used for `days` at `at`.
fn unused(
    all: &agent_sessions::Room,
    days: u64,
    at: i64,
) -> impl Iterator<Item = &agent_sessions::Taken> {
    let since = at.saturating_sub(i64::try_from(days).unwrap_or(i64::MAX).saturating_mul(DAY));
    let is_unused = move |one: &&agent_sessions::Taken| one.used.is_some_and(|used| used < since);
    all.sessions.iter().filter(is_unused)
}

/// Everything of the sessions' room that `kind` may tell of.
fn of_sessions(kind: Kind, all: &agent_sessions::Room, days: u64, at: i64) -> Vec<Subject> {
    let subject = |id: String, agent: Option<&str>, amount, count| Subject {
        kind,
        id,
        agent: agent.map(str::to_owned),
        amount,
        count,
    };
    match kind {
        Kind::LargeConversation => {
            let one = |one: &agent_sessions::Taken| {
                let id = format!("{}/{}", one.agent, one.id);
                subject(id, Some(&one.agent), one.bytes, 1)
            };
            all.sessions.iter().map(one).collect()
        }
        Kind::UnusedConversations => {
            let mut by: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
            for one in unused(all, days, at) {
                let (bytes, count) = by.entry(&one.agent).or_default();
                *bytes += one.bytes;
                *count += 1;
            }
            let of = |(agent, (bytes, count)): (&str, (u64, usize))| {
                subject(agent.to_owned(), Some(agent), bytes, count)
            };
            by.into_iter().map(of).collect()
        }
        Kind::AllSessions => vec![subject(kind.key().to_owned(), None, all.bytes, 1)],
        Kind::LowDisk | Kind::LeftProcess | Kind::IdleAgent => Vec::new(),
    }
}

/// Everything of what runs that `kind` may tell of, with the process it begins with.
fn of_running(kind: Kind, now: &Watched, hours: u64) -> Vec<(Subject, Process)> {
    let since = i64::try_from(hours)
        .unwrap_or(i64::MAX)
        .saturating_mul(HOUR);
    let waited = |one: &&Running| {
        kind != Kind::IdleAgent || one.idle_since.is_some_and(|idle| now.at - idle >= since)
    };
    let all = match kind {
        Kind::LeftProcess => now.left.as_slice(),
        Kind::IdleAgent => now.agents.as_slice(),
        _ => &[],
    };
    all.iter()
        .filter(waited)
        .map(|one| {
            let subject = Subject {
                kind,
                id: format!("{} {}", one.pid, one.started_at.unwrap_or_default()),
                agent: one.host.map(str::to_owned),
                amount: one.memory,
                count: 1,
            };
            (subject, (one.pid, one.started_at))
        })
        .collect()
}

/// Everything that `kind` may tell of now, with the process it begins with when it is one.
fn subjects(
    kind: Kind,
    after: u64,
    sessions: Option<&agent_sessions::Room>,
    now: &Watched,
) -> Vec<(Subject, Option<Process>)> {
    let kept = sessions.map(|all| of_sessions(kind, all, after, now.at));
    let free = now.free.filter(|_| kind == Kind::LowDisk);
    let disk = free.map(|amount| Subject {
        kind,
        id: kind.key().to_owned(),
        agent: None,
        amount,
        count: 1,
    });
    let alone = kept.into_iter().flatten().chain(disk);
    let running = of_running(kind, now, after).into_iter();
    alone
        .map(|subject| (subject, None))
        .chain(running.map(|(subject, process)| (subject, Some(process))))
        .collect()
}

/// What `rules` say of the computer now, the put aside among it.
fn passed(rules: &[(Kind, Rule)], now: &Watched) -> Result<Vec<Passed>, String> {
    let wants = |(kind, rule): &(Kind, Rule)| {
        let reads_sessions = matches!(
            kind,
            Kind::LargeConversation | Kind::UnusedConversations | Kind::AllSessions
        );
        rule.most.is_some() && reads_sessions
    };
    // Nothing of the sessions is read for alerts that are off.
    let sessions = if rules.iter().any(wants) {
        Some(agent_sessions::room(SESSIONS_FOR)?)
    } else {
        None
    };
    let mut all = Vec::new();
    for (kind, rule) in rules {
        let after = rule.after.unwrap_or_default();
        for (subject, process) in subjects(*kind, after, sessions.as_deref(), now) {
            if let Some(level) = rule.level(&subject) {
                all.push(Passed {
                    subject,
                    level,
                    after: rule.after,
                    process,
                });
            }
        }
    }
    Ok(all)
}

/// All of one kind as one line.
fn alert_json(kind: Kind, of_it: &[&Passed]) -> Value {
    let agents: BTreeSet<&String> = of_it
        .iter()
        .filter_map(|one| one.subject.agent.as_ref())
        .collect();
    let processes: Vec<Value> = of_it
        .iter()
        .filter_map(|one| one.process)
        .map(|(pid, started_at)| json!({ "pid": pid, "startedAt": started_at }))
        .collect();
    let level = of_it
        .iter()
        .map(|one| one.level)
        .max()
        .unwrap_or(Level::Notice);
    json!({
        "kind": value("ALERT_KINDS", kind.key()),
        "level": level_key(level),
        "bytes": of_it.iter().map(|one| one.subject.amount).sum::<u64>(),
        "count": of_it.iter().map(|one| one.subject.count).sum::<usize>(),
        "warned": of_it.iter().filter(|one| one.level == Level::Warning).count(),
        "agents": agents,
        "after": of_it.first().and_then(|one| one.after),
        "processes": processes,
    })
}

/// What one look found, and what of it the person put aside.
struct Found {
    at: i64,
    told: Vec<Passed>,
    aside: Vec<Passed>,
}

fn found(room: &ControlRoom) -> Result<Found, String> {
    let set = settings::read()?.settings;
    let now = room.watched();
    let put = read_aside(now.at)?;
    let is_aside = |one: &Passed| {
        put.get(&key_of(&one.subject))
            .is_some_and(|aside| aside.holds(&one.subject, one.level, now.at))
    };
    let (aside, told) = passed(&rules::of(&set), &now)?
        .into_iter()
        .partition(is_aside);
    Ok(Found {
        at: now.at,
        told,
        aside,
    })
}

/// What the person is told now, the warnings first.
///
/// # Errors
/// The settings, the projects or what was put aside cannot be read.
pub fn now(room: &ControlRoom) -> Result<Value, String> {
    let found = found(room)?;
    let mut alerts: Vec<(Level, Value)> = Kind::ALL
        .into_iter()
        .filter_map(|kind| {
            let of_it: Vec<&Passed> = found
                .told
                .iter()
                .filter(|one| one.subject.kind == kind)
                .collect();
            let level = of_it.iter().map(|one| one.level).max()?;
            Some((level, alert_json(kind, &of_it)))
        })
        .collect();
    alerts.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
    let alerts: Vec<Value> = alerts.into_iter().map(|(_, told)| told).collect();
    Ok(json!({ "alerts": alerts, "aside": found.aside.len(), "at": found.at }))
}

/// The sessions the alert `kind` is about. For one about all of them, that is none: it chooses nothing.
///
/// # Errors
/// As [`now`].
pub fn sessions(room: &ControlRoom, kind: Kind) -> Result<Value, String> {
    let found = found(room)?;
    let all = agent_sessions::room(SESSIONS_FOR)?;
    let told: Vec<&Passed> = found
        .told
        .iter()
        .filter(|one| one.subject.kind == kind)
        .collect();
    let is_told = |id: &str| told.iter().any(|one| one.subject.id == id);
    let of_it: Vec<&agent_sessions::Taken> = match kind {
        Kind::LargeConversation => {
            let is_it =
                |one: &&agent_sessions::Taken| is_told(&format!("{}/{}", one.agent, one.id));
            all.sessions.iter().filter(is_it).collect()
        }
        Kind::UnusedConversations => {
            let days = told.first().and_then(|one| one.after).unwrap_or_default();
            unused(&all, days, found.at)
                .filter(|one| is_told(&one.agent))
                .collect()
        }
        _ => Vec::new(),
    };
    let sessions = of_it
        .iter()
        .map(|one| json!({ "agent": one.agent, "id": one.id }));
    Ok(Map::from_iter([("sessions".to_owned(), sessions.collect())]).into())
}

/// Puts everything `kind` tells of aside as it stands, for `days` unless it gets clearly worse.
///
/// # Errors
/// As [`now`], or it cannot be kept.
pub fn put_aside(room: &ControlRoom, kind: Kind, days: u64) -> Result<Value, String> {
    let found = found(room)?;
    let wait = i64::try_from(days).unwrap_or(i64::MAX).saturating_mul(DAY);
    let mut all = read_aside(found.at)?;
    for one in found.told.iter().filter(|one| one.subject.kind == kind) {
        let aside = Aside {
            amount: one.subject.amount,
            level: one.level,
            until: found.at.saturating_add(wait),
        };
        all.insert(key_of(&one.subject), aside);
    }
    keep_aside(&all)?;
    now(room)
}

/// Shows everything that was put aside again.
///
/// # Errors
/// As [`put_aside`].
pub fn bring_back(room: &ControlRoom) -> Result<Value, String> {
    keep_aside(&Put::new())?;
    now(room)
}
