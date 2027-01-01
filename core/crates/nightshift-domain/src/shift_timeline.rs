//! One shift's moments in the order they happened, read from its records: the shift log, the
//! usage marks, pauses and resumes, the receipts' and ledgers' sessions, the decisions, the
//! agents' results, the morning pages and the end marker. Two files that record one fact within a
//! minute of each other give one moment, at the earliest time either names; an agent that goes on in
//! between ends twice. An agent's moments name what it is there for (to build, review or judge), and
//! an item names the items it comes after.

mod seats;
mod sources;
mod stamps;

use crate::agent_line::AgentLine;
use crate::leaving::Why;
use crate::shift_records::{items, AgentRole, ShiftItem};
use sources::{
    from_decisions, from_ended, from_in_hand, from_marks, from_mornings, from_pauses, from_resumes,
    from_sessions, from_shift_log, from_workers, TakenUp, LEAD_ID, LEAD_NUMBER,
};

pub use seats::{seats, Seat};
pub use sources::decision_counts;
pub use stamps::{format_at, instant};

/// What a moment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Start,
    ItemStarted,
    AgentJoined,
    UsageLimit,
    Revival,
    DecisionParked,
    DecisionAnswered,
    AgentEnded,
    /// The item ended stopped: it closed without being done.
    ItemStopped,
    ItemFinished,
    /// The owner marked an open item of a paused shift as already done.
    ItemClosed,
    /// The owner took that mark back.
    ItemTakenBack,
    /// An item was added to the list after the shift started.
    ItemAdded,
    /// An item's words or place on the list changed.
    ItemChanged,
    /// An item left the list for a draft or a plan.
    ItemMoved,
    /// An item was taken off the list.
    ItemRemoved,
    ClockOut,
}

impl Kind {
    /// The contract's key for the kind, `itemStarted` for one.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::ItemStarted => "itemStarted",
            Self::AgentJoined => "agentJoined",
            Self::UsageLimit => "usageLimit",
            Self::Revival => "revival",
            Self::DecisionParked => "decisionParked",
            Self::DecisionAnswered => "decisionAnswered",
            Self::AgentEnded => "agentEnded",
            Self::ItemStopped => "itemStopped",
            Self::ItemFinished => "itemFinished",
            Self::ItemClosed => "itemClosed",
            Self::ItemTakenBack => "itemTakenBack",
            Self::ItemAdded => "itemAdded",
            Self::ItemChanged => "itemChanged",
            Self::ItemMoved => "itemMoved",
            Self::ItemRemoved => "itemRemoved",
            Self::ClockOut => "clockOut",
        }
    }

    fn about_item(self) -> bool {
        matches!(
            self,
            Self::ItemStarted
                | Self::ItemFinished
                | Self::ItemStopped
                | Self::ItemClosed
                | Self::ItemTakenBack
                | Self::ItemAdded
                | Self::ItemChanged
                | Self::ItemMoved
                | Self::ItemRemoved
                | Self::AgentJoined
                | Self::AgentEnded
        )
    }

    fn about_agent(self) -> bool {
        matches!(self, Self::AgentJoined | Self::AgentEnded)
    }

    fn about_decision(self) -> bool {
        matches!(self, Self::DecisionParked | Self::DecisionAnswered)
    }

    /// A log line carries seconds and a notice's `created` line often does not, so two copies of
    /// one fact can disagree by up to a minute; a decision's file is the only copy of its fact.
    fn apart(self) -> i64 {
        if self.about_decision() || self.about_list() {
            0
        } else {
            MINUTE
        }
    }

    fn about_list(self) -> bool {
        matches!(
            self,
            Self::ItemAdded | Self::ItemChanged | Self::ItemMoved | Self::ItemRemoved
        )
    }
}

/// How far apart, in seconds, two records of one fact can be.
const MINUTE: i64 = 60;

/// The files one shift's timeline is read from; a missing file is `None`.
#[derive(Debug, Clone, Default)]
pub struct Records {
    pub shift_id: String,
    pub punch_list: Option<String>,
    pub shift_log: Option<String>,
    pub ended: Option<String>,
    pub pauses: Option<String>,
    pub resumes: Option<String>,
    pub marks: Option<String>,
    /// The label of the item the shift's own worker has in hand, while it works.
    pub in_hand: Option<String>,
    /// The session line its work on that item would have if it ended now.
    pub working: Option<String>,
    pub mornings: Vec<String>,
    /// Each decision's file name and text.
    pub decisions: Vec<(String, String)>,
    /// Each receipt's file name and text.
    pub receipts: Vec<(String, String)>,
    /// Each session ledger's file name and text.
    pub ledgers: Vec<(String, String)>,
    /// Each agent's folder name under the shift's agents, `<role>-<item>`, and its worker result.
    pub workers: Vec<(String, String)>,
}

/// One moment, at the time the records give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    pub id: String,
    pub kind: Kind,
    /// `2026-11-18T06:00:00+04:00`.
    pub at: String,
    pub item_id: Option<String>,
    pub decision_id: Option<String>,
    pub title: Option<String>,
    /// What the agent of an agent's moment is there for; `None` for every other moment.
    pub role: Option<AgentRole>,
    /// An agent's end whose worker exited with a failure status.
    pub failed: bool,
    /// Why an agent left its item before it was done, when the records say, and its own words.
    pub left: Option<Why>,
    pub said: Option<String>,
    /// Where a moved or removed item went; `None` for every other moment.
    pub went_to: Option<crate::list_note::WentTo>,
}

#[derive(Debug, Clone)]
struct Draft {
    kind: Kind,
    epoch: i64,
    offset: Option<i64>,
    item_id: Option<String>,
    decision_id: Option<String>,
    title: Option<String>,
    role: Option<AgentRole>,
    failed: bool,
    left: Option<Why>,
    said: Option<String>,
    went_to: Option<crate::list_note::WentTo>,
    /// An agent taking an item up or leaving it, as the shift log tells it: each line is one of its
    /// own, however soon after the last.
    own: bool,
}

impl Draft {
    /// Takes in what `d` says of the same fact.
    fn join(&mut self, d: Self) {
        self.epoch = self.epoch.min(d.epoch);
        self.offset = self.offset.or(d.offset);
        self.item_id = self.item_id.take().or(d.item_id);
        self.decision_id = self.decision_id.take().or(d.decision_id);
        self.title = self.title.take().or(d.title);
        self.role = self.role.or(d.role);
        self.failed |= d.failed;
        self.went_to = self.went_to.take().or(d.went_to);
    }

    fn at(kind: Kind, epoch: i64, offset: Option<i64>) -> Self {
        Self {
            kind,
            epoch,
            offset,
            item_id: None,
            decision_id: None,
            title: None,
            role: None,
            failed: false,
            left: None,
            said: None,
            went_to: None,
            own: false,
        }
    }

    fn agent(mut self, item_id: Option<String>, role: AgentRole) -> Self {
        self.item_id = item_id;
        self.role = Some(role);
        self
    }

    fn item(mut self, item: Option<&ShiftItem>) -> Self {
        self.item_id = item.map(|i| i.id.clone());
        self.title = item.map(|i| i.title.clone());
        self
    }

    /// What the moment is about: its item, and for an agent's moment also the agent's role, so
    /// a reviewer and an agent on one item are two figures; its decision; or nothing.
    fn subject(&self) -> String {
        let item = self.item_id.as_deref().unwrap_or("");
        if self.kind.about_agent() {
            self.role
                .map_or_else(|| item.to_owned(), |r| format!("{item}~{}", r.word()))
        } else if self.kind.about_item() {
            item.to_owned()
        } else if self.kind.about_decision() {
            self.decision_id.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }
}

struct Index {
    items: Vec<ShiftItem>,
}

impl Index {
    fn by_id(&self, id: &str) -> Option<&ShiftItem> {
        self.items.iter().find(|i| i.id == id)
    }

    fn by_number(&self, n: u64) -> Option<&ShiftItem> {
        self.items.iter().find(|i| i.number == n)
    }

    /// The item a token names: by its id, else by its number.
    fn named_by(&self, token: &str) -> Option<&ShiftItem> {
        if let Some(found) = LEAD_ID.find(token).and_then(|m| self.by_id(m.as_str())) {
            return Some(found);
        }
        let n = LEAD_NUMBER.captures(token)?[1].parse().ok()?;
        self.by_number(n)
    }

    /// The item a usage record's label names: by its number, else by its title.
    fn labelled(&self, label: &str) -> Option<&ShiftItem> {
        self.named_by(label)
            .or_else(|| self.items.iter().find(|i| i.title == label))
    }

    /// The item an agent's line names; one the punch list no longer holds stands as it is written.
    fn agent_item(&self, line: &AgentLine) -> String {
        self.named_by(&line.item)
            .map_or_else(|| line.item.clone(), |i| i.id.clone())
    }
}

/// The shift log's own line about the same agent that `d`, from another file, is about too.
fn own_line<'a>(kept: &'a mut [Draft], d: &Draft) -> Option<&'a mut Draft> {
    let mine = kept
        .iter_mut()
        .filter(|k| k.own && k.subject() == d.subject());
    if d.kind == Kind::AgentEnded {
        // One that has left is gone until it, or another, takes the item up again, however late
        // something else says so.
        return mine
            .filter(|k| k.epoch <= d.epoch || (k.kind == d.kind && k.epoch <= d.epoch + MINUTE))
            .max_by_key(|k| k.epoch)
            .filter(|k| k.kind == Kind::AgentEnded);
    }
    mine.filter(|k| k.kind == d.kind)
        .min_by_key(|k| (k.epoch - d.epoch).abs())
        .filter(|k| (k.epoch - d.epoch).abs() <= MINUTE)
}

/// Whether the agent took its item up again between its end, the first of `since`, and `d`, which is
/// then another end. The log's own line stands in the log's order, whatever time another file gives
/// what it tells.
fn went_on(since: &[Draft], d: &Draft) -> bool {
    d.kind == Kind::AgentEnded
        && since.iter().any(|k| {
            k.kind == Kind::AgentJoined
                && k.subject() == d.subject()
                && (k.own || since[0].epoch <= k.epoch)
                && k.epoch <= d.epoch
        })
}

/// One fact recorded in more than one file becomes one draft, at the earliest time.
fn collapse(drafts: Vec<Draft>) -> Vec<Draft> {
    let mut kept: Vec<Draft> = Vec::new();
    for d in drafts {
        // The shift log's own lines about an agent each stand; what other files say of it joins the
        // nearest of them.
        if d.own {
            kept.push(d);
            continue;
        }
        if d.kind.about_agent() {
            if let Some(own) = own_line(&mut kept, &d) {
                own.epoch = own.epoch.min(d.epoch);
                own.failed |= d.failed && own.left.is_none();
                continue;
            }
        }
        let nearest = kept
            .iter()
            .enumerate()
            .filter(|(_, k)| !k.own && k.kind == d.kind && k.subject() == d.subject())
            .filter(|(at, _)| !went_on(&kept[*at..], &d))
            .map(|(at, k)| (at, (k.epoch - d.epoch).abs()))
            .min_by_key(|(_, apart)| *apart)
            .filter(|(_, apart)| *apart <= d.kind.apart());
        match nearest {
            Some((at, _)) => kept[at].join(d),
            None => kept.push(d),
        }
    }
    kept
}

fn event_id(d: &Draft, kind_word: &str) -> String {
    format!("{kind_word}:{}:{}", d.subject(), d.epoch)
}

/// The shift's moments in the order they happened; `kind_word` names each kind as the contract
/// does.
#[must_use]
pub fn build(records: &Records, kind_word: impl Fn(Kind) -> String) -> Vec<Moment> {
    let idx = Index {
        items: items(records.punch_list.as_deref()),
    };
    let taken = TakenUp::of(records, &idx);
    let mut drafts = Vec::new();
    from_shift_log(records.shift_log.as_deref(), &idx, &taken, &mut drafts);
    from_marks(records.marks.as_deref(), &idx, &mut drafts);
    from_pauses(records.pauses.as_deref(), &mut drafts);
    from_resumes(records, &mut drafts);
    for (name, text) in &records.receipts {
        from_sessions(name, text, true, &idx, &taken, &mut drafts);
    }
    for (name, text) in &records.ledgers {
        from_sessions(name, text, false, &idx, &taken, &mut drafts);
    }
    from_decisions(&records.decisions, &idx, &mut drafts);
    from_workers(&records.workers, &idx, &mut drafts);
    from_mornings(&records.mornings, &mut drafts);
    from_ended(records.ended.as_deref(), &mut drafts);
    let mut drafts = collapse(drafts);
    from_in_hand(records, &idx, &taken, &mut drafts);
    let offset = drafts.iter().find_map(|d| d.offset).unwrap_or(0);
    let number = |d: &Draft| {
        d.item_id
            .as_deref()
            .and_then(|i| idx.by_id(i))
            .map_or(u64::MAX, |i| i.number)
    };
    let mut merged = collapse(drafts);
    merged.sort_by(|a, b| {
        a.epoch
            .cmp(&b.epoch)
            .then(a.kind.cmp(&b.kind))
            .then(number(a).cmp(&number(b)))
            .then_with(|| event_id(a, &kind_word(a.kind)).cmp(&event_id(b, &kind_word(b.kind))))
    });
    merged
        .into_iter()
        .map(|d| {
            let title = if d.kind.about_item() {
                d.item_id
                    .as_deref()
                    .and_then(|i| idx.by_id(i))
                    .map(|i| i.title.clone())
                    .or_else(|| d.title.clone())
            } else {
                d.title.clone()
            };
            Moment {
                id: event_id(&d, &kind_word(d.kind)),
                kind: d.kind,
                at: format_at(d.epoch, d.offset.unwrap_or(offset)),
                item_id: d.item_id,
                decision_id: d.decision_id,
                title,
                role: d.role,
                failed: d.failed,
                left: d.left,
                said: d.said,
                went_to: d.went_to,
            }
        })
        .collect()
}

/// Each item the punch list says comes after others, by id, with the ids of those items in the
/// order written; a number the list does not hold is left out.
#[must_use]
pub fn order(punch_list: Option<&str>) -> Vec<(String, Vec<String>)> {
    let idx = Index {
        items: items(punch_list),
    };
    idx.items
        .iter()
        .filter_map(|item| {
            let after: Vec<String> = item
                .after
                .iter()
                .filter_map(|n| idx.by_number(*n).map(|i| i.id.clone()))
                .collect();
            (!after.is_empty()).then(|| (item.id.clone(), after))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::stamps::stamp;
    use super::{build, format_at, order, seats, Kind, Records};
    use crate::agent_line;
    use crate::leaving::Why;
    use crate::shift_records::AgentRole;

    #[test]
    fn a_recorded_time_reads_in_either_offset_spelling() {
        assert_eq!(
            stamp("2026-11-18 06:00 (UTC+04:00)"),
            stamp("2026-11-18 06:00:00 +0400")
        );
        let (epoch, offset) = stamp("2026-11-18 06:00 (UTC+04:00)").unwrap();
        assert_eq!(format_at(epoch, offset), "2026-11-18T06:00:00+04:00");
        assert_eq!(stamp("2026-02-30 06:00 +0400"), None);
    }

    #[test]
    fn an_item_whose_hands_changed_twice_in_a_minute_tells_all_three_and_why() {
        let log = |t: &str, m: &str| format!("2026-12-16 22:10:{t} (UTC+04:00) · {m}\n");
        let name = "night-builder-w1ex";
        let records = Records {
            punch_list: Some("## Items\n- [ ] 1. One <!-- id: w1ex -->\n".into()),
            shift_log: Some(
                [
                    log(
                        "01",
                        &agent_line::line(name, "started (pid 1, worktree /w) · claude model opus"),
                    ),
                    log(
                        "05",
                        &agent_line::line(name, "left: signed out · “OAuth session expired”"),
                    ),
                    log(
                        "06",
                        &agent_line::line(name, "exited at once: OAuth session expired"),
                    ),
                    log(
                        "20",
                        &agent_line::line(name, "started (pid 2, worktree /w) · cursor model grok"),
                    ),
                    log(
                        "40",
                        &agent_line::line(name, "left: taken off by the owner"),
                    ),
                    log(
                        "50",
                        &agent_line::line(name, "clocked out: its worker ended early"),
                    ),
                    log(
                        "50",
                        &agent_line::line(name, "resumed (pid 3, worktree /w) · codex"),
                    ),
                    log(
                        "58",
                        &agent_line::line(name, "clocked out: the worker finished"),
                    ),
                ]
                .concat(),
            ),
            workers: vec![(
                "builder-w1ex".into(),
                "host=codex\nstarted=2026-12-16 22:10:47 (UTC+04:00)\n".into(),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(Kind, Option<Why>, bool)> = build(&records, |k| k.key().to_owned())
            .into_iter()
            .map(|m| (m.kind, m.left, m.failed))
            .collect();
        assert_eq!(
            told,
            [
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, Some(Why::SignedOut), true),
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, Some(Why::TakenOff), false),
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, None, false),
            ]
        );
        let held: Vec<String> = seats(&records).into_iter().map(|s| s.host).collect();
        assert_eq!(held, ["claude", "cursor", "codex"]);
    }

    #[test]
    fn everyone_keeps_the_character_it_set_to_work_as_whatever_the_list_says_now() {
        let list = "## Shift\n\n- Main: claude as \"Mo\" (m0m0)\n\n## Items\n- [ ] 1. One <!-- id: w1ex -->\n  - Builder: claude as \"Bo\" (b2b2)\n- [ ] 2. Two <!-- id: w2ex -->\n  - Builder: claude as \"Bo\" (b2b2)\n";
        let log = "2026-12-16 22:00:00 (UTC+04:00) · the Coordinator works as \"Grace\" (g1g1)\n\
            2026-12-16 22:01:00 (UTC+04:00) · Builder of item w1ex started (pid 1, worktree /w) · claude as \"Ada\" (k3x9)\n\
            2026-12-16 22:02:00 (UTC+04:00) · Builder of item w2ex started (pid 2, worktree /w) · claude\n\
            2026-12-16 23:00:00 (UTC+04:00) · the Coordinator works as no character\n";
        let at = |text: &str| stamp(&format!("2026-12-16 {text} (UTC+04:00)")).unwrap().0;
        let session = |from: &str| {
            let from = at(from);
            format!(
                "s {from} {} 10 - - switched-away host=claude/opus run=night\n",
                from + 10
            )
        };
        let records = Records {
            punch_list: Some(list.into()),
            shift_log: Some(log.into()),
            ledgers: vec![(
                "01-one-w1ex.md.tsv".into(),
                session("22:00:30") + &session("23:00:30"),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(bool, Option<String>)> = seats(&records)
            .into_iter()
            .map(|s| (s.role.is_some(), s.character.map(|c| c.name)))
            .collect();
        assert_eq!(
            told,
            [
                (false, Some("Grace".to_owned())),
                (true, Some("Ada".to_owned())),
                (true, None),
                (false, None),
            ]
        );
    }

    #[test]
    fn a_stretch_that_names_no_model_is_the_one_its_launch_or_its_neighbour_names() {
        let records = Records {
            punch_list: Some("## Items\n- [ ] 1. One <!-- id: w1ex -->\n".into()),
            ledgers: vec![(
                "01-one-w1ex.md.tsv".into(),
                "s 1797443600 1797443640 40 - - switched-away host=cursor/- run=night-builder-w1ex\ns 1797443650 1797443660 10 - - switched-away host=codex/- run=night\ns 1797443660 1797443760 100 5 5 ticked host=codex/gpt-6 run=night\n".into(),
            )],
            workers: vec![(
                "builder-w1ex".into(),
                "host=cursor\nmodel=grok-4.7\nstarted=2026-12-16 18:33:10 (UTC+00:00)\n".into(),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(String, String)> = seats(&records)
            .into_iter()
            .map(|s| (s.host, s.model))
            .collect();
        let of = |h: &str, m: &str| (h.to_owned(), m.to_owned());
        assert!(told.contains(&of("cursor", "grok-4.7")), "{told:?}");
        assert!(!told.iter().any(|(_, m)| m == "-"), "{told:?}");
        assert_eq!(
            told.iter().filter(|s| **s == of("codex", "gpt-6")).count(),
            2
        );
    }

    #[test]
    fn one_fact_in_two_files_in_one_minute_is_one_moment() {
        let records = Records {
            punch_list: Some("## Items\n- [x] 1. One <!-- id: w1ex -->\n".into()),
            shift_log: Some("2026-11-18 06:00:20 (UTC+04:00) · shift started\n2026-11-18 06:10 (UTC+04:00) · item 1 ticked\n".into()),
            marks: Some(format!("{}\tarm\t\t\n", stamp("2026-11-18 06:00:05 +0400").unwrap().0)),
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        assert_eq!(
            moments
                .iter()
                .map(|m| (m.kind, m.at.as_str()))
                .collect::<Vec<_>>(),
            [
                (Kind::Start, "2026-11-18T06:00:05+04:00"),
                (Kind::ItemFinished, "2026-11-18T06:10:00+04:00"),
            ]
        );
        assert_eq!(moments[1].title.as_deref(), Some("One"));
    }

    #[test]
    fn one_fact_in_two_files_is_one_moment_when_the_minute_ends_between_them() {
        let at = |t: &str| stamp(&format!("2026-11-18 {t} +0400")).unwrap().0;
        let records = Records {
            punch_list: Some("## Items\n- [x] 1. One <!-- id: w1ex -->\n".into()),
            shift_log: Some("2026-11-18 06:01:00 (UTC+04:00) · shift started\n2026-11-18 06:11:00 (UTC+04:00) · Builder of item w1ex clocked out: its subagent finished\n2026-11-18 06:21:00 (UTC+04:00) · item 1 ticked\n2026-11-18 06:23:00 (UTC+04:00) · item 1 ticked\n".into()),
            marks: Some(format!("{}\tarm\t\t\n", at("06:00:59"))),
            ledgers: vec![(
                "01-one-w1ex.tsv".into(),
                format!("aa {} {} 60 10 10 ticked run=night\n", at("06:15:00"), at("06:20:59")),
            )],
            workers: vec![(
                "builder-w1ex".into(),
                "host=claude\nended=2026-11-18 06:10:59 (UTC+04:00)\n".into(),
            )],
            ..Records::default()
        };
        let told: Vec<_> = build(&records, |k| k.key().to_owned())
            .into_iter()
            .map(|m| (m.kind, m.at[11..19].to_owned()))
            .collect();
        let told: Vec<_> = told.iter().map(|(kind, at)| (*kind, at.as_str())).collect();
        assert_eq!(
            told,
            [
                (Kind::Start, "06:00:59"),
                (Kind::AgentEnded, "06:10:59"),
                (Kind::ItemStarted, "06:15:00"),
                (Kind::ItemFinished, "06:20:59"),
                (Kind::ItemFinished, "06:23:00"),
            ]
        );
    }

    /// The moments, by the minute and second they are told at, of a shift with these lines in its
    /// log and these times in the result of the agent that builds its first item.
    fn told(log_lines: &[(&str, &str)], result: &[(&str, &str)]) -> Vec<(Kind, String)> {
        let line = |(at, said): &(&str, &str)| format!("2026-11-18 06:{at} (UTC+04:00) · {said}\n");
        let result: Vec<_> = result
            .iter()
            .map(|(field, at)| format!("{field}=2026-11-18 06:{at} +0400\n"))
            .collect();
        let records = Records {
            punch_list: Some(
                "## Items\n- [ ] 1. One <!-- id: w1ex -->\n- [ ] 2. Two <!-- id: n2co -->\n".into(),
            ),
            shift_log: Some(log_lines.iter().map(line).collect::<Vec<_>>().concat()),
            workers: vec![("builder-w1ex".into(), result.concat())],
            ..Records::default()
        };
        build(&records, |k| k.key().to_owned())
            .into_iter()
            .map(|m| (m.kind, m.at[14..19].to_owned()))
            .collect()
    }

    fn is(kind: Kind, at: &str) -> (Kind, String) {
        (kind, at.to_owned())
    }

    const STARTED: &str = "Builder of item w1ex started (subagent a1, worktree /w) · claude";
    const RESUMED: &str = "Builder of item w1ex resumed (subagent a1, worktree /w) · claude";
    const CLOCKED_OUT: &str = "Builder of item w1ex clocked out: its subagent finished";

    #[test]
    fn an_agent_that_goes_on_after_its_end_and_ends_again_ends_twice() {
        let log = [
            ("02:10", STARTED),
            ("10:55", CLOCKED_OUT),
            ("10:58", RESUMED),
            ("11:03", CLOCKED_OUT),
        ];
        assert_eq!(
            told(&log, &[("started", "10:58"), ("ended", "11:02")]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentEnded, "10:55"),
                is(Kind::AgentJoined, "10:58"),
                is(Kind::AgentEnded, "11:02"),
            ]
        );
    }

    #[test]
    fn an_end_told_in_two_lines_is_one_while_the_agent_has_not_gone_on() {
        let other = "Builder of item n2co resumed (subagent b2, worktree /v) · claude";
        let log = [
            ("10:40", STARTED),
            ("10:55", CLOCKED_OUT),
            ("10:58", other),
            ("11:03", "Builder of item w1ex exited (status 0)"),
        ];
        assert_eq!(
            told(&log, &[("started", "10:40"), ("ended", "10:54")]),
            [
                is(Kind::AgentJoined, "10:40"),
                is(Kind::AgentEnded, "10:54"),
                is(Kind::AgentJoined, "10:58"),
            ]
        );
    }

    #[test]
    fn an_agent_that_goes_on_in_the_minute_of_its_end_ends_twice_in_a_log_to_the_minute() {
        let resumed = "Builder of item w1ex resumed (pid 2, worktree /w)";
        let log = [("10", CLOCKED_OUT), ("10", resumed), ("11", CLOCKED_OUT)];
        assert_eq!(
            told(&log, &[]),
            [
                is(Kind::AgentJoined, "10:00"),
                is(Kind::AgentEnded, "10:00"),
                is(Kind::AgentEnded, "11:00"),
            ]
        );
    }

    #[test]
    fn a_result_from_before_the_agent_went_on_tells_the_end_the_log_has() {
        let log = [("10:55", CLOCKED_OUT), ("10:58", RESUMED)];
        assert_eq!(
            told(&log, &[("started", "02:10"), ("ended", "10:57")]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentEnded, "10:55"),
                is(Kind::AgentJoined, "10:58"),
            ]
        );
    }

    #[test]
    fn an_agent_that_goes_on_in_the_second_of_its_next_end_ends_twice() {
        let log = [
            ("02:10", STARTED),
            ("10:55", CLOCKED_OUT),
            ("11:03", RESUMED),
            ("11:03", CLOCKED_OUT),
        ];
        assert_eq!(
            told(&log, &[]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentEnded, "10:55"),
                is(Kind::AgentJoined, "11:03"),
                is(Kind::AgentEnded, "11:03"),
            ]
        );
    }

    #[test]
    fn a_reviewer_that_takes_the_item_up_leaves_the_builders_end_one() {
        let reviewer = "Reviewer of item w1ex started (pid 2, reading /w) · claude";
        let log = [
            ("02:10", STARTED),
            ("10:55", CLOCKED_OUT),
            ("10:58", reviewer),
        ];
        assert_eq!(
            told(&log, &[("started", "02:10"), ("ended", "11:03")]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentEnded, "10:55"),
                is(Kind::AgentJoined, "10:58"),
            ]
        );
    }

    #[test]
    fn an_end_after_the_agent_went_on_joins_the_later_one_however_near_the_first_is() {
        let log = [
            ("02:10", STARTED),
            ("10:55", CLOCKED_OUT),
            ("10:56", RESUMED),
            ("11:03", CLOCKED_OUT),
        ];
        assert_eq!(
            told(&log, &[("started", "10:56"), ("ended", "10:58")]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentEnded, "10:55"),
                is(Kind::AgentJoined, "10:56"),
                is(Kind::AgentEnded, "10:58"),
            ]
        );
    }

    #[test]
    fn an_agent_asked_to_go_on_before_its_end_was_logged_ends_twice() {
        let log = [
            ("02:10", STARTED),
            ("10:52", CLOCKED_OUT),
            ("10:55", RESUMED),
            ("11:20", CLOCKED_OUT),
        ];
        assert_eq!(
            told(&log, &[("started", "10:51"), ("ended", "11:20")]),
            [
                is(Kind::AgentJoined, "02:10"),
                is(Kind::AgentJoined, "10:51"),
                is(Kind::AgentEnded, "10:52"),
                is(Kind::AgentEnded, "11:20"),
            ]
        );
    }

    #[test]
    fn a_start_told_in_two_files_is_one() {
        let log = [("02:10", "Builder of item w1ex started (pid 1, worktree /w)")];
        assert_eq!(
            told(&log, &[("started", "02:12")]),
            [is(Kind::AgentJoined, "02:10")]
        );
    }

    const LIST: &str = "## Items\n- [x] **1. One.** <!-- id: w1ex -->\n- [-] **2. Two.** <!-- id: n2co -->\n  - After item 1.\n- [ ] **3. Three.** <!-- id: t3re -->\n  - After items 1 and 2.\n  - After item 9.\n";

    fn epoch(at: &str) -> i64 {
        stamp(at).unwrap().0
    }

    #[test]
    fn an_item_names_the_items_it_comes_after() {
        assert_eq!(
            order(Some(LIST)),
            [
                ("n2co".to_owned(), vec!["w1ex".to_owned()]),
                (
                    "t3re".to_owned(),
                    vec!["w1ex".to_owned(), "n2co".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn an_agent_and_a_reviewer_on_one_item_are_two_figures_and_a_failed_exit_is_marked() {
        let records = Records {
            punch_list: Some(LIST.into()),
            workers: vec![
                (
                    "builder-n2co".into(),
                    "host=claude\nstarted=2026-11-18 07:00 +0400\nexit=1\nended=2026-11-18 07:30 +0400\n".into(),
                ),
                (
                    "review-n2co".into(),
                    "host=codex\nstarted=2026-11-18 07:00 +0400\nexit=0\nended=2026-11-18 07:20 +0400\n".into(),
                ),
            ],
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        let seen: Vec<_> = moments
            .iter()
            .map(|m| (m.kind, m.role, m.failed, m.at.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (
                    Kind::AgentJoined,
                    Some(AgentRole::Builder),
                    false,
                    "2026-11-18T07:00:00+04:00"
                ),
                (
                    Kind::AgentJoined,
                    Some(AgentRole::Review(1)),
                    false,
                    "2026-11-18T07:00:00+04:00"
                ),
                (
                    Kind::AgentEnded,
                    Some(AgentRole::Review(1)),
                    false,
                    "2026-11-18T07:20:00+04:00"
                ),
                (
                    Kind::AgentEnded,
                    Some(AgentRole::Builder),
                    true,
                    "2026-11-18T07:30:00+04:00"
                ),
            ]
        );
    }

    #[test]
    fn a_stopped_session_stops_its_item_and_a_agents_session_is_the_agent() {
        let (start, end) = (
            epoch("2026-11-18 06:00 +0400"),
            epoch("2026-11-18 06:40 +0400"),
        );
        let (later, last) = (
            epoch("2026-11-18 07:00 +0400"),
            epoch("2026-11-18 07:50 +0400"),
        );
        let records = Records {
            punch_list: Some(LIST.into()),
            ledgers: vec![
                (
                    "02-two-n2co.tsv".into(),
                    format!("aa {start} {end} 2400 10 10 stopped run=night\n"),
                ),
                (
                    "03-three-t3re.tsv".into(),
                    format!("bb {later} {last} 3000 10 10 ticked run=night-review-t3re\n"),
                ),
            ],
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        let seen: Vec<_> = moments
            .iter()
            .map(|m| (m.kind, m.item_id.as_deref(), m.role))
            .collect();
        assert_eq!(
            seen,
            [
                (Kind::ItemStarted, Some("n2co"), None),
                (Kind::ItemStopped, Some("n2co"), None),
                (Kind::AgentJoined, Some("t3re"), Some(AgentRole::Review(1))),
                (Kind::AgentEnded, Some("t3re"), Some(AgentRole::Review(1))),
            ]
        );
    }

    #[test]
    fn each_item_names_who_held_it_and_a_agent_still_working_has_no_end() {
        let epoch = |text: &str| stamp(text).unwrap().0;
        let (start, taken, end) = (
            epoch("2026-11-18 06:00 +0400"),
            epoch("2026-11-18 06:20 +0400"),
            epoch("2026-11-18 06:40 +0400"),
        );
        let records = Records {
            punch_list: Some(LIST.into()),
            ledgers: vec![(
                "02-two-n2co.md.tsv".into(),
                format!(
                    "s {start} {taken} 1200 1 1 switched-away host=codex/gpt-6.2-sol run=night\n\
                     s {taken} {end} 1200 1 1 ticked host=claude/opus+claude/claude-opus-5-5 run=night\n\
                     s {start} {taken} 1200 1 1 switched-away host=cursor/Composer-2.5 run=night-builder-n2co\n"
                ),
            )],
            workers: vec![
                ("builder-n2co".into(), "host=cursor\nmodel=composer-2.5\nstarted=2026-11-18 06:00 +0400\nended=2026-11-18 06:20 +0400\n".into()),
                ("review-t3re".into(), "host=codex\nmodel=gpt-6-luna\nstarted=2026-11-18 06:30 +0400\n".into()),
            ],
            ..Records::default()
        };
        let seats = super::seats(&records);
        let mut held: Vec<_> = seats
            .iter()
            .map(|s| {
                (
                    s.item_id.as_str(),
                    s.role,
                    s.host.as_str(),
                    s.model.as_str(),
                    s.from,
                    s.to,
                )
            })
            .collect();
        held.sort_by_key(|h| (h.4, h.2));
        assert_eq!(
            held,
            [
                ("n2co", None, "codex", "gpt-6.2-sol", start, Some(taken)),
                (
                    "n2co",
                    Some(AgentRole::Builder),
                    "cursor",
                    "Composer-2.5",
                    start,
                    Some(taken)
                ),
                ("n2co", None, "claude", "claude-opus-5-5", taken, Some(end)),
                (
                    "t3re",
                    Some(AgentRole::Review(1)),
                    "codex",
                    "gpt-6-luna",
                    epoch("2026-11-18 06:30 +0400"),
                    None
                ),
            ]
        );
    }

    /// Who the seats say worked each item, by its id and model, in order.
    fn models_held(records: &Records) -> Vec<(String, String)> {
        seats(records)
            .into_iter()
            .map(|s| (s.item_id, s.model))
            .collect()
    }

    fn of(item: &str, model: &str) -> (String, String) {
        (item.to_owned(), model.to_owned())
    }

    #[test]
    fn an_item_names_every_model_its_own_sessions_name_and_no_other() {
        let list = "## Items\n- [x] **1. One.** <!-- id: w1ex -->\n- [x] **2. Two.** <!-- id: n2co -->\n- [x] **3. Three.** <!-- id: t3re -->\n";
        let ledger = |file: &str, text: &str| (file.to_owned(), text.to_owned());
        let records = Records {
            punch_list: Some(list.into()),
            ledgers: vec![
                ledger(
                    "01-one-w1ex.md.tsv",
                    "s 1797930000 1797930060 60 1 1 paused host=claude/- run=night\n\
                     s 1797930060 1797930660 600 1 1 ticked host=claude/claude-fable-5-2 run=night\n",
                ),
                ledger(
                    "02-two-n2co.md.tsv",
                    "s 1797930660 1797931260 600 1 1 ticked host=claude/-+claude/claude-fable-5-2+claude/claude-opus-5-6 run=night\n",
                ),
                ledger(
                    "03-three-t3re.md.tsv",
                    "s 1797931260 1797931860 600 1 1 ticked host=claude/- run=night\n",
                ),
            ],
            ..Records::default()
        };
        assert_eq!(
            models_held(&records),
            [
                of("w1ex", "claude-fable-5-2"),
                of("w1ex", "claude-fable-5-2"),
                of("n2co", "claude-fable-5-2"),
                of("n2co", "claude-opus-5-6"),
                of("t3re", ""),
            ]
        );
    }

    #[test]
    fn the_coordinator_closing_what_an_agent_did_has_not_worked_it() {
        let session = |seconds: i64, model: &str, run: &str| {
            let end = 1_797_930_000 + seconds;
            format!("s 1797930000 {end} {seconds} 1 1 ticked host=claude/{model} run={run}\n")
        };
        let held = |closing: i64| {
            models_held(&Records {
                punch_list: Some(LIST.into()),
                ledgers: vec![(
                    "02-two-n2co.md.tsv".into(),
                    session(600, "claude-opus-5-6", "night-builder-n2co")
                        + &session(closing, "claude-fable-5-2", "night"),
                )],
                ..Records::default()
            })
        };
        assert_eq!(held(20), [of("n2co", "claude-opus-5-6")]);
        assert_eq!(
            held(200),
            [
                of("n2co", "claude-opus-5-6"),
                of("n2co", "claude-fable-5-2")
            ]
        );
    }

    #[test]
    fn the_item_in_hand_names_the_model_at_work_on_it_now() {
        let records = Records {
            punch_list: Some("## Items\n- [ ] **Two.** <!-- id: n2co -->\n".into()),
            in_hand: Some("Two.\n".into()),
            working: Some(
                "- 1797931260 1797931300 40 1 1 in-hand host=claude/claude-opus-5-6 run=night"
                    .into(),
            ),
            ledgers: vec![(
                "02-two-n2co.md.tsv".into(),
                "s 1797930000 1797931260 1260 1 1 paused host=claude/claude-fable-5-2 run=night\n"
                    .into(),
            )],
            ..Records::default()
        };
        let held: Vec<_> = seats(&records)
            .into_iter()
            .map(|s| (s.model, s.to))
            .collect();
        assert_eq!(
            held,
            [
                ("claude-fable-5-2".to_owned(), Some(1_797_931_260)),
                ("claude-opus-5-6".to_owned(), None),
            ]
        );
    }

    #[test]
    fn a_reviewer_finishing_is_the_reviewer_ending_not_the_item() {
        let records = Records {
            punch_list: Some(LIST.into()),
            shift_log: Some("2026-11-18 07:00 (UTC+04:00) · helper night-review-n2co started on item n2co\n2026-11-18 07:20 (UTC+04:00) · helper night-review-n2co finished item n2co\n".into()),
            ..Records::default()
        };
        let kinds: Vec<_> = build(&records, |k| k.key().to_owned())
            .iter()
            .map(|m| (m.kind, m.role))
            .collect();
        assert_eq!(
            kinds,
            [
                (Kind::AgentJoined, Some(AgentRole::Review(1))),
                (Kind::AgentEnded, Some(AgentRole::Review(1))),
            ]
        );
    }

    #[test]
    fn the_item_in_hand_has_started_unless_another_agent_works_or_the_shift_ended() {
        let list = "## Items\n- [x] **One.** <!-- id: w1ex -->\n- [ ] **Two.** <!-- id: n2co -->\n";
        let records = Records {
            punch_list: Some(list.into()),
            marks: Some("1797924368\tarm\t\t\n1797924404\tOne.\t\ttick\n".into()),
            in_hand: Some("Two.\n".into()),
            ..Records::default()
        };
        let started = |records: &Records| -> Vec<(Option<String>, String)> {
            build(records, |k| k.key().to_owned())
                .iter()
                .filter(|m| m.kind == Kind::ItemStarted)
                .map(|m| (m.item_id.clone(), m.at.clone()))
                .collect()
        };
        assert_eq!(
            started(&records),
            [(Some("n2co".into()), format_at(1_797_924_404, 0))]
        );
        let coordinating = Records {
            shift_log: Some(
                "2026-12-22 09:00 (UTC+00:00) · helper night-w1ex started on item w1ex\n".into(),
            ),
            ..records.clone()
        };
        assert_eq!(started(&coordinating), []);
        let over = Records {
            ended: Some("ended=1797924500\n".into()),
            ..records
        };
        assert_eq!(started(&over), []);
    }

    #[test]
    fn who_hands_items_out_is_at_one_only_once_something_was_written_for_it() {
        let list =
            "## Items\n- [ ] **1. One.** <!-- id: w1ex -->\n- [ ] **2. Two.** <!-- id: n2co -->\n";
        let measured = "# 2. Two.\n\n<!-- usage -->\n**Tokens:** 12\n<!-- /usage -->\n\n<!-- item: 2. Two. -->\n";
        let started = |receipt: String| -> Vec<Option<String>> {
            let records = Records {
                punch_list: Some(list.into()),
                shift_log: Some("2026-12-22 09:00 (UTC+00:00) · Builder of item w1ex started (pid 1, worktree /w) · claude\n2026-12-22 09:01 (UTC+00:00) · item 2 started\n2026-12-22 09:20 (UTC+00:00) · Builder of item w1ex clocked out: the worker finished\n".into()),
                marks: Some("1797930000\tarm\t\t\n1797931260\t2. Two.\t\tswitch\n".into()),
                in_hand: Some("2. Two.\n".into()),
                ledgers: vec![(
                    "02-two-n2co.tsv".into(),
                    "s 1797930060 1797931260 1200 10 10 switched-away run=night\n".into(),
                )],
                receipts: vec![("02-two-n2co.md".into(), receipt)],
                shift_id: "night".into(),
                ..Records::default()
            };
            build(&records, |k| k.key().to_owned())
                .into_iter()
                .filter(|m| m.kind == Kind::ItemStarted)
                .map(|m| m.item_id)
                .collect()
        };
        assert_eq!(started(measured.into()), [] as [Option<String>; 0]);
        let written = started(format!("{measured}\nThe page is read first.\n"));
        assert!(written.contains(&Some("n2co".into())), "{written:?}");
    }

    #[test]
    fn a_removed_item_keeps_its_title_and_where_it_went() {
        let records = Records {
            punch_list: Some("## Items\n- [ ] **1. Stay.** <!-- id: aa11 -->\n".into()),
            shift_log: Some(
                "2026-12-22 09:00:00 (UTC+00:00) · punch list changed: removed \"2. Gone.\" (bb22) to draft d1d1 \"Gone.\" by hand\n\
                 2026-12-22 09:00:00 (UTC+00:00) · punch list changed: added \"3. New.\" (cc33) by hand\n"
                    .into(),
            ),
            shift_id: "night".into(),
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        let gone = moments
            .iter()
            .find(|m| m.kind == Kind::ItemMoved)
            .expect("the move is a moment");
        assert_eq!(gone.item_id.as_deref(), Some("bb22"));
        assert_eq!(gone.title.as_deref(), Some("2. Gone."));
        assert_eq!(
            gone.went_to
                .as_ref()
                .map(|w| (w.kind.as_str(), w.id.as_str())),
            Some(("draft", "d1d1"))
        );
        assert_eq!(
            moments.iter().filter(|m| m.kind == Kind::ItemAdded).count(),
            1
        );
    }
}
