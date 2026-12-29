//! An item's competition on disk: the Builders of its candidates, each candidate's own account,
//! and the record of every candidate and verdict, `competition.md` in the receipt's own folder.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::competition::{self, Candidate, Record};
use nightshift_domain::judging::Authority;
use nightshift_domain::shift_records::AgentRole;

use crate::crew::agents;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

/// The record's file name inside a receipt's folder.
pub const FILE: &str = "competition.md";
/// The folder inside a receipt's folder that holds each candidate's own account.
pub const FOLDER: &str = "candidates";
/// What the name of a candidate's account opens with, before its number.
pub const CANDIDATE: &str = "candidate-";
/// Where a shift notes the verdicts it was already told about.
pub const TOLD: &str = "competition-told";

/// The competition record of the item whose receipt is `base`, in the site's shift.
#[must_use]
pub fn file(site: &Site, base: &str) -> PathBuf {
    crate::receipt::receipts::dir(site).join(base).join(FILE)
}

/// Where the Builder of candidate `number` writes its own account, relative to the receipt's folder.
#[must_use]
pub fn account_name(number: u32) -> String {
    format!("{FOLDER}/{CANDIDATE}{number}.md")
}

/// The file the Builder of candidate `number` writes its own account to, for the item whose
/// receipt is `base`.
#[must_use]
pub fn account(site: &Site, base: &str, number: u32) -> PathBuf {
    crate::receipt::receipts::dir(site)
        .join(base)
        .join(account_name(number))
}

/// The record a file holds; an empty one for a file that is not there, and one that says it is
/// damaged for a file that cannot be read.
#[must_use]
pub fn load(file: &Path) -> Record {
    if !is_plain_file(file) {
        return Record::default();
    }
    match crate::system::write::text_to_change(file) {
        Ok(text) => competition::parse(&text),
        Err(e) => Record {
            damaged: Some(e.to_string()),
            ..Record::default()
        },
    }
}

/// Write the record under the item's label.
///
/// # Errors
/// The folder cannot be made or the file written.
pub fn save(file: &Path, label: &str, record: &Record) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::system::write::replace(file, &competition::render(label, record))
}

/// The role, parent and item of the site's own shift, when it is an agent of some kind.
#[must_use]
pub fn role_of(site: &Site) -> Option<(AgentRole, String, String)> {
    let run = site.selected_shift()?;
    let layout = site.layout();
    let parent = layout.agent_field(&run, "parent")?;
    let item = layout.agent_field(&run, "item")?;
    let role = layout
        .agent_field(&run, "role")
        .map_or(Some(AgentRole::Builder), |r| AgentRole::from_word(&r))?;
    Some((role, parent, item))
}

/// How one agent of a competition stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Running,
    Ended,
    /// Its process is gone and it has not ended: stopped, or failed.
    Stopped,
}

impl AgentState {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ended => "ended",
            Self::Stopped => "stopped",
        }
    }
}

/// One agent of a competition as it stands now: a candidate's Builder, or a Judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentNow {
    pub number: u32,
    /// Its name, as `--shift` takes it.
    pub agent: String,
    pub seat: String,
    pub state: AgentState,
    pub branch: String,
}

impl AgentNow {
    /// The commits on its branch, empty when its worktree cannot be read, and whether it holds
    /// changes that are not committed. Git is asked in each of its repositories.
    #[must_use]
    pub fn work(&self, site: &Site) -> (String, bool) {
        agents::commits(site, &self.agent).unwrap_or_default()
    }
}

fn agent_state(site: &Site, agent: &str) -> AgentState {
    let ended = site
        .for_shift(agent)
        .path("ended")
        .is_some_and(|e| is_plain_file(&e));
    if ended {
        AgentState::Ended
    } else if agents::running(site, agent) {
        AgentState::Running
    } else {
        AgentState::Stopped
    }
}

/// The candidates of `item` in the shift `parent` that have an agent, in number order: the Builders of its
/// candidates,
/// or with `judges` the models that judge them.
#[must_use]
pub fn agents(site: &Site, parent: &str, item: &str, judges: bool) -> Vec<AgentNow> {
    let layout = site.layout();
    let mut out: Vec<AgentNow> = agents::of(site, parent)
        .into_iter()
        .filter(|h| layout.agent_field(h, "item").as_deref() == Some(item))
        .filter_map(|h| {
            let role = AgentRole::from_word(&layout.agent_field(&h, "role")?)?;
            let ((AgentRole::Candidate(number), false) | (AgentRole::Judge(number), true)) =
                (role, judges)
            else {
                return None;
            };
            Some(AgentNow {
                number,
                seat: layout.agent_field(&h, "seat").unwrap_or_default(),
                state: agent_state(site, &h),
                branch: agents::branch(site, &h).unwrap_or_default(),
                agent: h,
            })
        })
        .collect();
    out.sort_by_key(|l| l.number);
    out
}

/// The candidates as the record keeps them: each candidate's seat, agent, branch and commits, how it
/// ended, and its own account when it wrote one.
#[must_use]
pub fn snapshot(site: &Site, parent: &str, item: &str, base: &str) -> Vec<Candidate> {
    agents(site, parent, item, false)
        .into_iter()
        .map(|l| Candidate {
            number: l.number as usize,
            commits: l.work(site).0,
            seat: l.seat,
            agent: l.agent,
            branch: l.branch,
            state: l.state.word().to_owned(),
            account: if is_plain_file(&account(site, base, l.number)) {
                account_name(l.number)
            } else {
                String::new()
            },
        })
        .collect()
}

/// Where a shift notes the candidates whose Builder did not start.
const UNSTARTED: &str = "competition-unstarted";

/// The note of a start that failed: a line for each, the item, the candidate and the seat its line
/// names. Another seat there is another try.
fn unstarted_file(site: &Site) -> Option<PathBuf> {
    site.path("armed")
        .and_then(|armed| armed.parent().map(|dir| dir.join(UNSTARTED)))
}

fn unstarted_line(item: &str, candidate: usize, seat: &str) -> String {
    format!("{item}\t{candidate}\t{}", seat.trim())
}

/// Note whether the Builder of `candidate` `started` on the seat its line names.
///
/// # Errors
/// The note could not be written.
pub fn note_start(
    site: &Site,
    item: &str,
    candidate: usize,
    seat: &str,
    started: bool,
) -> std::io::Result<()> {
    let Some(file) = unstarted_file(site) else {
        return Ok(());
    };
    let before = crate::system::write::text_to_change(&file)?;
    let of_it = format!("{item}\t{candidate}\t");
    let mut lines: Vec<String> = before
        .lines()
        .filter(|l| !l.starts_with(&of_it))
        .map(str::to_owned)
        .collect();
    if !started {
        lines.push(unstarted_line(item, candidate, seat));
    }
    let next = lines.iter().fold(String::new(), |all, l| all + l + "\n");
    if next == before {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::system::write::replace(&file, &next)
}

/// The candidates of a competition that are not done, as they stand now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Left {
    /// Their Builders are at work.
    pub running: Vec<usize>,
    /// No Builder of theirs ever started, and the Coordinator did not go on without them.
    pub unstarted: Vec<usize>,
    /// Those of `unstarted` that could start now: their turn has come, the last try on their seat
    /// did not fail, and nobody has chosen yet.
    pub startable: Vec<usize>,
}

/// What is left to build in the competition of `item`, an item of the list `punch`.
#[must_use]
pub fn left(site: &Site, shift: &str, item: &str, punch: &str) -> Left {
    let listed = nightshift_domain::punch::items(punch);
    let Some((nth, found)) = listed.iter().enumerate().find(|(_, i)| i.id == item) else {
        return Left::default();
    };
    if !nightshift_domain::punch::item_is_open_work(punch, nth, found) {
        return Left::default();
    }
    let Some(plan) = competition::of_label(punch, &found.label) else {
        return Left::default();
    };
    let label = found.label.clone();
    let base = crate::receipt::receipts::base(site, &label, Some(item));
    let record = load(&file(site, &base));
    let gone_on = |n: &usize| {
        record
            .judging
            .as_ref()
            .is_some_and(|j| j.unbuilt.contains_key(n))
    };
    let builders = agents(site, shift, item, false);
    let running: Vec<usize> = builders
        .iter()
        .filter(|b| b.state == AgentState::Running)
        .map(|b| b.number as usize)
        .collect();
    let unstarted: Vec<usize> = (1..=plan.count)
        .filter(|n| !builders.iter().any(|b| b.number as usize == *n) && !gone_on(n))
        .collect();
    let failed = unstarted_file(site)
        .and_then(|f| fs::read_to_string(f).ok())
        .unwrap_or_default();
    let can = |n: &&usize| {
        let seat = plan.seats.get(**n - 1).map_or("", String::as_str);
        let tried = unstarted_line(item, **n, seat);
        !failed.lines().any(|l| l == tried)
    };
    let turn = record.chosen().is_none() && running.len() < plan.pace.at_once(plan.count);
    Left {
        startable: unstarted
            .iter()
            .filter(|_| turn)
            .filter(can)
            .copied()
            .collect(),
        running,
        unstarted,
    }
}

/// What there is to say of one item's judging, with the key it is noted under; `None` when there is
/// nothing, or `told` holds it.
fn news_of(
    site: &Site,
    text: &str,
    item: &nightshift_domain::punch::Item,
    told: &str,
) -> Option<(String, String)> {
    if item.id.is_empty() || competition::of_label(text, &item.label).is_none() {
        return None;
    }
    let base = crate::receipt::receipts::base(site, &item.label, Some(&item.id));
    let record = load(&file(site, &base));
    if let Some(judging) = record.judging.as_ref().filter(|j| {
        j.settled.is_none()
            && nightshift_domain::punch::items(text)
                .iter()
                .enumerate()
                .any(|(nth, i)| {
                    i.id == item.id && nightshift_domain::punch::item_is_open_work(text, nth, i)
                })
    }) {
        let shift = site.selected_shift().unwrap_or_default();
        return crate::crew::judging::news(site, &shift, &item.id, judging, record.verdicts.last());
    }
    let verdict = record.chosen()?;
    let voted = record
        .judging
        .as_ref()
        .and_then(|j| j.settled.as_ref())
        .is_some_and(|s| s.by == Authority::Verdict);
    if !voted && !verdict.by.contains("person") {
        return None;
    }
    let key = format!("{} {} {}", item.id, verdict.at, verdict.take);
    if told.lines().any(|l| l == key) {
        return None;
    }
    let shift = site.selected_shift().unwrap_or_default();
    let moved = match crate::crew::judging::offer(site, &shift, &item.id) {
        Ok(now) => record
            .judging
            .as_ref()
            .map_or_default(|j| j.unexamined(&now)),
        Err(e) => {
            // Said once the candidates can be read, so nobody is told to merge unread commits.
            eprintln!(
                "nightshift: the candidates of item {} were not read: {e}",
                item.id
            );
            return None;
        }
    };
    if !moved.is_empty() {
        let words = crate::crew::judging::Asking::of(site, &shift, &item.id).unexamined(&moved);
        return Some((
            format!("{key} unexamined"),
            format!("competition: item {}: {words}.", item.id),
        ));
    }
    Some((
        key,
        format!(
            "competition: {} Item {} ({}): merge that candidate's branch, run the item's gates, and finish the item; `ns competition show --item {}` lists the branches.",
            verdict.sentence(),
            item.label,
            item.id,
            item.id
        ),
    ))
}

/// What the shift is told about the judging of its items, each thing once: which candidate a vote
/// or a person took, that the Judges are done, and what the owner answered. The note of what was told sits
/// with the shift's own runtime
/// files.
#[must_use]
pub fn notice(site: &Site) -> String {
    let Some(told_file) = site
        .path("armed")
        .and_then(|armed| armed.parent().map(|dir| dir.join(TOLD)))
    else {
        return String::new();
    };
    let Some(text) = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
    else {
        return String::new();
    };
    let told = fs::read_to_string(&told_file).unwrap_or_default();
    let mut next = told.clone();
    let mut lines = Vec::new();
    for item in nightshift_domain::punch::items(&text) {
        let Some((key, line)) = news_of(site, &text, &item, &told) else {
            continue;
        };
        if !told.lines().any(|l| l == key) {
            next.push_str(&key);
            next.push('\n');
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    if let Err(e) = crate::system::write::replace(&told_file, &next) {
        // Said again at the next pulse rather than said and not noted.
        eprintln!(
            "nightshift: the verdicts told to the shift were not noted in {}: {e}",
            told_file.display()
        );
    }
    lines.join("\n")
}
