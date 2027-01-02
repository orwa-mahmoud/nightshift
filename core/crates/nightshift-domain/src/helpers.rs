//! The agents Nightshift noticed at work on a shift and did not start: a program an agent ran by
//! itself, one question put to another agent, a subagent of the shift's conversation. Each has a
//! record of its own, one `field=value` line for each thing known of it; what is not known has no
//! line, and is shown as not known.

use std::fmt::Write as _;
use std::ops::RangeInclusive;

use crate::agent_line::{AgentLine, IN_BACKGROUND};
use crate::leaving;
use crate::naming;
use crate::punch::Item;
use crate::scheduled;
use crate::shift_records::Tokens;
use crate::worker_choice::SETTLES_IN;

/// How an agent was noticed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Noticed {
    /// Its process was seen below the shift's own.
    Process,
    /// A command that asks an agent was recorded.
    Command,
    /// The transcripts of the shift's conversation hold it.
    Subagent,
    /// Nightshift put one question to it.
    Question,
    /// The conversation that started it said so once it was over.
    Told,
}

impl Noticed {
    pub const ALL: [Self; 5] = [
        Self::Process,
        Self::Command,
        Self::Subagent,
        Self::Question,
        Self::Told,
    ];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Process => "process",
            Self::Command => "command",
            Self::Subagent => "subagent",
            Self::Question => "question",
            Self::Told => "told",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|n| n.word() == word)
    }
}

/// How an agent that is over ended, where that is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Finished,
    Failed,
    /// It is gone, and nothing says how it ended.
    Unknown,
}

impl Ended {
    pub const ALL: [Self; 3] = [Self::Finished, Self::Failed, Self::Unknown];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.word() == word)
    }
}

/// One agent that was noticed, or several of one kind that were told of together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    /// Names its record, and nothing else: letters, digits and dashes.
    pub key: String,
    pub noticed: Noticed,
    /// The registered host whose program it is.
    pub host: String,
    pub model: Option<String>,
    /// The name it was given, as a subagent's kind is.
    pub name: Option<String>,
    /// What it was asked, in a line.
    pub task: Option<String>,
    /// The id of the item it works at, only where something says so.
    pub item: Option<String>,
    /// Epoch seconds it began.
    pub from: i64,
    /// Epoch seconds it ended; `None` while it works.
    pub to: Option<i64>,
    pub ended: Option<Ended>,
    /// How many agents the record stands for.
    pub agents: u64,
    /// The seconds they worked, added up, where that is not the time between both moments.
    pub working: Option<u64>,
    /// The tokens it used in all, where its program says.
    pub tokens: Option<u64>,
    /// Those tokens by their kind, where that is known.
    pub usage: Option<Tokens>,
    /// The process it is, by its id and its start together.
    pub process: Option<(u32, String)>,
}

/// The fields that only some records have.
const AGENTS: &str = "agents";
const WORKING: &str = "working";
const USAGE: &str = "usage";

/// The longest a task is kept, in characters.
const TASK_MAX: usize = 200;

/// What an agent was asked, as its record keeps it: one line with nothing secret in it, cut at a length a row can show.
#[must_use]
pub fn task_line(asked: &str) -> Option<String> {
    let line = crate::observed::without_secrets(&crate::line_ends::one_line(asked));
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let kept: String = line.chars().take(TASK_MAX).collect();
    Some(if kept.len() < line.len() {
        format!("{}…", kept.trim_end())
    } else {
        kept
    })
}

impl Helper {
    /// The record's text.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut put = |field: &str, value: Option<&str>| {
            if let Some(value) = value.map(crate::line_ends::one_line) {
                let _ = writeln!(out, "{field}={value}");
            }
        };
        put("noticed", Some(self.noticed.word()));
        put("host", Some(&self.host));
        put("model", self.model.as_deref());
        put("name", self.name.as_deref());
        put("task", self.task.as_deref());
        put("item", self.item.as_deref());
        put("from", Some(&self.from.to_string()));
        put("to", self.to.map(|at| at.to_string()).as_deref());
        put("ended", self.ended.map(Ended::word));
        if self.agents != 1 {
            put(AGENTS, Some(&self.agents.to_string()));
        }
        put(WORKING, self.working.map(|n| n.to_string()).as_deref());
        put("tokens", self.tokens.map(|n| n.to_string()).as_deref());
        put(USAGE, self.usage.map(Tokens::text).as_deref());
        if let Some((pid, start)) = &self.process {
            put("pid", Some(&pid.to_string()));
            // As the system wrote it: a day of one digit has two spaces before it, and the process is
            // known again by the same words.
            let _ = writeln!(out, "started={start}");
        }
        out
    }

    /// The agent the record `key` holds; `None` when it lacks what every record has.
    #[must_use]
    pub fn parse(key: &str, text: &str) -> Option<Self> {
        let field = |name: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
                .map(str::trim)
                .filter(|v| !v.is_empty())
        };
        let own = |name: &str| field(name).map(str::to_owned);
        Some(Self {
            key: key.to_owned(),
            noticed: Noticed::parse(field("noticed")?)?,
            host: own("host")?,
            model: own("model"),
            name: own("name"),
            task: own("task"),
            item: own("item"),
            from: field("from")?.parse().ok()?,
            to: field("to").and_then(|at| at.parse().ok()),
            ended: field("ended").and_then(Ended::parse),
            agents: field(AGENTS).and_then(|n| n.parse().ok()).unwrap_or(1),
            working: field(WORKING).and_then(|n| n.parse().ok()),
            tokens: field("tokens").and_then(|n| n.parse().ok()),
            usage: field(USAGE).and_then(Tokens::read),
            process: field("pid")
                .and_then(|pid| pid.parse().ok())
                .zip(own("started")),
        })
    }
}

impl Helper {
    /// The seconds it worked, one still at work until `now`. For several agents it is what they
    /// worked added up, `None` when nobody told.
    #[must_use]
    pub fn worked(&self, now: i64) -> Option<u64> {
        let span = u64::try_from(self.to.unwrap_or(now) - self.from).unwrap_or(0);
        self.working.or((self.agents == 1).then_some(span))
    }

    /// Who it is, what it works at and what it was asked, on one line.
    #[must_use]
    pub fn line(&self) -> String {
        let who = self.name.as_deref().unwrap_or(&self.host);
        let model = self.model.as_ref().map(|m| format!(" ({m})"));
        let item = self.item.as_deref().unwrap_or("not known");
        let task = self.task.as_ref().map(|t| format!(": {t}"));
        format!(
            "{who}{} at work, item {item}{}",
            model.unwrap_or_default(),
            task.unwrap_or_default()
        )
    }
}

/// The longest between the shift log's line of a launch and the start of the program it launched, in
/// seconds. No agent is up and has started another one in that time.
const LAUNCHES_WITHIN: i64 = 4;

/// One launch of an agent's program by Nightshift, as the shift log tells it.
struct Launch {
    /// The epoch seconds its program may have begun in.
    began: RangeInclusive<i64>,
    /// The item and the host of the agent; `None` for the Coordinator, whose line names neither.
    agent: Option<(String, String)>,
}

impl Launch {
    /// The launch that `line` of the shift log tells of, when it tells of one.
    fn read(line: &str) -> Option<Self> {
        let (when, message) = line.trim().split_once(" · ")?;
        if let Some(said) = AgentLine::parse(message) {
            // A subagent is no program of its own.
            if !said.said.contains(" (pid ") {
                return None;
            }
            let host = leaving::took(&said)?.seat?.host;
            let at = scheduled::parse_stamp(when)?;
            return Some(Self {
                began: at - 1..=at + LAUNCHES_WITHIN,
                agent: Some((said.item, host)),
            });
        }
        if !message.contains(IN_BACKGROUND) {
            return None;
        }
        // This line is written once the program has settled.
        let at = scheduled::parse_stamp(when)? - i64::from(SETTLES_IN);
        Some(Self {
            began: at - LAUNCHES_WITHIN..=at + 1,
            agent: None,
        })
    }

    /// Whether the process on the record `helper` is the program this launch began.
    fn began(&self, helper: &Helper) -> bool {
        helper.noticed == Noticed::Process
            && self.began.contains(&helper.from)
            && match &self.agent {
                Some((item, host)) => helper.item.as_ref() == Some(item) && helper.host == *host,
                None => helper.item.is_none(),
            }
    }
}

/// Leaves out of `found` each process that is the program of an agent Nightshift started itself, as
/// the shift's `log` tells: that agent has records of its own, and is no helper.
pub fn leave_out_launched(found: &mut Vec<Helper>, log: &str) {
    let launches: Vec<Launch> = log.lines().filter_map(Launch::read).collect();
    found.retain(|helper| !launches.iter().any(|launch| launch.began(helper)));
}

/// The words of `text`, in lower case.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether `all` holds the words `some` one after another.
fn holds(all: &[String], some: &[String]) -> bool {
    !some.is_empty() && all.windows(some.len()).any(|part| part == some)
}

/// The id of the item `text` names: the only one it names by its id, as the name of its file does
/// too, or else the only one it names by its whole title. A title of one word is no name, since any
/// text may hold that word. Text that names none, or several, says nothing.
#[must_use]
pub fn item_named<'a>(text: &str, items: &'a [Item]) -> Option<&'a str> {
    let id_there = |item: &&Item| {
        !item.id.is_empty()
            && text
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word == item.id)
    };
    let by_id: Vec<&Item> = items.iter().filter(id_there).collect();
    if let [first, rest @ ..] = by_id.as_slice() {
        return rest.is_empty().then_some(first.id.as_str());
    }
    let said = words(text);
    let titles: Vec<(&Item, Vec<String>)> = items
        .iter()
        .filter(|item| !item.id.is_empty())
        .map(|item| (item, words(&naming::title(&item.label))))
        .filter(|(_, title)| title.len() > 1 && holds(&said, title))
        .collect();
    // "Fix the login on phones" names that item, and not "Fix the login" as well.
    let mut whole = titles.iter().filter(|(_, title)| {
        !titles
            .iter()
            .any(|(_, other)| other.len() > title.len() && holds(other, title))
    });
    let (first, _) = whole.next()?;
    whole.next().is_none().then_some(first.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::punch::ItemState;

    fn helper() -> Helper {
        Helper {
            key: "p-41-7".into(),
            noticed: Noticed::Process,
            host: "codex".into(),
            model: None,
            name: None,
            task: Some("Is the migration safe?".into()),
            item: Some("k7q2".into()),
            from: 100,
            to: None,
            ended: None,
            agents: 1,
            working: None,
            tokens: None,
            usage: None,
            process: Some((41, "Fri Jan  1 05:00:00 2027".into())),
        }
    }

    #[test]
    fn a_record_reads_back_and_leaves_out_what_is_not_known() {
        let at_work = helper();
        assert_eq!(Helper::parse("p-41-7", &at_work.text()), Some(at_work));
        let over = Helper {
            model: Some("gpt-5.6".into()),
            to: Some(130),
            ended: Some(Ended::Unknown),
            tokens: Some(0),
            process: None,
            ..helper()
        };
        assert_eq!(Helper::parse("p-41-7", &over.text()), Some(over));
        assert!(!helper().text().contains("tokens"));
        assert_eq!(Helper::parse("x", "host=codex\n"), None);
    }

    #[test]
    fn the_program_of_an_agent_nightshift_started_is_no_helper_and_what_it_starts_is_one() {
        let log = "\
2027-01-01 01:00:00 (UTC+00:00) · shift night started in the background (pid 30)
2027-01-01 02:00:00 (UTC+00:00) · Builder of item k7q2 started (pid 40, worktree /w (old)) · codex model gpt-5.6
2027-01-01 03:00:00 (UTC+00:00) · Builder of item k7q2 resumed (pid 50, worktree /w) · codex/work model gpt-5.6
2027-01-01 04:00:00 (UTC+00:00) · Reviewer of item k7q2 started (subagent a1, reading /w) · codex
";
        let at = |hour: i64, seconds: i64| {
            let day = crate::calendar::utc_epoch("2027-01-01T00:00:00Z").expect("a moment");
            day + hour * 3600 + seconds
        };
        let noticed = |key: &str, from: i64, item: Option<&str>| Helper {
            key: key.into(),
            from,
            item: item.map(str::to_owned),
            ..helper()
        };
        let mut found = vec![
            noticed("coordinator", at(1, -6), None),
            noticed("started", at(2, 1), Some("k7q2")),
            noticed("resumed", at(3, 0), Some("k7q2")),
            noticed("of-the-coordinator", at(1, 20), None),
            noticed("of-the-builder", at(2, 30), Some("k7q2")),
            noticed("on-another-item", at(2, 1), Some("tax1")),
            noticed("beside-a-subagent", at(4, 1), Some("k7q2")),
            Helper {
                host: "claude".into(),
                ..noticed("on-another-host", at(2, 1), Some("k7q2"))
            },
            Helper {
                noticed: Noticed::Question,
                ..noticed("a-question", at(2, 1), Some("k7q2"))
            },
        ];
        leave_out_launched(&mut found, log);
        let left: Vec<&str> = found.iter().map(|helper| &*helper.key).collect();
        assert_eq!(
            left,
            [
                "of-the-coordinator",
                "of-the-builder",
                "on-another-item",
                "beside-a-subagent",
                "on-another-host",
                "a-question",
            ]
        );
    }

    #[test]
    fn an_item_is_named_only_by_a_whole_word_and_only_when_it_is_the_one() {
        let item = |id: &str, label: &str| Item {
            state: ItemState::Open,
            label: label.to_owned(),
            id: id.to_owned(),
        };
        let items = [item("k7q2", "Build the desk."), item("tax1", "Taxes")];
        assert_eq!(item_named("Build item k7q2.", &items), Some("k7q2"));
        assert_eq!(
            item_named("read items/04-the-tax-tax1.md", &items),
            Some("tax1")
        );
        assert_eq!(item_named("compare k7q2 with tax1", &items), None);
        assert_eq!(item_named("the taxi1 and ak7q2", &items), None);
    }

    #[test]
    fn an_item_is_named_by_its_whole_title_too() {
        let item = |id: &str, label: &str| Item {
            state: ItemState::Open,
            label: label.to_owned(),
            id: id.to_owned(),
        };
        let items = [
            item("aa11", "Fix the login."),
            item("bb22", "2. Fix the login on phones."),
            item("cc33", "Taxes"),
        ];
        let named = |text| item_named(text, &items);
        assert_eq!(named("Item 1, fix the login: read it"), Some("aa11"));
        assert_eq!(named("Fix the login on phones, then stop"), Some("bb22"));
        assert_eq!(named("look at the login"), None);
        assert_eq!(named("explain the taxes"), None);
        assert_eq!(named("Fix the login on phones, not cc33"), Some("cc33"));
    }

    #[test]
    fn a_long_task_is_cut_and_an_empty_one_is_none() {
        assert_eq!(task_line(" \n "), None);
        assert_eq!(task_line("One\ntwo").as_deref(), Some("One two"));
        let told = task_line("Use password=hunter2secret99 to look").expect("a task");
        assert!(!told.contains("hunter2secret99"), "{told}");
        let long = task_line(&"å".repeat(500)).expect("a task");
        assert_eq!(long.chars().count(), 201);
    }
}
