//! A project's decisions: every one its records hold, the open ones, and a person's answers to them.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::filing::filed_shift;
use crate::project::site::Site;
use crate::project::workspace::records_folder;
use crate::system::record_index;
use crate::system::record_index::{Index, Query, Stamp};
use nightshift_domain::fits;
use nightshift_domain::layout::LayoutTable;
use nightshift_domain::old_list::{shift_folder, LIST};
use nightshift_domain::plan_records::{self as records, Decision, ShiftStands};
use nightshift_domain::punch::{is_item_id, items, Item};
use serde_json::Value;

use super::{base, destination, line, object, run, site, PlansError};
use crate::app::records::{
    archive_folder, folder_names, has_extension, in_folder, layout, list_text, text, RecordError,
};
use crate::app::verbs;
use crate::app::verbs::VerbError;
use crate::kept::Kept;

/// The folders a walk for decisions and receipts does not enter: other checkouts, a shift's own
/// process files, its agents' folders and the receipts repository.
const SKIPPED: [&str; 4] = [
    nightshift_domain::layout::RUNTIME_FOLDER,
    "worktrees",
    nightshift_domain::layout::AGENTS_FOLDER,
    ".git",
];

/// The answers `ns decide` takes for a decision.
pub(in crate::app) const ANSWERS: [&str; 6] =
    ["approve", "reject", "answer", FOLLOW_UP, "later", "ignore"];

/// The answer that names a plan for the decision's item.
pub(in crate::app) const FOLLOW_UP: &str = "follow-up";

/// What `ns decide` takes for a notice alone.
const DISMISS: &str = "dismiss";

/// The exit status `ns decide` gives an answer that lost to an earlier one.
const DECIDE_ANSWERED: i32 = 3;

/// The folder name, below any shift or the project inbox, that holds parked decisions.
pub(in crate::app) const DECISIONS_DIR: &str = "inbox/decisions";

/// The folder name that holds a shift's receipts.
const RECEIPTS_DIR: &str = "receipts";

/// Finds the Markdown files in the folder `rel` of the records folder `root` and below it, relative to
/// `root`.
fn walk(root: &Path, rel: &str, found: &mut Vec<String>) -> Result<(), PlansError> {
    let dir = root.join(rel);
    for sub in folder_names(&dir)?
        .into_iter()
        .filter(|n| !SKIPPED.contains(&n.as_str()))
    {
        walk(root, &format!("{rel}/{sub}"), found)?;
    }
    for name in markdown_in(&dir)? {
        found.push(format!("{rel}/{name}"));
    }
    Ok(())
}

/// The Markdown files below the records folder `root`, relative to it, without those [`walk`] skips.
/// What was filed, in `archive`, seldom changes.
fn listed(root: &Path, archive: &str) -> Result<Vec<String>, PlansError> {
    static FILED: Kept<PathBuf, Vec<String>> = Kept::new();
    let mut found = Vec::new();
    for sub in folder_names(root)? {
        if SKIPPED.contains(&sub.as_str()) {
            continue;
        }
        let read = || {
            let mut below = Vec::new();
            walk(root, &sub, &mut below).map(|()| below)
        };
        found.extend(if sub == archive {
            let dir = root.join(&sub);
            FILED.or_read_if_told(dir.clone(), &dir, read)?
        } else {
            read()?
        });
    }
    found.extend(markdown_in(root)?);
    Ok(found)
}

fn markdown_in(dir: &Path) -> Result<Vec<String>, PlansError> {
    Ok(crate::app::records::file_names(dir, |n| {
        has_extension(n, "md")
    })?)
}

/// Each decision linked to its shift's records, live or filed: the receipt they keep for its item,
/// and that item's title.
fn link_shifts(
    project: &Path,
    decisions: &mut [Decision],
    receipts: &[(String, String)],
) -> Result<(), PlansError> {
    let table = layout()?;
    let root = records_folder(project);
    let mut filed = Vec::new();
    for shift in crate::app::records::filed_shifts(table, project)? {
        let folder = crate::app::records::relative(&root, &shift.dir);
        filed.push((shift.live_name(table)?, folder));
    }
    // A shift parks many decisions, so its list is read once.
    let mut lists: HashMap<String, Vec<Item>> = HashMap::new();
    for d in decisions.iter_mut() {
        d.receipt = records::linked_receipt(d, receipts, &filed);
        if !is_item_id(&d.item) {
            continue;
        }
        for folder in records::shift_folders(d, &filed) {
            let items = items_in(table, &root, &mut lists, folder)?;
            if let Some(item) = items.iter().find(|i| i.id == d.item) {
                d.item_title = Some(item.label.clone());
                break;
            }
        }
    }
    let opened = site(project)?;
    // And how it stands is asked once.
    let mut finished: HashMap<String, bool> = HashMap::new();
    for d in decisions {
        let is_finished = live_shift(d).is_none_or(|name| {
            *finished.entry(name).or_insert_with_key(|name| {
                crate::shift::shift_history::finished(&opened.for_shift(name))
            })
        });
        d.shift_stands = if is_finished {
            ShiftStands::Finished
        } else {
            ShiftStands::Open
        };
    }
    Ok(())
}

/// The items of the shift in `folder`, read the first time they are asked for. A list that cannot be
/// read leaves its decisions without their item's title.
fn items_in<'a>(
    table: &LayoutTable,
    root: &Path,
    lists: &'a mut HashMap<String, Vec<Item>>,
    folder: String,
) -> Result<&'a [Item], PlansError> {
    let new = match lists.entry(folder) {
        Entry::Occupied(read) => return Ok(read.into_mut()),
        Entry::Vacant(new) => new,
    };
    let list = in_folder(table, &root.join(new.key()), "punch-list")?;
    let read = list_text(&list).unwrap_or_else(|e| {
        eprintln!("ns ui: the items of {}: {e:?}", list.display());
        None
    });
    Ok(new.insert(read.map_or_default(|list| items(&list))))
}

/// The live shift this decision is kept in; `None` for one filed with its shift, or held by the
/// project after filing, whose shift has finished.
fn live_shift(d: &Decision) -> Option<String> {
    if d.archived {
        return None;
    }
    let path = d.path.replace('\\', "/");
    ["shifts/", "runs/"].into_iter().find_map(|folder| {
        path.strip_prefix(folder)
            .and_then(|rest| rest.split('/').next())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    })
}

/// Where a project keeps its decisions, and the receipts they link to; every path is relative to
/// the records folder.
struct Places {
    pub(super) site: Site,
    /// The folder filed shifts are in.
    archive: String,
    /// The file of each decision, and the parking lot of each filed shift.
    decisions: Vec<String>,
    /// Each receipt after the id of its item.
    receipts: Vec<(String, String)>,
}

impl Places {
    fn of(project: &Path) -> Result<Self, PlansError> {
        let site = site(project)?;
        let archive = archive_folder(site.table(), project)?;
        let paths = listed(site.state().root(), &archive)?;
        let (mut decisions, mut receipts) = (Vec::new(), Vec::new());
        for path in paths {
            let (dir, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
            let is_file = dir == DECISIONS_DIR || dir.ends_with(&format!("/{DECISIONS_DIR}"));
            if is_file || shift_folder(&path, LIST, &archive).is_some() {
                decisions.push(path);
            } else if dir.ends_with(&format!("/{RECEIPTS_DIR}")) && file != "README.md" {
                if let Some(id) = records::receipt_item_id(file) {
                    receipts.push((id, path));
                }
            }
        }
        Ok(Self {
            site,
            archive,
            decisions,
            receipts,
        })
    }

    /// The decisions at `path`: the one its file is, or each one the parking lot of a filed shift
    /// still holds as an entry.
    pub(super) fn read(&self, path: &str) -> Result<Vec<Decision>, RecordError> {
        let root = self.site.state().root();
        let file = root.join(path);
        let found = match shift_folder(path, LIST, &self.archive) {
            Some(shift) => filed_shift::listed(&self.site, &root.join(shift), &file)?,
            None => text(&file)?.into_iter().collect(),
        };
        Ok(found
            .iter()
            .filter_map(|markdown| records::decision(path, markdown))
            .collect())
    }

    /// Each file that holds decisions as the record index is told about it; one that went since
    /// the folders were listed is left out.
    fn stamps(&self) -> Vec<Stamp> {
        let root = self.site.state().root();
        self.decisions
            .iter()
            .filter_map(|path| {
                let meta = crate::system::fs::metadata(root.join(path)).ok()?;
                let modified_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
                Some(Stamp {
                    path: path.clone(),
                    modified_ns,
                    size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                })
            })
            .collect()
    }
}

/// Every parked decision, each linked to its shift's records, by id.
///
/// # Errors
/// The records or the index cannot be read.
pub fn all_decisions(project: &Path) -> Result<Vec<Decision>, PlansError> {
    let mut decisions = decisions(project, &Query::default())?;
    decisions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(decisions)
}

/// The decisions of the project that `query` asks for, in its order: every state, live and filed,
/// notices marked as notices, each linked to its shift's records.
///
/// # Errors
/// The records or the index cannot be read.
pub fn decisions(project: &Path, query: &Query) -> Result<Vec<Decision>, PlansError> {
    let places = Places::of(project)?;
    let mut decisions = found(project, &places, query)?;
    link_shifts(project, &mut decisions, &places.receipts)?;
    Ok(decisions)
}

/// Every decision of the project, live and filed, by id, as its own record tells it: linked to no
/// shift, and no notice among them. For an answer that shows neither a decision's receipt nor its
/// item's title.
///
/// # Errors
/// As [`decisions`].
pub fn recorded_decisions(project: &Path) -> Result<Vec<Decision>, PlansError> {
    let query = Query {
        notice: Some(false),
        ..Query::default()
    };
    let mut decisions = found(project, &Places::of(project)?, &query)?;
    decisions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(decisions)
}

/// The decisions in `places` that `query` asks for. They are found through the project's record
/// index, brought in step with the files first, so only a record that changed is read again.
fn found(project: &Path, places: &Places, query: &Query) -> Result<Vec<Decision>, PlansError> {
    let stamps = places.stamps();
    let unreadable = |why: String| {
        eprintln!("ns ui: the decisions of {}: {why}", project.display());
        PlansError::Unreadable(why)
    };
    let file = crate::installed::core_release::record_index(project).ok_or_else(|| {
        unreadable("no per-user data folder for the record index: set HOME".to_owned())
    })?;
    let read = |path: &str| -> Result<Vec<Decision>, String> {
        places
            .read(path)
            .map_err(|e| format!("{path} could not be read: {e:?}"))
    };
    let held = record_index::hold(&file).map_err(&unreadable)?;
    let found = Index::open(&file)
        .and_then(|mut index| index.refresh(&stamps, read).map(|_| index))
        .and_then(|index| index.decisions(query));
    let decisions = match found {
        Ok(d) => d,
        // An index that cannot be used is disposable: it is built again from the records, once.
        Err(first) => {
            eprintln!(
                "ns ui: the record index at {} is rebuilt: {first}",
                file.display()
            );
            record_index::remove(&file).map_err(&unreadable)?;
            Index::open(&file)
                .and_then(|mut index| index.refresh(&stamps, read).map(|_| index))
                .and_then(|index| index.decisions(query))
                .map_err(&unreadable)?
        }
    };
    drop(held);
    Ok(decisions)
}

/// Refuse an `id` no decision or notice can have, in words that name the open ones.
fn check_open_id(project: &Path, id: &str, notices: bool) -> Result<(), PlansError> {
    if is_item_id(id) {
        return Ok(());
    }
    let open: Vec<String> = all_decisions(project)?
        .iter()
        .filter(|d| d.notice == notices && !d.archived && d.state.is_open())
        .map(|d| fits::titled(&d.id, &d.title))
        .collect();
    let kind = if notices {
        fits::NOTICE
    } else {
        fits::DECISION
    };
    Err(PlansError::Refused(Some(kind.refusal(id, open))))
}

/// An answer as a page or a conversation sent it.
struct Reply {
    answer: String,
    by: Option<String>,
    /// The person may write it on several lines; the verb keeps them as one.
    note: Option<String>,
    plan: Option<String>,
    draft: bool,
    /// The id a window gives one press of its button, so the same press sent twice counts once.
    submission: Option<String>,
}

impl Reply {
    fn read(body: &Value) -> Result<Self, PlansError> {
        let f = object(
            body,
            &["answer", "by", "note", "plan", "draft", "submission"],
        )?;
        let said = |field: &str| f.get(field).map(line).transpose();
        let trimmed = |field: &str| said(field).map(|v| v.map(|v| v.trim().to_owned()));
        let read = Self {
            answer: said("answer")?.ok_or(PlansError::Invalid)?,
            by: trimmed("by")?,
            note: f
                .get("note")
                .map(|n| n.as_str().map(str::to_owned).ok_or(PlansError::Invalid))
                .transpose()?,
            plan: trimmed("plan")?,
            draft: match f.get("draft") {
                None => false,
                Some(v) => v.as_bool().ok_or(PlansError::Invalid)?,
            },
            submission: said("submission")?,
        };
        if read.is_whole() {
            Ok(read)
        } else {
            Err(PlansError::Invalid)
        }
    }

    /// Whether it is one of the answers, with everything that answer needs and nothing it does not
    /// take.
    fn is_whole(&self) -> bool {
        let blank = |v: &Option<String>| v.as_deref() == Some("");
        let is_known = self.answer == DISMISS || ANSWERS.contains(&self.answer.as_str());
        let has_words = self.note.as_deref().is_some_and(|n| !n.trim().is_empty());
        let has_what_it_needs = match self.answer.as_str() {
            FOLLOW_UP => self.plan.is_some(),
            "answer" => has_words,
            _ => true,
        };
        let is_place_right = !self.draft || (self.answer == "reject" && self.plan.is_none());
        let is_press = self.submission.as_deref().is_none_or(|s| {
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
        is_known
            && has_what_it_needs
            && is_place_right
            && is_press
            && !blank(&self.by)
            && !blank(&self.plan)
    }

    /// A reject of a finished shift says where the correction goes, since that shift takes none.
    fn check_place(&self, project: &Path, id: &str) -> Result<(), PlansError> {
        if self.answer != "reject" || self.plan.is_some() || self.draft {
            return Ok(());
        }
        if one(project, id)?.shift_stands != ShiftStands::Finished {
            return Ok(());
        }
        Err(PlansError::Refused(Some(
            "Say where the correction goes: a plan, or the drafts.".to_owned(),
        )))
    }

    /// The verb's arguments for giving this answer to the decision `id`.
    fn args(self, project: &Path, id: &str) -> Result<Vec<String>, PlansError> {
        let plan = self
            .plan
            .map(|name| destination(project, &name))
            .transpose()?;
        let mut args = base("decide", project);
        args.extend([id.to_owned(), self.answer]);
        for (flag, v) in [
            ("--by", self.by),
            ("--note", self.note),
            ("--plan", plan),
            ("--submission", self.submission),
        ] {
            if let Some(v) = v {
                args.extend([flag.to_owned(), v]);
            }
        }
        if self.draft {
            args.push("--draft".to_owned());
        }
        Ok(args)
    }
}

/// The decision `id` as its record stands now.
fn one(project: &Path, id: &str) -> Result<Decision, PlansError> {
    all_decisions(project)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(PlansError::Refused(None))
}

/// Answer the decision `id`.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn answer(
    project: &Path,
    id: &str,
    body: &Value,
    by_person: bool,
) -> Result<(Decision, Option<String>), PlansError> {
    let asked = Reply::read(body)?;
    check_open_id(project, id, asked.answer == DISMISS)?;
    asked.check_place(project, id)?;
    let args = asked.args(project, id)?;
    let env = crate::attestation::app_env(by_person);
    let ran = verbs::run(project, &args, &env).map_err(PlansError::from)?;
    let warning = crate::attestation::warning_in(&ran.stderr);
    let lost = match verbs::accepted(project, &args, ran, |c| c == 0) {
        Ok(_) => false,
        Err(VerbError::Refused {
            code: Some(DECIDE_ANSWERED),
            ..
        }) => true,
        Err(e) => return Err(e.into()),
    };
    let decision = one(project, id)?;
    if lost {
        return Err(PlansError::Answered(Box::new(decision)));
    }
    Ok((decision, warning))
}

/// Set the priority or the tags of the decision `id`, answered or not; an empty value takes them
/// off.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn label(project: &Path, id: &str, body: &Value) -> Result<Decision, PlansError> {
    let f = object(body, &["priority", "tags"])?;
    if f.is_empty() {
        return Err(PlansError::Invalid);
    }
    check_open_id(project, id, false)?;
    let mut args = base("decide", project);
    args.extend([id.to_owned(), "label".to_owned()]);
    if let Some(priority) = f.get("priority") {
        args.extend(["--priority".to_owned(), line(priority)?]);
    }
    if let Some(tags) = f.get("tags") {
        args.extend(["--tags".to_owned(), crate::app::drafts::words(tags)?]);
    }
    run(project, &args)?;
    all_decisions(project)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(PlansError::Refused(None))
}
