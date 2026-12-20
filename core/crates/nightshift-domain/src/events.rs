//! The runtime's append-only event logs. Each shift and each writer appends to a stream of its own,
//! one JSON object per line, so a synced folder or a second machine never has two writers on one
//! file. Every event carries a unique id; a reader merges the streams, keeps one copy of an event
//! seen twice, and flags two events that share an id but disagree.

use serde_json::{Map, Value};

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A worker acted: a tool call, a prompt, a tick.
    Activity,
    /// A turn ended at a usage limit.
    UsageLimit,
    /// A turn got a real reply after a usage limit.
    Replied,
    /// The owner's stop-work order.
    OwnerStop,
    /// The shift left its work for another reason, with items still to do.
    Paused,
    /// Start armed the shift, or resumed it.
    Started,
    /// A session or worker was found dead: a crash or an outage.
    Interrupted,
    /// A revival brought the work back.
    Revived,
    /// A worker was released because execution cannot go on.
    Blocked,
    /// A blocked worker works again.
    Unblocked,
    /// A check ran: a gate, a baseline.
    Check,
    /// An attempt: a revival, a retry.
    Attempt,
    /// A usage reading: tokens and model.
    Usage,
    /// What a host says is left of the subscription an agent draws on.
    Allowance,
    /// A command an agent ran, as its host reported it ended.
    Command,
    /// An attributed action: who did what to which revision, signed or not.
    Action,
    /// A step of an item's competition: candidates presented, a ballot, a count, a verdict.
    Competition,
    /// A step of an item's review: asked, found, returned, fixed, approved, merged.
    Review,
}

impl Kind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Activity => "activity",
            Self::UsageLimit => "usage-limit",
            Self::Replied => "replied",
            Self::OwnerStop => "owner-stop",
            Self::Paused => "paused",
            Self::Started => "started",
            Self::Interrupted => "interrupted",
            Self::Revived => "revived",
            Self::Blocked => "blocked",
            Self::Unblocked => "unblocked",
            Self::Check => "check",
            Self::Attempt => "attempt",
            Self::Usage => "usage",
            Self::Allowance => "allowance",
            Self::Command => "command",
            Self::Action => "action",
            Self::Competition => "competition",
            Self::Review => "review",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [
            Self::Activity,
            Self::UsageLimit,
            Self::Replied,
            Self::OwnerStop,
            Self::Paused,
            Self::Started,
            Self::Interrupted,
            Self::Revived,
            Self::Blocked,
            Self::Unblocked,
            Self::Check,
            Self::Attempt,
            Self::Usage,
            Self::Allowance,
            Self::Command,
            Self::Action,
            Self::Competition,
            Self::Review,
        ]
        .into_iter()
        .find(|k| k.word() == word)
    }
}

/// One event.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Unique across every stream.
    pub id: String,
    /// UNIX seconds.
    pub at: i64,
    pub kind: Kind,
    /// The worker it concerns: a session or a worker id; empty for the shift as a whole.
    pub worker: String,
    /// The item it concerns, by its label; empty for none.
    pub item: String,
    /// Why, in words a person reads.
    pub reason: String,
    /// Anything else the writer records.
    pub data: Map<String, Value>,
}

impl Event {
    /// The event as one line of its stream, without the newline.
    #[must_use]
    pub fn line(&self) -> String {
        let mut m = Map::new();
        m.insert("id".into(), self.id.clone().into());
        m.insert("at".into(), self.at.into());
        m.insert("kind".into(), self.kind.word().into());
        for (k, v) in [
            ("worker", &self.worker),
            ("item", &self.item),
            ("reason", &self.reason),
        ] {
            if !v.is_empty() {
                m.insert(k.into(), v.clone().into());
            }
        }
        if !self.data.is_empty() {
            m.insert("data".into(), Value::Object(self.data.clone()));
        }
        Value::Object(m).to_string()
    }

    /// One line of a stream; `None` for a line that is not an event.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(line).ok()?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let id = text("id");
        if id.is_empty() {
            return None;
        }
        Some(Self {
            id,
            at: v.get("at")?.as_i64()?,
            kind: Kind::parse(v.get("kind")?.as_str()?)?,
            worker: text("worker"),
            item: text("item"),
            reason: text("reason"),
            data: v
                .get("data")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
        })
    }
}

/// Every stream of a shift, merged.
#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    /// Each event once, oldest first, ties by id.
    pub events: Vec<Event>,
    /// Ids two streams recorded with different payloads; the first copy read is kept.
    pub conflicts: Vec<String>,
    /// Lines that are not events, as `stream:line`.
    pub unreadable: Vec<String>,
}

/// Merge the streams `(name, text)`: an event seen twice is kept once, and an id whose copies
/// disagree is flagged.
#[must_use]
pub fn merge(streams: &[(String, String)]) -> Merged {
    let mut out = Merged::default();
    let mut seen: std::collections::BTreeMap<String, Event> = std::collections::BTreeMap::new();
    for (name, text) in streams {
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let Some(event) = Event::parse(line) else {
                out.unreadable.push(format!("{name}:{}", n + 1));
                continue;
            };
            match seen.get(&event.id) {
                Some(first) if *first == event => {}
                Some(_) => {
                    if !out.conflicts.contains(&event.id) {
                        out.conflicts.push(event.id.clone());
                    }
                }
                None => {
                    seen.insert(event.id.clone(), event);
                }
            }
        }
    }
    out.events = seen.into_values().collect();
    out.events
        .sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    out
}

/// A stream's file name for `writer`: letters, digits, `_` and `-` kept, anything else `-`.
#[must_use]
pub fn stream_name(writer: &str) -> String {
    let name: String = writer
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    format!("{}.jsonl", if name.is_empty() { "shift" } else { name })
}

#[cfg(test)]
mod tests {
    use super::{merge, stream_name, Event, Kind};

    fn event(id: &str, at: i64, reason: &str) -> Event {
        Event {
            id: id.into(),
            at,
            kind: Kind::UsageLimit,
            worker: "s1".into(),
            item: "1".into(),
            reason: reason.into(),
            data: serde_json::Map::new(),
        }
    }

    #[test]
    fn an_event_reads_back_as_written() {
        let e = event("a", 5, "limit");
        assert_eq!(Event::parse(&e.line()), Some(e));
        assert_eq!(Event::parse("{\"at\":1,\"kind\":\"usage\"}"), None);
        assert_eq!(Event::parse("not json"), None);
    }

    #[test]
    fn merging_keeps_one_copy_and_flags_disagreement() {
        let (a, b) = (event("a", 5, "limit"), event("b", 3, "x"));
        let other = event("a", 5, "another reason");
        let streams = vec![
            (
                "one".to_owned(),
                format!("{}\n{}\nbroken\n", a.line(), b.line()),
            ),
            (
                "two".to_owned(),
                format!("{}\n{}\n", a.line(), other.line()),
            ),
        ];
        let m = merge(&streams);
        assert_eq!(m.events, vec![b, a]);
        assert_eq!(m.conflicts, ["a"]);
        assert_eq!(m.unreadable, ["one:3"]);
    }

    #[test]
    fn a_writer_names_a_safe_stream() {
        assert_eq!(stream_name("session 67e9/../x"), "session-67e9----x.jsonl");
        assert_eq!(stream_name(""), "shift.jsonl");
    }
}
