//! What is going on in every project and what waits for the person: the counts and links the
//! projects page shows, and the fuller answer a conversation's agent gives, which adds what Health
//! finds and puts what needs the person most first. A project that cannot be read is named, and the
//! others still answer.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::at_once;
use crate::kept::{Holding, Kept};
use crate::planning::plans::earliest_date;
use crate::project::site::Site;
use crate::project::workspace::records_folder;
use crate::rules::labels::Labels;
use crate::rules::rules_loader::{load_read_only, NoNotice, Strictness};
use crate::system::clock::recorded_at;
use crate::system::process::Processes;
use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::computer_use::Together;
use nightshift_domain::decision::State as Standing;
use nightshift_domain::draft::{Kind as DraftKind, State as DraftState};
use nightshift_domain::find::Kind;
use nightshift_domain::plan_records::{Decision, Plan};
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::{Sender, ShiftState};

use super::computer_use;
use super::contract::value;
use super::drafts::{self, Waiting};
use super::findings::{self, Listed};
use super::look_up::{
    finding_link, newest_first, newest_parked_first, plain, shift_json, unreadable,
};
use super::named_projects;
use super::projects::Summary;
use super::records;
use super::shifts::{self, Shift};
use super::{find, health, plans};

/// How many things the answer says need the person.
const MOST_PRESSING: usize = 10;

/// One project, read whole.
struct Project<'a> {
    summary: &'a Summary,
    shifts: Vec<Shift>,
    open: Vec<Decision>,
    plans: Vec<(String, String)>,
    staged: Waiting,
    findings: Vec<Listed>,
    priorities: Labels,
    settings_damaged: bool,
    /// What its shifts at work use of the computer together.
    computer: Option<Together>,
    /// When the project was made and when it last changed, as epoch seconds.
    created: Option<i64>,
    updated: Option<i64>,
}

/// The first and the last of the moments the records of a project give, its records folder's own
/// date among the first; neither where no record gives one.
fn made_and_changed(
    folder: &Path,
    shifts: &[Shift],
    plans: &[Plan],
    drafts: &[drafts::Listed],
    decisions: &[Decision],
) -> (Option<i64>, Option<i64>) {
    let mut made = vec![earliest_date(&records_folder(folder))];
    let mut changed = Vec::new();
    for shift in shifts {
        let worked = shifts::worked(shift).unwrap_or_default();
        made.push(worked.started);
        made.push(shift.ordered_on.as_deref().and_then(recorded_at));
        changed.push(worked.last.or(worked.started));
    }
    for plan in plans {
        made.push(plan.created.as_deref().and_then(utc_epoch));
        changed.push(plan.updated.as_deref().and_then(utc_epoch));
    }
    for listed in drafts {
        made.push(recorded_at(&listed.draft.created));
        changed.push(listed.updated.as_deref().and_then(utc_epoch));
    }
    for decision in decisions {
        made.push(recorded_at(&decision.created));
        changed.push(recorded_at(&decision.created).max(recorded_at(&decision.answered_at)));
    }
    let made = made.into_iter().flatten().min();
    (made, changed.into_iter().flatten().max().max(made))
}

/// Whether the project's settings file is there and cannot be used, as Start would find it.
fn settings_damaged(folder: &Path) -> Result<bool, String> {
    let site = Site::open(folder, None)
        .map_err(|e| format!("{e:?}"))?
        .of_project();
    Ok(site.path("rules").is_some_and(|file| file.holds_file())
        && load_read_only(&site, Strictness::Strict, &NoNotice).is_err())
}

impl<'a> Project<'a> {
    /// `processes` says which of those who work its shifts still run.
    fn read(summary: &'a Summary, processes: &Processes) -> Result<Self, String> {
        let folder = Path::new(&summary.path);
        let mut open =
            plans::recorded_decisions(folder).map_err(|e| unreadable(summary, "decisions", e))?;
        newest_parked_first(&mut open);
        let decided = open.clone();
        // One filed with its shift is a record of that shift; it waits for nobody.
        open.retain(|d| d.state == Standing::Open && !d.archived);
        let all =
            shifts::all_asking(folder, processes).map_err(|e| unreadable(summary, "shifts", e))?;
        let plans = plans::plans(folder).map_err(|e| unreadable(summary, "plans", e))?;
        let staged = drafts::waiting(folder).map_err(|e| unreadable(summary, "drafts", e))?;
        let (created, updated) = made_and_changed(folder, &all, &plans, &staged.drafts, &decided);
        Ok(Self {
            open,
            plans: plans.into_iter().map(|p| (p.name, p.key)).collect(),
            staged,
            created,
            updated,
            findings: findings::open_among(folder, &all)
                .map_err(|e| unreadable(summary, "snag logs", e))?,
            priorities: drafts::labels(folder)
                .map_err(|e| unreadable(summary, "labels", e))?
                .0,
            settings_damaged: settings_damaged(folder)
                .map_err(|e| unreadable(summary, "settings", e))?,
            computer: computer_use::together(folder)
                .map_err(|e| unreadable(summary, "shifts", e))?,
            shifts: newest_first(all),
            summary,
        })
    }

    fn page(&self) -> String {
        find::project_path(&self.summary.id)
    }

    fn tab(&self, tab: &str) -> String {
        format!("{}{tab}", self.page())
    }

    fn waiting(&self, kind: DraftKind) -> usize {
        self.staged
            .drafts
            .iter()
            .filter(|d| d.draft.state == DraftState::Open && d.draft.kind == kind)
            .count()
    }

    fn running(&self) -> Vec<Value> {
        self.shifts
            .iter()
            .filter(|r| r.state == ShiftState::Armed)
            .map(|r| shift_json(self.summary, r))
            .collect()
    }

    /// As the projects page shows it.
    fn card(&self) -> Value {
        let waiting: Vec<Value> = self
            .plans
            .iter()
            .map(|(name, key)| json!({ "plan": plain(name), "link": plan_link(&self.summary.id, key) }))
            .collect();
        json!({
            "projectId": self.summary.id, "project": self.summary.name, "link": self.page(),
            "running": self.running(),
            "openDecisions": { "total": self.open.len(), "link": self.tab(find::DECISIONS_TAB) },
            "draftsWaiting": {
                "drafts": self.waiting(DraftKind::Draft), "ideas": self.waiting(DraftKind::Idea),
                "orders": self.staged.orders.len(), "link": self.tab(find::DRAFTS_TAB),
            },
            "openFindings": { "total": self.findings.len(), "link": self.tab(find::FINDINGS_TAB) },
            "plansWaiting": waiting,
            "lastShift": self.shifts.iter().find(|r| r.state != ShiftState::Armed)
                .map(|r| shift_json(self.summary, r)),
            "settingsDamaged": self.settings_damaged,
            "computer": self.computer.as_ref().map(computer_use::together_json),
            "created": self.created.map(utc_text),
            "updated": self.updated.map(utc_text),
        })
    }

    /// The open drafts and ideas under each priority's name, the most urgent first, the ones with
    /// none last.
    fn drafts_by_priority(&self) -> Vec<Value> {
        let mut groups: Vec<(usize, String, usize)> = Vec::new();
        for d in self.staged.drafts.iter().map(|d| &d.draft) {
            if d.state != DraftState::Open {
                continue;
            }
            let rank = self.priorities.rank(&d.priority);
            match groups.iter_mut().find(|(_, key, _)| *key == d.priority) {
                Some((_, _, count)) => *count += 1,
                None => groups.push((rank, d.priority.clone(), 1)),
            }
        }
        groups.sort();
        groups
            .iter()
            .map(|(_, key, count)| {
                let name = if key.is_empty() {
                    "none set"
                } else {
                    self.priorities.name(key)
                };
                json!({ "priority": name, "count": count })
            })
            .collect()
    }

    /// The messages shifts left since the person last wrote to them, each with its shift.
    fn messages(&self) -> Vec<(&Shift, &str)> {
        self.shifts
            .iter()
            .filter(|r| r.archive.is_none())
            .filter_map(|r| {
                let thread = r.messages.as_ref()?;
                let unanswered = thread
                    .messages
                    .iter()
                    .rev()
                    .take_while(|(from, _, _)| *from == Sender::Worker);
                Some((r, unanswered.last()?.2.as_str()))
            })
            .collect()
    }

    fn pressing(&self, rank: usize, what: &str, why: String, link: String) -> Pressing {
        Pressing {
            rank,
            what: plain(what),
            why,
            project: self.summary.name.clone(),
            link,
        }
    }

    /// The questions left to the person: one a shift waits on first, then by priority; those with
    /// none are told together.
    fn open_questions(&self) -> Vec<Pressing> {
        let mut out = Vec::new();
        let mut unranked = 0;
        for d in &self.open {
            let link = find::highlighted(&self.tab(find::DECISIONS_TAB), Kind::Decision, &d.id);
            if d.card.is_some() {
                let why = "A shift asked this and waits for the answer".to_owned();
                out.push(self.pressing(1, &d.title, why, link));
            } else if d.priority.is_empty() {
                unranked += 1;
            } else {
                let most = self.priorities.rank(&d.priority) == 0;
                let why = format!(
                    "A decision of priority {}",
                    self.priorities.name(&d.priority)
                );
                out.push(self.pressing(if most { 2 } else { 4 }, &d.title, why, link));
            }
        }
        if unranked > 0 {
            out.push(self.pressing(
                6,
                &format!("{unranked} decisions with no priority"),
                "They wait for an answer; their defaults are in force".to_owned(),
                self.tab(find::DECISIONS_TAB),
            ));
        }
        out
    }

    /// What needs the person here, each with why.
    fn needs(&self, health: &Health) -> Vec<Pressing> {
        let mut out = Vec::new();
        for (level, text) in &health.findings {
            let (rank, why) = if *level == value("HEALTH_LEVELS", "broken") {
                (0, "Health says this is broken")
            } else {
                (7, "Health says this needs attention")
            };
            out.push(self.pressing(rank, text, why.to_owned(), self.tab(find::HEALTH_TAB)));
        }
        out.extend(self.open_questions());
        for r in self.shifts.iter().filter(|r| r.archive.is_none()) {
            let (left, halted) = (r.count(ItemState::Open), r.count(ItemState::Stopped));
            if r.standing() == ShiftState::Stopped && left + halted > 0 {
                let why = if left > 0 {
                    format!("This shift is stopped with {left} items open")
                } else {
                    format!("This shift is stopped: the {halted} items left reached their budget")
                };
                let link = find::shift_path(&self.summary.id, &r.id);
                out.push(self.pressing(3, &r.title, why, link));
            }
        }
        for (r, text) in self.messages() {
            let why = format!(
                "A message from the shift {}, not answered yet",
                plain(&r.title)
            );
            let link = find::shift_path(&self.summary.id, &r.id);
            out.push(self.pressing(3, text, why, link));
        }
        for f in &self.findings {
            let why = "A finding nobody has closed".to_owned();
            let link = finding_link(&self.summary.id, &f.found.finding.id);
            out.push(self.pressing(5, &f.found.finding.title, why, link));
        }
        out
    }
}

/// One thing that needs the person; the lower its rank, the sooner.
struct Pressing {
    rank: usize,
    what: String,
    why: String,
    /// The project it is in; several, between commas, for what is wrong in each of them.
    project: String,
    link: String,
}

/// The most pressing first, with what is wrong in several projects said once: an agent missing its
/// plugin is one thing to fix, however many projects it is seen from.
fn in_order(all: Vec<Pressing>) -> Vec<Pressing> {
    let mut out: Vec<Pressing> = Vec::new();
    for one in all {
        match out
            .iter_mut()
            .find(|p| p.rank == one.rank && p.what == one.what && p.why == one.why)
        {
            Some(same) => {
                same.project.push_str(", ");
                same.project.push_str(&one.project);
            }
            None => out.push(one),
        }
    }
    out.sort_by_key(|p| p.rank);
    out
}

/// What Health finds wrong in one project.
#[derive(Default)]
struct Health {
    /// The level and the words of each finding that is not fine.
    findings: Vec<(String, String)>,
    /// Why Doctor could not be run, when it could not.
    failed: Option<String>,
}

impl Health {
    fn of(summary: &Summary) -> Self {
        let read = health::of(summary);
        if read["state"] == json!(value("HEALTH_STATES", "failed")) {
            return Self {
                findings: Vec::new(),
                failed: Some(read["detail"].as_str().unwrap_or_default().to_owned()),
            };
        }
        let works = value("HEALTH_LEVELS", "works");
        let each = |report: &Value| -> Vec<(String, String)> {
            let found = report["findings"].as_array().cloned().unwrap_or_default();
            found
                .iter()
                .filter_map(|f| {
                    let level = f["level"].as_str()?;
                    (level != works).then(|| {
                        (
                            level.to_owned(),
                            f["text"].as_str().unwrap_or("").to_owned(),
                        )
                    })
                })
                .collect()
        };
        let mut findings: Vec<(String, String)> = read["reports"]
            .as_array()
            .map_or_default(|reports| reports.iter().flat_map(each).collect());
        // Each shift's report repeats what is wrong with the project itself.
        findings.sort();
        findings.dedup();
        Self {
            findings,
            failed: None,
        }
    }

    fn count(&self, level: &str) -> usize {
        let word = value("HEALTH_LEVELS", level);
        self.findings.iter().filter(|(l, _)| l == word).count()
    }
}

fn plan_link(project: &str, key: &str) -> String {
    format!(
        "{}{}{}",
        find::project_path(project),
        find::PLANS_SEGMENT,
        find::segment(key)
    )
}

/// How long the card of a project someone works in answers again while no change in it is told: who works
/// there can end without one.
const OF_THE_MOMENT: Duration = Duration::from_secs(3);

/// One project as the projects page shows it.
#[derive(Clone)]
struct Shown {
    summary: Summary,
    running: Vec<Value>,
    card: Value,
    /// The folders it was read from.
    folders: Vec<PathBuf>,
    /// Whether someone works in it, or is still leaving a shift.
    is_busy: bool,
}

/// Each project as it was last shown, by its id.
static SHOWN: Kept<String, Shown> = Kept::new();

impl Shown {
    fn read(summary: &Summary, processes: &Processes) -> Result<Self, String> {
        let project = Project::read(summary, processes)?;
        let folder = Path::new(&summary.path);
        let archive = records::layout()
            .and_then(|table| records::archive_root(table, folder))
            .map_err(|e| unreadable(summary, "archive", e))?;
        Ok(Self {
            running: project.running(),
            card: project.card(),
            folders: vec![records_folder(folder), archive],
            is_busy: project
                .shifts
                .iter()
                .any(|shift| shift.state == ShiftState::Armed || !shift.stopping.is_empty()),
            summary: summary.clone(),
        })
    }

    /// How long it holds for `summary`; `None` once the list says something else of the project.
    fn holding(&self, summary: &Summary) -> Option<Holding<'_>> {
        (self.summary == *summary).then(|| Holding {
            folders: &self.folders,
            at_most: self.is_busy.then_some(OF_THE_MOMENT),
        })
    }

    /// `summary` as the page shows it. The page asks for every project when one of them changes, so
    /// the others answer as they were last read.
    fn now(summary: &Summary, processes: &Processes) -> Result<Self, String> {
        SHOWN.while_untold(
            summary.id.clone(),
            |was| was.holding(summary),
            || Self::read(summary, processes),
        )
    }
}

/// What is going on in every ready project, as the projects page shows it.
///
/// # Errors
/// The project list cannot be read.
pub fn every_project() -> Result<Value, String> {
    let ready = named_projects::ready()?;
    let processes = Processes::listed_once();
    let (mut running, mut each, mut missing) = (Vec::new(), Vec::new(), Vec::new());
    let read = at_once::each(&ready, |p| Shown::now(p, &processes));
    for (p, read) in ready.iter().zip(read) {
        match read {
            Ok(shown) => {
                running.extend(shown.running);
                each.push(shown.card);
            }
            Err(why) => {
                eprintln!("ns ui: {why}");
                missing.push(json!({ "projectId": p.id, "project": p.name }));
            }
        }
    }
    Ok(json!({ "running": running, "projects": each, "unreadable": missing }))
}

fn sum(all: &[(Value, Health)], at: &[&str]) -> u64 {
    all.iter()
        .map(|(card, _)| at.iter().fold(card, |v, key| &v[*key]))
        .map(|v| {
            v.as_u64()
                .unwrap_or_else(|| v.as_array().map_or(0, |a| a.len() as u64))
        })
        .sum()
}

/// The health of each project. It runs Doctor for each, so they are asked at the same time.
fn healths(summaries: &[Summary]) -> Vec<Health> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = summaries
            .iter()
            .map(|p| scope.spawn(move || Health::of(p)))
            .collect();
        asked
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| Health {
                    failed: Some("Doctor stopped before it answered".to_owned()),
                    ..Health::default()
                })
            })
            .collect()
    })
}

/// How much of each kind there is in all `projects` together, of which `each` could be read.
fn counts(projects: usize, messages: usize, each: &[(Value, Health)]) -> Value {
    let in_health = |state: &str| each.iter().map(|(_, h)| h.count(state)).sum::<usize>();
    json!({
        "projects": projects,
        "running": sum(each, &["running"]),
        "openDecisions": sum(each, &["openDecisions", "total"]),
        "openFindings": sum(each, &["openFindings", "total"]),
        "unansweredMessages": messages,
        "drafts": sum(each, &["draftsWaiting", "drafts"]),
        "ideas": sum(each, &["draftsWaiting", "ideas"]),
        "timedOrders": sum(each, &["draftsWaiting", "orders"]),
        "plansWaiting": sum(each, &["plansWaiting"]),
        "broken": in_health("broken"),
        "needsAttention": in_health("attention"),
    })
}

/// What is going on in `summaries`, for the agent of a conversation: the counts, then what needs the
/// person most and why, then each project, and the ones that could not be read.
#[must_use]
pub fn answer(summaries: &[Summary]) -> Value {
    let mut pressing: Vec<Pressing> = Vec::new();
    let mut each: Vec<(Value, Health)> = Vec::new();
    let mut missing: Vec<Value> = Vec::new();
    let mut messages = 0;
    let processes = Processes::listed_once();
    for (p, health) in summaries.iter().zip(healths(summaries)) {
        let project = match Project::read(p, &processes) {
            Ok(project) => project,
            Err(why) => {
                missing.push(
                    json!({ "project": p.name, "why": why, "link": find::project_path(&p.id) }),
                );
                continue;
            }
        };
        if let Some(why) = &health.failed {
            missing.push(json!({
                "project": p.name, "why": format!("its health could not be read: {why}"),
                "link": project.tab(find::HEALTH_TAB),
            }));
        }
        pressing.extend(project.needs(&health));
        messages += project.messages().len();
        let mut card = project.card();
        card["draftsWaiting"]["byPriority"] = json!(project.drafts_by_priority());
        card["messages"] = json!(project.messages().len());
        card["computer"] = json!(project.computer.map(|now| now.to_string()));
        card["health"] = json!({
            "broken": health.count("broken"), "needsAttention": health.count("attention"),
            "link": project.tab(find::HEALTH_TAB),
        });
        each.push((card, health));
    }
    let pressing = in_order(pressing);
    let more = pressing.len().saturating_sub(MOST_PRESSING);
    let mut out = Map::new();
    out.insert("counts".into(), counts(summaries.len(), messages, &each));
    out.insert(
        "needsThePersonMost".into(),
        pressing
            .iter()
            .take(MOST_PRESSING)
            .map(|p| {
                json!({
                    "what": p.what, "why": p.why, "project": p.project, "link": p.link,
                })
            })
            .collect(),
    );
    if more > 0 {
        out.insert("andMore".into(), json!(more));
    }
    out.insert(
        "running".into(),
        each.iter()
            .flat_map(|(card, _)| card["running"].as_array().cloned().unwrap_or_default())
            .collect(),
    );
    out.insert(
        "projects".into(),
        each.into_iter().map(|(card, _)| card).collect(),
    );
    if !missing.is_empty() {
        out.insert("couldNotBeRead".into(), json!(missing));
    }
    Value::Object(out)
}
