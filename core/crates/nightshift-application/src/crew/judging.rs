//! The judging of an item's competition on disk: the candidates on offer at their branches' last
//! commits, what a Judge is told to run, the steps the timeline replays, and the question that
//! puts the final choice to the owner.

use crate::system::fs::OnDisk as _;
use std::collections::BTreeMap;

use nightshift_domain::competition::{self as plan, Verdict};
use nightshift_domain::decision::{self, State};
use nightshift_domain::events::{Event, Kind};
use nightshift_domain::judging::{
    listed, Ballot, Candidates, Change, Judging, Outcome, Revisions, Strategy,
};
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::{judging_words, punch, record};
use serde_json::{json, Map, Value};

use crate::checkout::checkouts;
use crate::checkout::git;
use crate::crew::competition::{self, agents};
use crate::project::site::Site;
use crate::record::decisions;
use crate::record::named_files;
use crate::record::record_files;
use crate::shift::events;

/// What the stream a competition's steps are written to opens with.
pub const STREAM: &str = "competition";

/// What the agent `agent` committed, when a branch of its is there and holds a commit of its own:
/// the last commit in each repository it works in, those it left unchanged included, so a vote
/// is for the whole of it.
fn revisions(site: &Site, agent: &str) -> Result<Option<Revisions>, String> {
    let mut all = Revisions::new();
    let mut built = false;
    for own in checkouts::recorded(&site.for_shift(agent))? {
        let worktree = own.worktree;
        // The branch outlives its worktree, which is released once merged.
        let dir = if worktree.checkout.holds_folder() {
            &worktree.checkout
        } else {
            &worktree.path
        };
        let branch = format!("refs/heads/{}", worktree.branch);
        let args = ["rev-parse", "--verify", "--quiet", &branch];
        let (_, said) = git::exchange(dir, &args, b"", |code| matches!(code, 0 | 1))?;
        let tip = String::from_utf8_lossy(&said).trim().to_owned();
        if tip.is_empty() {
            return Ok(None);
        }
        built |= tip != worktree.base;
        let place = if own.repository.is_empty() {
            dir.file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned())
        } else {
            own.repository
        };
        all.insert(place, tip);
    }
    Ok(built.then_some(all))
}

/// The candidates of `item` in the shift `shift` that can win: the ones with a commit of their own,
/// each at its branch's last one.
///
/// # Errors
/// A worktree record or a branch cannot be read.
pub fn offer(site: &Site, shift: &str, item: &str) -> Result<Candidates, String> {
    let mut out = Candidates::new();
    for candidate in agents(site, shift, item, false) {
        if let Some(at) = revisions(site, &candidate.agent)? {
            out.insert(candidate.number as usize, at);
        }
    }
    Ok(out)
}

/// The Judges of `item` that are at work, or not known to have ended.
#[must_use]
pub fn at_work(site: &Site, shift: &str, item: &str) -> std::collections::BTreeSet<usize> {
    agents(site, shift, item, true)
        .into_iter()
        .filter(|j| !crate::crew::agents::surely_ended(site, &j.agent))
        .map(|j| j.number as usize)
        .collect()
}

/// The Judges of one item, as what brings their votes is said: the item in its shift, and what a
/// command repeats for a caller whose surroundings name neither, as in [`vote_command`].
#[derive(Clone, Copy)]
pub struct Asking<'a> {
    pub site: &'a Site,
    pub shift: &'a str,
    pub item: &'a str,
    pub reach: &'a str,
}

impl<'a> Asking<'a> {
    /// The Judges of `item` as a caller is told whose surroundings name its project and its shift.
    #[must_use]
    pub fn of(site: &'a Site, shift: &'a str, item: &'a str) -> Self {
        Self {
            site,
            shift,
            item,
            reach: "",
        }
    }

    /// What starts the Judges that owe a vote, as a clause: at once, once the Builders at work have
    /// ended, or without the candidates nobody built.
    #[must_use]
    pub fn again(&self) -> String {
        let Self {
            site,
            shift,
            item,
            reach,
        } = self;
        let left = competition::left(site, shift, item, &crate::shift::punch_file::text(site));
        let command = format!("ns competition start --item {item}{reach}");
        let ready = if left.running.is_empty() {
            String::new()
        } else {
            format!("once Builder {} has ended, ", listed(&left.running))
        };
        if left.unstarted.is_empty() {
            return format!("{ready}`{command} --judges`");
        }
        format!(
            "{ready}`{command} --judges --without {} --why \"<reason>\"`, which goes on without candidate {}, whose Builder never started; `{command}` tries to start it first",
            joined(&left.unstarted),
            listed(&left.unstarted)
        )
    }

    /// Who the count waits for, and how to go on: a Judge at work votes itself, and one that never
    /// started is started again or gone on without.
    #[must_use]
    pub fn still_to_come(
        &self,
        judging: &Judging,
        running: &std::collections::BTreeSet<usize>,
    ) -> String {
        let Self { item, reach, .. } = self;
        let (working, owed): (Vec<usize>, Vec<usize>) = judging
            .waiting(running)
            .into_iter()
            .partition(|n| running.contains(n));
        let mut out = Vec::new();
        if !working.is_empty() {
            out.push(format!("still at work: Judge {}; carry on with other items, the last vote runs the count, and once they have ended so does `ns competition count --item {item}{reach}`", listed(&working)));
        }
        if !owed.is_empty() {
            out.push(format!("never started on these candidates: Judge {}; start them with {}. To go on without their votes: `ns competition count --item {item}{reach} --without {} --why \"<reason>\"`", listed(&owed), self.again(), joined(&owed)));
        }
        out.join(". ")
    }

    /// What is said of a candidate that was taken and has commits nobody judged, in place of
    /// merging it.
    #[must_use]
    pub fn unexamined(&self, candidates: &[usize]) -> String {
        format!("candidate {} has new commits since it was taken, which no ballot examined: merge nothing yet; ask the Judges again with {}", listed(candidates), self.again())
    }
}

/// Numbers as an option takes them.
fn joined(numbers: &[usize]) -> String {
    numbers
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The options that name a project and a shift to a command whose surroundings do not.
#[must_use]
pub fn reach(project: &std::path::Path, shift: &str) -> String {
    format!(" --project \"{}\" --shift {shift}", project.display())
}

/// The command Judge `judge` votes with, its choice and its reasons left to fill in; `reach` is
/// empty for an agent whose surroundings name its project.
#[must_use]
pub fn vote_command(
    item: &str,
    judge: usize,
    strategy: Strategy,
    on_offer: &Candidates,
    reach: &str,
) -> String {
    let choice = match strategy {
        Strategy::Coordinator => "--candidate <n> [--with <n,n>]".to_owned(),
        Strategy::Majority => "--candidate <n>".to_owned(),
        Strategy::Ranked => {
            let places = vec!["<n>"; on_offer.len().max(1)];
            format!("--ranking {}", places.join(","))
        }
    };
    format!(
        "ns competition vote --item {item}{reach} --judge {judge} {choice} --examined {} --why \"<your reasons>\"",
        judging_words::examined(on_offer)
    )
}

/// How Judge `judge` of the item `item` gives its word, as its prompt and its notice say it.
#[must_use]
pub fn orders(site: &Site, shift: &str, item: &str, judge: u32) -> String {
    let strategy = punch::items(&crate::shift::punch_file::text(site))
        .into_iter()
        .find(|i| i.id == item)
        .and_then(|i| plan::of_label(&crate::shift::punch_file::text(site), &i.label))
        .and_then(|p| p.judging.ok())
        .unwrap_or_default();
    let what = match strategy {
        Strategy::Coordinator => "Recommend one candidate",
        Strategy::Majority => "Vote for one candidate",
        Strategy::Ranked => "Rank every candidate listed there once, the best first,",
    };
    let on_offer = offer(site, shift, item).unwrap_or_else(|e| {
        eprintln!("nightshift: the candidates of item {item} were not read: {e}");
        Candidates::new()
    });
    // A subagent shares the surroundings of the session that started it, which name the shift.
    let agent = agent_name(shift, AgentRole::Judge(judge), item);
    let reach = crate::crew::agents::subagent(site, &agent)
        .map_or_default(|_| reach(site.workspace(), &agent));
    format!(
        "Judge what each candidate's branch holds at the commit `ns competition show --item {item}{reach}` lists. {what} with `{}`. When the vote is refused, do what the repair line says and vote again; it is recorded when the command says ok.",
        vote_command(item, judge as usize, strategy, &on_offer, &reach)
    )
}

/// The steps of one item's competition, as the timeline replays them: one event each, in an order
/// of their own, since several can fall in one second.
pub struct Steps<'a> {
    site: &'a Site,
    item: &'a str,
    label: &'a str,
    told: Vec<Value>,
    /// How many of them the events hold.
    written: usize,
}

/// One step as the timeline tells it: when, at which item, and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub id: String,
    /// UNIX seconds.
    pub at: i64,
    pub item: String,
    pub data: Map<String, Value>,
}

const ITEM: &str = "itemId";

/// The steps of every competition whose events are in the folder `dir`, in the order they happened.
#[must_use]
pub fn steps_in(dir: &std::path::Path) -> Vec<Told> {
    let told = |event: Event| {
        let mut data = event.data;
        let item = data.shift_remove(ITEM)?.as_str()?.to_owned();
        Some(Told {
            id: event.id,
            at: event.at,
            item,
            data,
        })
    };
    events::read_streams(dir, STREAM)
        .events
        .into_iter()
        .filter(|e| e.kind == Kind::Competition)
        .filter_map(told)
        .collect()
}

impl<'a> Steps<'a> {
    #[must_use]
    pub fn of(site: &'a Site, item: &'a str, label: &'a str) -> Self {
        let told: Vec<Value> = site.path("events").map_or_default(|dir| {
            steps_in(&dir)
                .into_iter()
                .filter(|t| t.item == item)
                .map(|t| Value::Object(t.data))
                .collect()
        });
        Self {
            site,
            item,
            label,
            written: told.len(),
            told,
        }
    }

    fn tell(&mut self, data: &Value) {
        self.told.push(data.clone());
    }

    /// Append what was told since to the shift's events, once the record holds it.
    pub fn write(&mut self) {
        let writer = events::writer(STREAM);
        for (place, data) in self.told.iter().enumerate().skip(self.written) {
            let Value::Object(mut held) = data.clone() else {
                continue;
            };
            held.insert(ITEM.to_owned(), self.item.into());
            let own = crate::record::ids::random_hex(8);
            let id = format!("{STREAM}-{}-{place:05}-{own}", self.item);
            let note = events::Note {
                kind: Kind::Competition,
                worker: "",
                item: self.label,
                reason: "",
                data: held,
            };
            // The record holds the same facts, so a step the log did not take stops nothing.
            if let Err(e) = events::append_as(self.site, &writer, note, Some(id)) {
                eprintln!(
                    "nightshift: a step of item {}'s competition was not recorded: {e}",
                    self.item
                );
            }
        }
        self.written = self.told.len();
    }

    fn step(&mut self, step: &Value) {
        self.tell(&json!({ "kind": "competition-step", "step": step }));
    }

    fn last_of(&self, kind: &str) -> Option<&Value> {
        self.told.iter().rev().find(|t| t["kind"] == kind)
    }

    /// The competition's candidates, Judges and strategy, unless that is what was last told.
    pub fn open(&mut self, strategy: Strategy, candidates: usize, judges: usize) {
        let all = |n: usize| (1..=n).collect::<Vec<_>>();
        let data = json!({
            "kind": "competition",
            "strategy": strategy.key(),
            "candidates": all(candidates),
            "judges": all(judges),
        });
        if self.last_of("competition") != Some(&data) {
            self.tell(&data);
        }
    }

    /// Where each candidate was last presented, revised or withdrawn.
    fn presented(&self) -> BTreeMap<u64, &Value> {
        self.told
            .iter()
            .map(|t| &t["step"])
            .filter_map(|s| Some((s["candidate"].as_u64()?, s)))
            .collect()
    }

    /// The candidates that were presented to the Judges and moved on since.
    pub fn changed(&mut self, changes: &[Change], now: &Candidates) {
        for change in changes {
            let (kind, n) = match change {
                Change::Joined(_) => continue,
                Change::Revised(n) => ("revised", *n),
                Change::Withdrawn(n) => ("withdrawn", *n),
            };
            let mut step = json!({ "kind": kind, "candidate": n });
            if let Some(at) = now.get(&n) {
                step["revisions"] = json!(at);
            }
            self.step(&step);
        }
    }

    /// The candidates nobody built, which the Coordinator goes on without.
    pub fn without_candidates(&mut self, gone: &[usize]) {
        for n in gone {
            let step = json!({ "kind": "withdrawn", "candidate": n });
            if self.presented().get(&(*n as u64)) != Some(&&step) {
                self.step(&step);
            }
        }
    }

    /// The Judges whose vote the Coordinator goes on without.
    pub fn without_judges(&mut self, gone: &[usize]) {
        for n in gone {
            self.step(&json!({ "kind": "withoutJudge", "judge": n }));
        }
    }

    /// Every candidate on offer is before the Judges; one that already was is told once.
    pub fn present(&mut self, offer: &Candidates) {
        for (n, at) in offer {
            let step = json!({ "kind": "presented", "candidate": n, "revisions": at });
            if self.presented().get(&(*n as u64)) != Some(&&step) {
                self.step(&step);
            }
        }
    }

    pub fn ballot(&mut self, ballot: &Ballot) {
        self.step(&json!({ "kind": "ballot", "ballot": ballot.to_json() }));
    }

    /// The count, unless it is the last one told and nothing it follows from came after it.
    pub fn counted(&mut self, outcome: &Outcome) {
        let step = json!({ "kind": "counted", "outcome": outcome.to_json() });
        let said = |s: &&Value| !matches!(s["kind"].as_str(), Some("recommended" | "verdict"));
        let last = self.told.iter().rev().map(|t| &t["step"]).find(said);
        if last != Some(&step) {
            self.step(&step);
        }
    }

    /// A verdict, as `by` gave it: `vote`, `coordinator` or `owner`.
    pub fn verdict(&mut self, verdict: &Verdict, by: &str) {
        let kind = match verdict.standing {
            plan::Standing::Chosen => "verdict",
            plan::Standing::Recommended => "recommended",
        };
        let choice = json!({ "by": by, "winner": verdict.take, "parts": verdict.with });
        self.step(&json!({ "kind": kind, "choice": choice }));
    }
}

/// The title of the question that puts an item's final choice to the owner.
fn question(item: &str) -> String {
    format!("Which candidate of item {item} to take")
}

/// The files of the question, oldest first, each with its text.
fn asked(site: &Site, item: &str) -> Vec<(std::path::PathBuf, String)> {
    let title = question(item);
    let mut all: Vec<_> = site
        .path("parked")
        .map_or_default(|dir| named_files::files(&dir))
        .into_iter()
        .map(|f| {
            let text = record_files::shown(&f);
            (f, text)
        })
        .filter(|(_, text)| decision::title(text) == title)
        .collect();
    all.sort_by_key(|(_, text)| record::get(text, "created"));
    all
}

/// What the owner answered to the question, once they have: the decision's id and the answer.
#[must_use]
pub fn answered(site: &Site, item: &str) -> Option<(String, String)> {
    let (file, text) = asked(site, item).pop()?;
    // An answer written into the words of the question counts, as everywhere else.
    let state = decision::standing(&text);
    if matches!(state, State::Open | State::Ignored) {
        return None;
    }
    let status = state.word().to_owned();
    let said = Some(decision::said_in(&text))
        .filter(|said| !said.is_empty())
        .unwrap_or_else(|| decision::answered_in(&text).1);
    let id = decision::file_id(&file.file_name()?.to_string_lossy()).unwrap_or_default();
    Some((
        id,
        if said.is_empty() {
            status
        } else {
            format!("{status}, {said}")
        },
    ))
}

fn failed(e: decisions::StoreError) -> String {
    match e {
        decisions::StoreError::Kept => "two open decisions ask it".to_owned(),
        decisions::StoreError::Failed(why) => why,
    }
}

/// Text inside a decision's one line, where ` · ` parts it and can end it with an answer.
fn inside(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(decision::SEPARATOR, ", ")
}

/// Put the final choice to the owner, once, with `recommended` as what stands when no answer comes.
/// One already open with another recommendation gives way to it.
///
/// # Errors
/// The decision could not be written.
pub fn ask(site: &Site, item: &str, label: &str, recommended: &Verdict) -> Result<(), String> {
    let what = if recommended.with.is_empty() {
        format!("candidate {}", recommended.take)
    } else {
        format!(
            "candidate {} with parts of {}",
            recommended.take,
            listed(&recommended.with)
        )
    };
    let bullet = format!(
        "- {} · {} Recommended by {}: {what}. Approve to take it, answer with another candidate's number, or choose on the shift's page.\n  Default: take {what}.",
        question(item),
        inside(&recommended.why),
        inside(&recommended.by)
    );
    let says = decision::parse(&bullet).rest;
    if asked(site, item)
        .last()
        .is_some_and(|(_, text)| decision::prose(text).starts_with(&says))
    {
        return Ok(());
    }
    withdraw(site, item)?;
    decisions::park_about(site, label, &bullet).map_err(failed)
}

/// Close the open question, its recommendation no longer what is asked.
///
/// # Errors
/// The decision could not be written.
pub fn withdraw(site: &Site, item: &str) -> Result<(), String> {
    close(
        site,
        item,
        "The candidates or the recommendation changed · ignored",
    )
}

/// Close the open question with the owner's choice.
///
/// # Errors
/// The decision could not be written.
pub fn chose(site: &Site, item: &str, taken: usize) -> Result<(), String> {
    close(
        site,
        item,
        &format!("Candidate {taken} was chosen · answered by the person"),
    )
}

fn close(site: &Site, item: &str, words: &str) -> Result<(), String> {
    let open = |(_, text): &(_, String)| decision::standing(text).is_open();
    if !asked(site, item).iter().any(open) {
        return Ok(());
    }
    decisions::park(site, &format!("- {} · {words}", question(item))).map_err(failed)
}

/// What the shift is told of an item's judging: that it can be counted, that it waits for a Judge
/// that never started, or that the owner answered.
/// With a key that names the news, so it is told once.
pub(crate) fn news(
    site: &Site,
    shift: &str,
    item: &str,
    judging: &Judging,
    last: Option<&Verdict>,
) -> Option<(String, String)> {
    if judging.settled.is_some() {
        return None;
    }
    let running = at_work(site, shift, item);
    let waiting = judging.waiting(&running);
    if waiting.iter().any(|n| running.contains(n)) {
        return None;
    }
    if !waiting.is_empty() {
        return Some((
            format!(
                "{item} waits {} {}",
                judging.ballots.len(),
                listed(&waiting)
            ),
            format!(
                "competition: the count of item {item} waits, {}.",
                Asking::of(site, shift, item).still_to_come(judging, &running)
            ),
        ));
    }
    if judging.owner_decides && last.is_some_and(|v| !v.by.starts_with("judge ")) {
        let (id, said) = answered(site, item)?;
        return Some((
            format!("{item} answered {id}"),
            format!("competition: the owner answered {} ({said}): record it with `ns competition judge --item {item} --candidate <n> --by \"the person\" --why \"<their words>\"`.", question(item).to_lowercase()),
        ));
    }
    Some((
        format!("{item} judged {}", judging.ballots.len()),
        format!("competition: every Judge of item {item} has voted or ended: run `ns competition count --item {item}` and do what it says."),
    ))
}
