//! What a request in the person's words means, as places the screens open: every project, shift,
//! item, receipt, evidence, decision, plan, conversation and council the app already reads, each
//! scored against the request's words, outcomes, dates and kinds, best first. It only reads.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::at_once;
use crate::system::process::Processes;
use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::find::{self as domain, Candidate, Facet, Kind, Outcome};
use nightshift_domain::fits::{titled, PROJECT};
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::shift_review::{Check, FindingKind, Review};
use nightshift_domain::url_text::percent_encoded;

use super::chat::{Chat, Summary};
use super::contract::text;
use super::council::Councils;
use super::named_projects;
use super::projects::State;
use super::records::{in_folder, layout, RecordError};
use super::shifts::{self, ReceiptKind, Shift};

/// The screens' own paths, as the app's routes write them.
pub(super) const PROJECT_PAGE: &str = "/projects/";
pub(super) const SHIFTS_SEGMENT: &str = "/shifts/";
pub(super) const PLANS_SEGMENT: &str = "/plans/";
const COUNCILS_SEGMENT: &str = "/councils/";
const SESSIONS_PAGE: &str = "/sessions/";
/// The project page's tab that lists its decisions.
pub(super) const DECISIONS_TAB: &str = "?tab=decisions";
/// The project page's tab that lists its drafts and ideas.
pub(super) const DRAFTS_TAB: &str = "?tab=drafts";
/// The project page's tab that lists its open findings.
pub(super) const FINDINGS_TAB: &str = "?tab=findings";
/// The project page's tab that shows its health.
pub(super) const HEALTH_TAB: &str = "?tab=health";
/// The shift page's section that lists its evidence.
const EVIDENCE_SECTION: &str = "?section=evidence";

/// Why nothing can be done in the project whose id is `id`: the person's list holds none of that id,
/// with the ones it does, or its folder is gone, not set up or kept by an earlier version.
#[must_use]
pub fn no_project(id: &str) -> String {
    let all = match named_projects::listed() {
        Ok(all) => all,
        Err(why) => return why,
    };
    let Some(p) = all.iter().find(|p| p.id == id) else {
        return PROJECT.refusal(id, all.iter().map(|p| titled(&p.id, &p.name)));
    };
    match p.state {
        State::NotSetUp => format!("{} is not set up for Nightshift yet", p.name),
        State::Older => format!(
            "the records of {} are an earlier version's and have to be migrated first",
            p.name
        ),
        State::RecordsGone | State::LinkWaits => p.records.trouble.as_ref().map_or_else(
            || format!("the records of {} cannot be reached", p.name),
            |trouble| trouble.said.clone(),
        ),
        State::Missing | State::Ready => format!("{} is not at {}", p.name, p.path),
    }
}

/// One place a request may mean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub kind: Kind,
    pub project_id: Option<String>,
    pub shift_id: Option<String>,
    pub title: String,
    pub path: String,
    /// When what it names happened, UNIX seconds, when the records say.
    pub at: Option<i64>,
    pub matched: Vec<String>,
}

impl Destination {
    /// As the contract's `Destination` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind.key(), "projectId": self.project_id, "shiftId": self.shift_id,
            "title": self.title, "path": self.path, "at": self.at.map(utc_text),
            "matched": self.matched,
        })
    }
}

/// A project as the search reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

/// The day, where the person is, of a time in UNIX seconds.
pub type DayOf = dyn Fn(i64) -> Option<String> + Sync;

/// Everything the search reads beyond each project's own records.
pub struct Sources {
    pub projects: Vec<Project>,
    pub sessions: Vec<Summary>,
    /// Each council's summary, as `Councils::list` gives it.
    pub councils: Vec<Value>,
}

pub(super) fn segment(id: &str) -> String {
    percent_encoded(id)
}

/// The page of a project.
#[must_use]
pub fn project_path(project: &str) -> String {
    format!("{PROJECT_PAGE}{}", segment(project))
}

/// The page of the waiting plan `key` of a project.
#[must_use]
pub fn plan_path(project: &str, key: &str) -> String {
    format!("{}{PLANS_SEGMENT}{}", project_path(project), segment(key))
}

pub(super) fn shift_path(project: &str, shift: &str) -> String {
    format!(
        "{}{SHIFTS_SEGMENT}{}",
        project_path(project),
        segment(shift)
    )
}

/// A page's path with the query that highlights `kind` `id` on it.
pub(super) fn highlighted(path: &str, kind: Kind, id: &str) -> String {
    let joint = if path.contains('?') { '&' } else { '?' };
    format!(
        "{path}{joint}{}={}",
        text("HIGHLIGHT_PARAM"),
        percent_encoded(&format!("{}:{id}", kind.key()))
    )
}

/// What one candidate becomes once it matches.
struct Place {
    kind: Kind,
    project_id: Option<String>,
    shift_id: Option<String>,
    title: String,
    path: String,
    at: Option<i64>,
}

/// A candidate of `place`, searched by `text`'s words, turning out as `facets`.
fn candidate(place: Place, text: &[&str], facets: Vec<Facet>) -> Candidate<Place> {
    Candidate {
        kind: place.kind,
        title: domain::words(&place.title),
        words: text.iter().flat_map(|t| domain::words(t)).collect(),
        facets,
        at: place.at,
        place,
    }
}

fn shift_outcome(state: ShiftState) -> Vec<Outcome> {
    match state {
        ShiftState::Armed => vec![Outcome::Running],
        ShiftState::Stopped => vec![Outcome::Stopped],
        ShiftState::Ended => vec![Outcome::Done],
        ShiftState::NotArmed => Vec::new(),
    }
}

/// The receipt `id`'s text, from the shift's receipts folder.
fn receipt_text(shift: &Shift, id: &str) -> Result<Option<String>, RecordError> {
    let table = layout()?;
    super::records::text(&in_folder(table, &shift.dir, "receipts")?.join(format!("{id}.md")))
}

/// One shift as its candidates name it: its project, its page and the words it is searched by.
struct ShiftScope<'a> {
    project: &'a Project,
    shift: &'a Shift,
    page: String,
}

impl ShiftScope<'_> {
    fn words(&self) -> [&str; 4] {
        [
            self.project.name.as_str(),
            &self.shift.title,
            &self.shift.live_name,
            &self.shift.id,
        ]
    }

    /// A place on the shift's page: the page itself for a shift, else the page highlighting `id`.
    fn place(&self, kind: Kind, title: &str, id: &str, at: Option<i64>) -> Place {
        Place {
            kind,
            project_id: Some(self.project.id.clone()),
            shift_id: Some(self.shift.id.clone()),
            title: title.to_owned(),
            path: match kind {
                Kind::Shift => self.page.clone(),
                Kind::Evidence => {
                    highlighted(&format!("{}{EVIDENCE_SECTION}", self.page), kind, id)
                }
                _ => highlighted(&self.page, kind, id),
            },
            at,
        }
    }
}

/// Each item's candidate and its receipt's, and how each item turned out and when.
fn item_candidates(
    scope: &ShiftScope<'_>,
    insight: &(Vec<Check>, Review),
    day_of: &DayOf,
    out: &mut Vec<Candidate<Place>>,
) -> Result<Vec<(Facet, Option<i64>)>, RecordError> {
    let (checks, review) = insight;
    let mut turned = Vec::new();
    for item in &scope.shift.items {
        let mut outcomes = match item.state {
            _ if item.closing.is_some() => Vec::new(),
            ItemState::Open => vec![Outcome::Waiting],
            ItemState::Ticked => vec![Outcome::Done],
            ItemState::Stopped => vec![Outcome::Stopped],
        };
        if review
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Failed && f.item_id.as_deref() == Some(&item.id))
        {
            outcomes.push(Outcome::Failed);
        }
        let checked = checks
            .iter()
            .filter(|c| c.item_id.as_deref() == Some(&item.id))
            .flat_map(|c| c.attempts.iter().map(|a| a.at))
            .max();
        let receipt = match &item.receipt_id {
            Some(id) => {
                receipt_text(scope.shift, id)?.map(|t| (id.clone(), domain::receipt_end(&t)))
            }
            None => None,
        };
        let item_at = checked.max(receipt.as_ref().and_then(|(_, at)| *at));
        let facet = Facet {
            outcomes,
            day: item_at.and_then(day_of),
        };
        let mut words = vec![item.title.as_str(), &item.id];
        words.extend(scope.words());
        out.push(candidate(
            scope.place(Kind::Item, &item.title, &item.id, item_at),
            &words,
            vec![facet.clone()],
        ));
        if let Some((id, ended)) = &receipt {
            let at = ended.or(item_at);
            words.push(id);
            out.push(candidate(
                scope.place(Kind::Receipt, &item.title, id, at),
                &words,
                vec![Facet {
                    day: at.and_then(day_of),
                    ..facet.clone()
                }],
            ));
        }
        turned.push((facet, item_at));
    }
    Ok(turned)
}

/// The shift's own candidates: itself, each item, each receipt and each piece of evidence.
fn shift_candidates(
    project: &Project,
    shift: &Shift,
    agents: &[Shift],
    undecided: &[Decision],
    day_of: &DayOf,
    out: &mut Vec<Candidate<Place>>,
) -> Result<(), RecordError> {
    let scope = ShiftScope {
        project,
        shift,
        page: shift_path(&project.id, &shift.id),
    };
    let insight = shifts::insight(&project.path, shift, agents, undecided)?;
    let turned = item_candidates(&scope, &insight, day_of, out)?;
    let pages = shift
        .receipts
        .iter()
        .filter(|r| r.kind != ReceiptKind::Receipt)
        .map(|r| (Kind::Receipt, r.id.as_str(), r.id.as_str()));
    let evidence = shift
        .evidence
        .iter()
        .map(|e| (Kind::Evidence, e.id.as_str(), e.path.as_str()));
    for (kind, id, also) in pages.chain(evidence) {
        let mut words = vec![id, also];
        words.extend(scope.words());
        out.push(candidate(
            scope.place(kind, id, id, None),
            &words,
            Vec::new(),
        ));
    }
    let turned_at = turned.iter().filter_map(|(_, at)| *at).max();
    let mut facets: Vec<Facet> = turned.into_iter().map(|(f, _)| f).collect();
    facets.push(Facet {
        outcomes: shift_outcome(shift.standing()),
        day: turned_at.and_then(day_of),
    });
    out.push(candidate(
        scope.place(Kind::Shift, &shift.title, &shift.id, turned_at),
        &scope.words(),
        facets,
    ));
    Ok(())
}

/// Each open finding's candidate.
fn finding_candidates(
    project: &Project,
    shifts: &[Shift],
    page: &str,
    day_of: &DayOf,
    out: &mut Vec<Candidate<Place>>,
) -> Result<(), String> {
    let open = super::findings::open_among(&project.path, shifts)
        .map_err(|e| format!("the snag logs of the project {}: {e:?}", project.name))?;
    for f in &open {
        let said = &f.found.finding;
        let at = nightshift_domain::scheduled::parse_stamp(&said.day);
        out.push(candidate(
            Place {
                kind: Kind::Finding,
                project_id: Some(project.id.clone()),
                shift_id: f.shift_id.clone(),
                title: said.title.clone(),
                path: highlighted(&format!("{page}{FINDINGS_TAB}"), Kind::Finding, &said.id),
                at,
            },
            &[&said.title, &said.evidence, &f.found.shift, &project.name],
            vec![Facet {
                outcomes: vec![Outcome::Waiting],
                day: at.and_then(day_of),
            }],
        ));
    }
    Ok(())
}

/// Each draft's candidate.
fn draft_candidates(
    project: &Project,
    page: &str,
    day_of: &DayOf,
    out: &mut Vec<Candidate<Place>>,
) -> Result<(), String> {
    use nightshift_domain::draft::State;
    let waiting = super::drafts::waiting(&project.path)
        .map_err(|e| format!("the drafts of the project {}: {e:?}", project.name))?;
    for d in waiting.drafts.iter().map(|d| &d.draft) {
        let at = nightshift_domain::scheduled::parse_stamp(&d.created);
        let outcome = match d.state {
            State::Open => Outcome::Waiting,
            State::Planned => Outcome::Done,
            State::Dropped => Outcome::Stopped,
        };
        out.push(candidate(
            Place {
                kind: Kind::Draft,
                project_id: Some(project.id.clone()),
                shift_id: None,
                title: d.title.clone(),
                path: highlighted(&format!("{page}{DRAFTS_TAB}"), Kind::Draft, &d.id),
                at,
            },
            &[
                &d.title,
                &d.id,
                &d.tags.join(" "),
                &d.priority,
                &project.name,
            ],
            vec![Facet {
                outcomes: vec![outcome],
                day: at.and_then(day_of),
            }],
        ));
    }
    Ok(())
}

/// Every candidate of one project: itself, its shifts, its decisions, its open
/// findings, its drafts and its plans.
fn project_candidates(
    project: &Project,
    processes: &Processes,
    day_of: &DayOf,
    out: &mut Vec<Candidate<Place>>,
) -> Result<(), String> {
    let unreadable = |e: RecordError| format!("the records of the project {}: {e:?}", project.name);
    let page = project_path(&project.id);
    out.push(candidate(
        Place {
            kind: Kind::Project,
            project_id: Some(project.id.clone()),
            shift_id: None,
            title: project.name.clone(),
            path: page.clone(),
            at: None,
        },
        &[&project.name],
        Vec::new(),
    ));
    let all = shifts::all_asking(&project.path, processes).map_err(unreadable)?;
    let decisions = super::plans::recorded_decisions(&project.path)
        .map_err(|e| format!("the decisions of the project {}: {e:?}", project.name))?;
    let undecided: Vec<Decision> = decisions
        .iter()
        .filter(|d| d.state.is_open())
        .cloned()
        .collect();
    for shift in &all {
        let agents: Vec<Shift> = all
            .iter()
            .filter(|h| h.parent_id.as_deref() == Some(&shift.id))
            .cloned()
            .collect();
        shift_candidates(project, shift, &agents, &undecided, day_of, out).map_err(unreadable)?;
    }
    for d in &decisions {
        let at = crate::system::clock::recorded_at(if d.answered_at.is_empty() {
            &d.created
        } else {
            &d.answered_at
        });
        let outcome = if d.state.is_open() {
            Outcome::Waiting
        } else {
            Outcome::Done
        };
        let shift = all.iter().find(|r| r.live_name == d.shift);
        out.push(candidate(
            Place {
                kind: Kind::Decision,
                project_id: Some(project.id.clone()),
                shift_id: shift.map(|r| r.id.clone()),
                title: d.title.clone(),
                path: highlighted(&format!("{page}{DECISIONS_TAB}"), Kind::Decision, &d.id),
                at,
            },
            &[&d.title, &d.id, &d.shift, &d.item, &project.name],
            vec![Facet {
                outcomes: vec![outcome],
                day: at.and_then(day_of),
            }],
        ));
    }
    finding_candidates(project, &all, &page, day_of, out)?;
    draft_candidates(project, &page, day_of, out)?;
    let plans = super::plans::plans(&project.path)
        .map_err(|e| format!("the plans of the project {}: {e:?}", project.name))?;
    for p in plans {
        out.push(candidate(
            Place {
                kind: Kind::Plan,
                project_id: Some(project.id.clone()),
                shift_id: None,
                title: p.name.clone(),
                path: plan_path(&project.id, &p.key),
                at: None,
            },
            &[&p.name, &p.key, &project.name],
            Vec::new(),
        ));
    }
    Ok(())
}

/// The places `request` may mean among `sources`, best first; `today` is the local date and
/// `day_of` the local date of a moment, so "yesterday" means what the person's clock says.
///
/// # Errors
/// A project's records cannot be read, by the project.
pub fn among(
    sources: &Sources,
    request: &str,
    today: &str,
    day_of: &DayOf,
) -> Result<Vec<Destination>, String> {
    let query = domain::parse(request, today);
    let processes = Processes::listed_once();
    let of_projects = at_once::each(&sources.projects, |project| {
        let mut found = Vec::new();
        project_candidates(project, &processes, day_of, &mut found).map(|()| found)
    });
    let mut candidates = Vec::new();
    for found in of_projects {
        candidates.extend(found?);
    }
    let name_of = |id: Option<&str>| {
        sources
            .projects
            .iter()
            .find(|p| Some(p.id.as_str()) == id)
            .map_or_default(|p| p.name.clone())
    };
    for s in &sources.sessions {
        let at = utc_epoch(&s.created_at);
        let project = name_of(s.project_id.as_deref());
        candidates.push(candidate(
            Place {
                kind: Kind::Session,
                project_id: s.project_id.clone(),
                shift_id: s.shift_id.clone(),
                title: s.title.clone(),
                path: format!("{SESSIONS_PAGE}{}", segment(&s.id)),
                at,
            },
            &[
                &s.title,
                &s.host,
                s.model.as_deref().unwrap_or(""),
                &project,
            ],
            vec![Facet {
                outcomes: Vec::new(),
                day: at.and_then(day_of),
            }],
        ));
    }
    for c in &sources.councils {
        let field = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("");
        let (project, plan) = (field("projectId"), field("planKey"));
        let at = utc_epoch(field("createdAt"));
        candidates.push(candidate(
            Place {
                kind: Kind::Council,
                project_id: Some(project.to_owned()),
                shift_id: None,
                title: field("title").to_owned(),
                path: format!(
                    "{}{PLANS_SEGMENT}{}{COUNCILS_SEGMENT}{}",
                    project_path(project),
                    segment(plan),
                    segment(field("id"))
                ),
                at,
            },
            &[field("title"), plan, &name_of(Some(project))],
            vec![Facet {
                outcomes: Vec::new(),
                day: at.and_then(day_of),
            }],
        ));
    }
    Ok(domain::rank(&query, candidates)
        .into_iter()
        .map(|f| Destination {
            kind: f.place.kind,
            project_id: f.place.project_id,
            shift_id: f.place.shift_id,
            title: f.place.title,
            path: f.place.path,
            at: f.place.at,
            matched: f.matched,
        })
        .collect())
}

/// The places `request` may mean among every project the app lists, `chat`'s conversations and
/// `councils`, read against the local clock.
///
/// # Errors
/// The project list or a project's records cannot be read.
pub fn find(chat: &Chat, councils: &Councils, request: &str) -> Result<Vec<Destination>, String> {
    let projects = named_projects::ready()?
        .into_iter()
        .map(|p| Project {
            path: Path::new(&p.path).to_path_buf(),
            id: p.id,
            name: p.name,
        })
        .collect();
    let sources = Sources {
        projects,
        sessions: chat.list(),
        councils: councils.list(None),
    };
    among(
        &sources,
        request,
        &crate::system::clock::today(),
        &crate::system::clock::local_day,
    )
}
