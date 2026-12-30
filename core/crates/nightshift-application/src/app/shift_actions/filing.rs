//! Ending a shift for good: what it leaves open, what becomes of each part, and filing it.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::checkout::worktree_release;
use crate::host::running_programs::{self, Ended};
use crate::project::site::Site;
use nightshift_domain::item_closing::Closing;
use nightshift_domain::shift_records::ShiftState;
use serde_json::Value;

use super::{args, object, Invalid};
use crate::app::shifts::{Role, Shift};
use crate::app::verbs;
use crate::app::verbs::VerbError;

/// How archiving a shift went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filed {
    /// The shift is in the Archive, under this id.
    As(String),
    /// Something is still where it was: what, why, and the command that goes on.
    Incomplete(String),
    /// Nothing moved, because a file of the shift is open in this program, when it is known.
    Held(Option<String>),
    /// Nothing moved, because the program of this name was to be shut down first and still runs.
    Running(String),
}

/// An open item or decision of a shift: what a choice names it by, and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOpen {
    pub id: String,
    pub title: String,
}

/// What a shift leaves open when it is archived: the unfinished items and the open decisions its
/// owner chooses about, and how many open findings go to the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leaves {
    pub items: Vec<LeftOpen>,
    pub decisions: Vec<LeftOpen>,
    pub findings: usize,
}

/// What the owner chose about the open work of a shift to archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Each item by its id, with how it is closed; `None` for one that becomes a draft.
    pub items: Vec<(String, Option<Closing>)>,
    /// The decisions that stay open in the project, by id. One that is answered needs no choice.
    pub keep: Vec<String>,
    pub worktrees: Vec<WorktreeChoice>,
}

/// What the owner chose about one worktree of a shift to archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorktreeChoice {
    pub path: String,
    /// The folder stays, whatever else holds.
    pub stays: bool,
    /// The programs to shut down first, by id.
    pub programs: Vec<String>,
    /// The commits on no branch that get one.
    pub commits: Vec<String>,
    /// The approval of the files that may go with it.
    pub approval: Option<String>,
}

impl Choices {
    /// The open work of `left` nothing was chosen about, as a sentence names it.
    fn missing(&self, left: &Leaves) -> Vec<String> {
        let items = left
            .items
            .iter()
            .filter(|one| !self.items.iter().any(|(id, _)| *id == one.id))
            .map(|one| format!("item {} ({})", one.title, one.id));
        let decisions = left
            .decisions
            .iter()
            .filter(|one| !self.keep.contains(&one.id))
            .map(|one| format!("decision {} ({})", one.title, one.id));
        items.chain(decisions).collect()
    }
}

/// The contract's word for how an item was closed.
#[must_use]
pub fn closing_word(closing: Closing) -> &'static str {
    let key = match closing {
        Closing::AlreadyDone => "alreadyDone",
        Closing::NotNeeded => "notNeeded",
    };
    crate::app::contract::value("ITEM_CLOSINGS", key)
}

/// What becomes of one open item, as a request names it.
fn parse_item_choice(choice: &Value) -> Option<(String, Option<Closing>)> {
    let f = object(choice, &["id", "becomes"]).ok()?;
    let id = f.get("id")?.as_str()?.to_owned();
    let becomes = f.get("becomes")?.as_str()?;
    if becomes == crate::app::contract::value("ITEM_BECOMES", "drafts") {
        return Some((id, None));
    }
    let closing = Closing::ALL
        .into_iter()
        .find(|c| closing_word(*c) == becomes)?;
    Some((id, Some(closing)))
}

fn texts(list: &Value) -> Option<Vec<String>> {
    let words = list.as_array()?.iter();
    words.map(|word| word.as_str().map(str::to_owned)).collect()
}

/// What becomes of one worktree, as a request names it.
fn parse_worktree_choice(choice: &Value) -> Option<WorktreeChoice> {
    let fields = ["path", "stays", "programs", "commits", "approval"];
    let f = object(choice, &fields).ok()?;
    let list = |name: &str| f.get(name).map_or(Some(Vec::new()), texts);
    let approval = match f.get("approval") {
        None => None,
        Some(word) => Some(word.as_str()?.to_owned()),
    };
    Some(WorktreeChoice {
        path: f.get("path")?.as_str()?.to_owned(),
        stays: f.get("stays")?.as_bool()?,
        programs: list("programs")?,
        commits: list("commits")?,
        approval,
    })
}

/// A request to archive a shift, checked; an empty body chooses nothing.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_file(body: Option<&Value>) -> Result<Choices, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(Choices::default());
    };
    let f = object(body, &["items", "keepDecisions", "worktrees"])?;
    let list = |name: &str| match f.get(name) {
        None => Ok(Vec::new()),
        Some(Value::Array(all)) => Ok(all.clone()),
        Some(_) => Err(Invalid(name.into())),
    };
    let items = list("items")?
        .iter()
        .map(|choice| parse_item_choice(choice).ok_or_else(|| Invalid("items".into())))
        .collect::<Result<_, _>>()?;
    let keep = list("keepDecisions")?
        .iter()
        .map(|id| {
            id.as_str()
                .map(str::to_owned)
                .ok_or_else(|| Invalid("keepDecisions".into()))
        })
        .collect::<Result<_, _>>()?;
    let worktrees = list("worktrees")?
        .iter()
        .map(|choice| parse_worktree_choice(choice).ok_or_else(|| Invalid("worktrees".into())))
        .collect::<Result<_, _>>()?;
    Ok(Choices {
        items,
        keep,
        worktrees,
    })
}

/// Whether `shift` can be archived where it stands: a live shift, not an agent's, that is finished
/// or paused as its page says, one reset after it was worked included. One at work is stopped first.
#[must_use]
pub fn archivable(shift: &Shift) -> bool {
    shift.role == Role::Shift
        && shift.archive.is_none()
        && matches!(shift.standing(), ShiftState::Stopped | ShiftState::Ended)
}

/// What archiving `shift` carries to the project, read from its records the way the filing reads
/// them; `None` for a shift that cannot be archived where it stands.
///
/// # Errors
/// A record that cannot be read, so what it leaves open is unknown.
pub fn leaves(project: &Path, shift: &Shift) -> Result<Option<Leaves>, String> {
    use nightshift_domain::carry::Kind;
    if !archivable(shift) {
        return Ok(None);
    }
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?
        .for_shift(&shift.live_name);
    let begun = crate::filing::archive_journal::of(&site, &shift.live_name).filter(|j| j.whole);
    let id = crate::verbs::archive_receipts::filing_id(&site, true, begun.as_ref());
    let source = crate::verbs::archive_final::source_of(&site, &id, &shift.live_name);
    let open = crate::filing::carry_forward::Shift {
        site: &site,
        id: &source,
        name: &shift.live_name,
        live: &shift.dir,
        filed: &shift.dir,
        date: "",
    }
    .open_records()
    .map_err(|e| format!("what {} leaves open cannot be read: {e}", shift.live_name))?;
    let mut left = Leaves::default();
    for one in open {
        let named = LeftOpen {
            id: one.id,
            title: one.title,
        };
        match one.kind {
            Kind::Item => left.items.push(as_shown(shift, named)),
            Kind::Decision => left.decisions.push(named),
            Kind::Snag => left.findings += 1,
        }
    }
    Ok(Some(left))
}

/// The open item `one` with the title the shift's page shows, which leaves out its number.
fn as_shown(shift: &Shift, one: LeftOpen) -> LeftOpen {
    match shift.items.iter().find(|item| item.id == one.id) {
        Some(item) => LeftOpen {
            title: item.title.clone(),
            ..one
        },
        None => one,
    }
}

/// The `ns` arguments that close the items `choices` closes, of those still open in `left`.
fn close_args(choices: &Choices, left: &Leaves) -> Vec<String> {
    choices
        .items
        .iter()
        .filter(|(id, _)| left.items.iter().any(|one| one.id == *id))
        .filter_map(|(id, closing)| Some(format!("{id}={}", (*closing)?.key())))
        .flat_map(|closing| ["--close".to_owned(), closing])
        .collect()
}

/// Do what `choices` say of the shift's worktrees before it is filed: shut the programs down, put the
/// commits on a branch, and note which folder stays. The name of a program that still runs, if any.
fn settle_worktrees(
    project: &Path,
    shift: &Shift,
    choices: &[WorktreeChoice],
) -> Result<Option<String>, String> {
    if choices.is_empty() {
        return Ok(None);
    }
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?;
    let trees = crate::checkout::project_worktrees::made(&site)
        .map_err(|e| format!("the worktrees of {} cannot be read: {e}", project.display()))?;
    let own = |choice: &WorktreeChoice| {
        trees
            .iter()
            .find(|tree| tree.shift == shift.live_name && tree.shown == Path::new(&choice.path))
            .map(|tree| &tree.record)
            .ok_or_else(|| format!("the shift has no worktree {}", choice.path))
    };
    // Every choice is known to be about this shift before the first is carried out.
    let records = choices.iter().map(own).collect::<Result<Vec<_>, _>>()?;
    if choices.iter().any(|choice| !choice.programs.is_empty()) {
        for one in crate::app::running::all(project)? {
            let chosen = choices.iter().any(|choice| {
                Path::new(&choice.path) == one.worktree && choice.programs.contains(&one.running.id)
            });
            if chosen && running_programs::shut_down(&one.running, false)? != Ended::Yes {
                return Ok(Some(one.running.name));
            }
        }
    }
    for (choice, record) in choices.iter().zip(records) {
        worktree_release::keep_strays(record, &choice.commits)?;
        worktree_release::choose_to_keep(record, choice.stays)
            .map_err(|e| format!("{}: {e}", record.display()))?;
    }
    Ok(None)
}

/// Take away each worktree of the filed shift whose files its owner agreed to lose. One that changed
/// since stays, and is listed with why.
fn discard_worktrees(project: &Path, choices: &[WorktreeChoice]) {
    for choice in choices.iter().filter(|choice| !choice.stays) {
        let Some(approval) = &choice.approval else {
            continue;
        };
        if !Path::new(&choice.path).holds_folder() {
            continue;
        }
        let gone =
            crate::left_worktrees::remove(project, Path::new(&choice.path), Some(approval), None);
        match gone {
            Ok((true, _)) => {}
            Ok((false, why)) | Err(why) => eprintln!("ns ui: {why}"),
        }
    }
}

/// Archive the finished or paused `shift` whole, once `choices` say what becomes of each item and
/// decision it leaves open.
///
/// # Errors
/// The shift is at work, an agent's or archived already, something open has no choice or cannot be
/// read, no plugin is installed, or the verb refused.
pub fn file(project: &Path, shift: &Shift, choices: &Choices) -> Result<Filed, VerbError> {
    let refused = |stderr: String| VerbError::Refused { code: None, stderr };
    if !archivable(shift) {
        let why = match shift.state {
            _ if shift.role != Role::Shift => "only a shift is archived, never one of its agents",
            _ if shift.archive.is_some() => "the shift is in the Archive already",
            ShiftState::Armed => "the shift is at work; stop it first",
            _ => "only a finished or paused shift is archived",
        };
        return Err(refused(format!("refuse archive {why}")));
    }
    let left = leaves(project, shift)
        .map_err(|why| refused(format!("refuse archive {why}")))?
        .unwrap_or_default();
    let missing = choices.missing(&left);
    if !missing.is_empty() {
        return Err(refused(format!(
            "refuse archive nothing was moved: first choose what becomes of {}",
            missing.join("; ")
        )));
    }
    let still_runs = settle_worktrees(project, shift, &choices.worktrees)
        .map_err(|why| refused(format!("refuse archive nothing was moved: {why}")))?;
    if let Some(program) = still_runs {
        return Ok(Filed::Running(program));
    }
    let path = project.to_string_lossy();
    let filed = || -> Vec<(String, String)> {
        let all = crate::app::shifts::recorded(project).unwrap_or_else(|e| {
            eprintln!("ns ui: the filed shifts of {path} cannot be listed: {e:?}");
            Vec::new()
        });
        all.into_iter()
            .filter(|s| s.archive.is_some() && s.role == Role::Shift)
            .map(|s| (s.id, s.live_name))
            .collect()
    };
    // The verb files what has ended, and nobody ended this one: archiving it is that word.
    if shift.state == ShiftState::NotArmed {
        super::stop(project, &shift.live_name, &super::StopOrder::default())?;
    }
    let before = filed();
    let verb = crate::verbs::archive_receipts::VERB;
    let mut a = args(&[
        verb,
        "--project",
        &path,
        "--shift",
        &shift.live_name,
        "--carry-forward",
    ]);
    a.extend(close_args(choices, &left));
    let ran = verbs::run(project, &a, &[])?;
    let said: Vec<&str> = ran
        .stderr
        .lines()
        .map(|l| {
            l.strip_prefix(verb)
                .map_or(l, |l| l.trim_start_matches(": "))
        })
        .map(|l| l.strip_prefix("incomplete: ").unwrap_or(l).trim())
        .filter(|l| !l.is_empty() && !l.starts_with(crate::verbs::archive_receipts::NOT_REBUILT))
        .collect();
    let said = said.join("\n");
    match ran.code {
        // Its id names its place in the Archive now: the one that was not there before, else the one
        // an earlier copy of its closed records already had.
        Some(0) => {
            let now = filed();
            let new = now.iter().find(|one| !before.contains(one));
            let same = || now.iter().find(|(_, name)| *name == shift.live_name);
            let id = new.or_else(same).map(|(id, _)| id);
            discard_worktrees(project, &choices.worktrees);
            Ok(Filed::As(id.unwrap_or(&shift.id).clone()))
        }
        Some(c) if c == i32::from(crate::verbs::archive_final::INCOMPLETE) => {
            eprintln!(
                "ns ui: filing {} in {path} is incomplete: {said}",
                shift.live_name
            );
            Ok(Filed::Incomplete(said))
        }
        Some(c) if c == i32::from(crate::verbs::archive_final::HELD) => {
            eprintln!(
                "ns ui: filing {} in {path} moved nothing: {said}",
                shift.live_name
            );
            let by = crate::verbs::archive_final::held_by(&ran.stdout);
            Ok(Filed::Held(by.filter(|program| !program.is_empty())))
        }
        code => {
            eprintln!(
                "ns ui: filing {} in {path} was refused (exit {code:?}): {said}",
                shift.live_name
            );
            Err(VerbError::Refused {
                code,
                stderr: format!("refuse archive {said}"),
            })
        }
    }
}
