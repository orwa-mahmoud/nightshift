//! What is said when a word names nothing in a list Nightshift knows: that there is none of that
//! name, and the ones there are. Every command and every request of the app says it this way.

use std::fmt::Display;

/// The most names one refusal lists; it says how many more there are.
const LISTED: usize = 60;
/// The most characters of a title a refusal shows beside an id.
const TITLE_SHOWN: usize = 60;

/// `id` with what it is called, cut to one short line, as a refusal lists it.
#[must_use]
pub fn titled(id: &str, title: &str) -> String {
    let title = title.trim();
    let line = title.lines().next().unwrap_or_default();
    let shown: String = line.chars().take(TITLE_SHOWN).collect();
    let cut = if shown.len() < title.len() { "…" } else { "" };
    format!("{id} ({}{cut})", shown.trim_end())
}

/// The names like `said` among `names`, whose parts `between` separates: the ones that hold it,
/// else the ones that hold its last part, else the ones that share its first.
#[must_use]
pub fn alike<'a>(said: &str, names: &[&'a str], between: char) -> Vec<&'a str> {
    let said = said.to_lowercase();
    let last = said.rsplit(between).next().unwrap_or_default();
    let first = said
        .split_once(between)
        .map(|(first, _)| format!("{first}{between}"));
    [said.as_str(), last, first.as_deref().unwrap_or_default()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| holding(part, names))
        .find(|held| !held.is_empty())
        .unwrap_or_default()
}

/// The names that hold `part`, which is in small letters.
fn holding<'a>(part: &str, names: &[&'a str]) -> Vec<&'a str> {
    let mut held = names.to_vec();
    held.retain(|name| name.to_lowercase().contains(part));
    held
}

/// One known list, in the words a refusal uses for what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    one: &'static str,
    all: &'static str,
    /// Why there may be nothing to list, and what to do then; empty for a list that always holds
    /// something.
    none: &'static str,
}

impl Kind {
    const fn new(one: &'static str, all: &'static str, none: &'static str) -> Self {
        Self { one, all, none }
    }

    /// A list that always holds something.
    const fn fixed(one: &'static str, all: &'static str) -> Self {
        Self::new(one, all, "")
    }

    /// That none of `have` is named `said`, and the ones there are.
    #[must_use]
    pub fn refusal<T: Display>(self, said: &str, have: impl IntoIterator<Item = T>) -> String {
        let have: Vec<String> = have.into_iter().map(|one| one.to_string()).collect();
        let Self { one, all, none } = self;
        let refused = if said.trim().is_empty() {
            format!("no {one} is named")
        } else {
            format!("there is no {one} named {said}")
        };
        if have.is_empty() && none.is_empty() {
            return refused;
        }
        if have.is_empty() {
            return format!("{refused}: {none}");
        }
        let listed = have[..have.len().min(LISTED)].join(", ");
        let more = match have.len().saturating_sub(LISTED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        format!("{refused}; {all}: {listed}{more}")
    }
}

pub const AGENT: Kind = Kind::fixed("agent", "agents");
pub const SHIFT: Kind = Kind::new(
    "shift",
    "shifts",
    "there are no shifts yet; start a plan first",
);
pub const LIVE_SHIFT: Kind = Kind::new(
    "live shift",
    "live shifts",
    "no shift is at work; start a plan first",
);
pub const PLAN: Kind = Kind::new(
    "waiting plan",
    "plans",
    "no plan waits yet; make a plan first",
);
pub const ITEM: Kind = Kind::new("item", "items", "the list has no items yet; add one first");
pub const OPEN_ITEM: Kind = Kind::new(
    "open item",
    "open items",
    "every item is done or stopped; add one, or open one again",
);
/// A candidate of an item's competition, by its number.
pub const CANDIDATE: Kind = Kind::new("candidate", "candidates", "none has been built yet");
/// A Judge of an item's competition, by its number.
pub const JUDGE: Kind = Kind::new("Judge", "Judges", "the item names no Judge");
/// One of the agents that take over from another, by its place in their list.
pub const FALLBACK: Kind = Kind::new("fallback", "fallbacks", "the list names none yet");
/// One of the agents a plan's shift may use as Builders, by its place in their list.
pub const BUILDER_ENTRY: Kind = Kind::new(
    "Builder entry",
    "Builder entries",
    "the plan names no Builders yet",
);
/// A review of an item, by its number.
pub const REVIEW: Kind = Kind::new("review", "reviews", "none has been started yet");
/// A finding of one review, by its number.
pub const REVIEW_FINDING: Kind = Kind::new("finding", "findings", "the review found nothing");
/// A record of the findings ledger.
pub const LEDGER_FINDING: Kind =
    Kind::new("finding", "findings", "the ledger holds none yet; append one first");
/// A baseline of the findings ledger, which later findings are compared with.
pub const BASELINE: Kind = Kind::new(
    "baseline record",
    "baseline records",
    "the ledger holds none yet; append one first",
);
/// A comment on an item's receipt.
pub const COMMENT: Kind = Kind::new("comment", "comments", "nobody has commented yet");
/// A repository of the workspace where an agent changed something.
pub const WORKED_REPOSITORY: Kind = Kind::new(
    "repository with work",
    "repositories with work",
    "nothing was changed in any",
);
/// A planning record an earlier layout kept outside its plan's folder.
pub const OLDER_RECORD: Kind = Kind::new(
    "older planning record",
    "older planning records",
    "none waits to be filed",
);
/// A member's settings, `settings/<name>.json`.
pub const MEMBER_SETTINGS: Kind = Kind::new(
    "member settings file",
    "member settings",
    "settings/ holds none yet; add one there as <name>.json first",
);
pub const CATALOG: Kind = Kind::fixed("catalog", "catalogs");
pub const ENTRY: Kind = Kind::new(
    "entry",
    "entries",
    "the catalog holds nothing yet; add an entry first",
);
/// An entry of one folder of a catalog, the team's or a person's.
pub const FOLDER_ENTRY: Kind = Kind::new(
    "entry",
    "entries",
    "that folder holds none yet; copy an entry into it first, or hide a shipped one",
);
/// A folder of one folder of a catalog.
pub const FOLDER: Kind = Kind::new("folder", "folders", "none is there yet; make one first");
pub const DRAFT: Kind = Kind::new("draft", "drafts", "there are no drafts yet; add one first");
pub const CHARACTER: Kind = Kind::new(
    "character",
    "characters",
    "there are no characters yet; make one first",
);
pub const LIBRARY: Kind = Kind::new(
    "skill library",
    "skill libraries",
    "there are no skill libraries yet; add one first",
);
pub const SKILL: Kind = Kind::new(
    "skill",
    "skills",
    "no library holds a skill yet; add a library first",
);
pub const PRIORITY: Kind = Kind::new(
    "priority",
    "priorities",
    "there are none yet; add one to the priorities catalog first",
);
pub const TAG: Kind = Kind::new(
    "tag",
    "tags",
    "there are none yet; add one to the tags catalog first",
);
/// What a record or a shift is narrowed to by how it stands.
pub const STATE: Kind = Kind::fixed("state", "states");
pub const PROJECT: Kind = Kind::new(
    "project",
    "projects",
    "no project is set up yet; add one first",
);
pub const SCHEDULE: Kind = Kind::new(
    "schedule",
    "schedules",
    "there are no schedules yet; add one first",
);
/// One start of a schedule.
pub const RUN: Kind = Kind::new("run", "runs", "none is recorded yet");
pub const DECISION: Kind = Kind::new("decision", "open decisions", "nothing waits for an answer");
pub const FINDING: Kind = Kind::new(
    "open finding",
    "open findings",
    "no finding waits for an answer",
);
pub const ANSWER: Kind = Kind::fixed("answer", "answers");
pub const NOTICE: Kind = Kind::new("notice", "open notices", "no notice waits");
pub const ACTION: Kind = Kind::fixed("action", "actions");
pub const PHASE: Kind = Kind::fixed("phase", "phases");
pub const FORMAT: Kind = Kind::fixed("format", "formats");
/// A command of `ns`.
pub const VERB: Kind = Kind::new("command", "commands like it", "ns help lists every one");
/// A file of the state folder, by its key in the layout.
pub const STATE_KEY: Kind = Kind::new(
    "state key",
    "state keys like it",
    "ns path --list prints every one this layout has",
);
/// A signing key of the workspace's roster.
pub const SIGNING_KEY: Kind = Kind::new(
    "key",
    "keys",
    "the roster holds none yet; register one first",
);
/// An action somebody recorded, signed or not.
pub const RECORDED_ACTION: Kind = Kind::new(
    "recorded action",
    "recorded actions, the latest first",
    "this clone holds none yet",
);
/// A setting that names a template, by its full name.
pub const TEMPLATE_SETTING: Kind = Kind::fixed("template setting", "template settings");
/// A rule, a plan or a catalog entry others wrote, which binds a shift once the person accepts it.
pub const INSTRUCTION: Kind = Kind::new(
    "shared rule, plan or catalog entry",
    "shared ones",
    "Git tracks none in this project",
);
/// A setting of the rules file, by its full name.
pub const RULE: Kind = Kind::new(
    "rule",
    "rules like it",
    "write its full name, such as elevation.daemons.policy or forbiddenCommands",
);
pub const ZONE: Kind = Kind::new(
    "time zone",
    "time zones like it",
    "a time zone reads as region/city, such as America/New_York or Asia/Dubai",
);
