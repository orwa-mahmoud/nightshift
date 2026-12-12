//! One shift's timeline, read from its records, and the shifts a set of changed records belongs to.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LayoutTable, MARKS_FILE, PAUSES_FILE, RESUMES_FILE, STATE_FOLDER};
use nightshift_domain::run_records::{self as records, RunId};
use nightshift_domain::run_timeline::{self, Moment, Records};

use super::contract::value;
use super::records::{file_names, folder_names, head, in_run, layout, shared, RunError};

/// Whether `name` ends in the extension `ext`, in any case.
fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// A receipt file the timeline reads: a Markdown receipt that is not an index, a morning page, a
/// draft or an original kept beside a renamed one.
fn is_receipt(name: &str, skipped: &[String]) -> bool {
    has_extension(name, "md")
        && !name.starts_with('.')
        && !name.starts_with("morning-")
        && !name.starts_with("x-")
        && !name.to_ascii_lowercase().ends_with(".original.md")
        && !skipped.iter().any(|s| s == name)
}

fn is_morning(name: &str) -> bool {
    name.starts_with("morning-") && has_extension(name, "md")
}

fn is_ledger(name: &str) -> bool {
    !name.starts_with('.') && (has_extension(name, "tsv") || has_extension(name, "md"))
}

fn is_decision(name: &str) -> bool {
    has_extension(name, "md") && !name.starts_with('.') && name != "README.md"
}

/// The `run:` field of a decision's front matter: the shift it was parked in.
fn run_field(markdown: &str) -> String {
    let Some(rest) = markdown
        .strip_prefix("---\n")
        .or_else(|| markdown.strip_prefix("---\r\n"))
    else {
        return String::new();
    };
    rest.lines()
        .take_while(|l| l.trim_end() != "---")
        .find_map(|l| l.strip_prefix("run:").map(|v| v.trim().to_owned()))
        .unwrap_or_default()
}

/// The receipts folder's own files, which are not receipts: its index and the shift's pages.
fn receipts_pages(table: &LayoutTable) -> Result<Vec<String>, RunError> {
    [
        "receipts-index",
        "shift-map",
        "architecture",
        "previous-report",
    ]
    .iter()
    .map(|key| in_run(table, key).map(|p| p.rsplit('/').next().unwrap_or(&p).to_owned()))
    .collect()
}

fn folder(path: &Path) -> Result<bool, RunError> {
    nightshift_infra::record_files::is_folder(path)
        .map_err(|e| super::records::unreadable(path, &e))
}

fn read_all(dir: &Path, names: Vec<String>) -> Result<Vec<(String, String)>, RunError> {
    let mut out = Vec::new();
    for name in names {
        if let Some(text) = head(&dir.join(&name))? {
            out.push((name, text));
        }
    }
    Ok(out)
}

/// The shift a run id names, its id and folder name: a helper's id names its shift.
fn shift_of(
    project: &Path,
    table: &LayoutTable,
    run_id: &str,
) -> Result<Option<(String, String, PathBuf)>, RunError> {
    let root = project.join(STATE_FOLDER);
    let runs = shared(table, "runs")?;
    let (filed_on, name) = match records::parse_run_id(run_id) {
        None => return Ok(None),
        Some(RunId::Live { name }) => (None, name),
        Some(RunId::Filed { filed_on, name }) => (Some(filed_on), name),
    };
    let name = records::helper_name_parts(&name).map_or(name, |(shift, _, _)| shift);
    let base = match &filed_on {
        None => root.join(runs),
        Some(d) => root.join(shared(table, "archive")?).join(d).join(runs),
    };
    let dir = base.join(&name);
    if !folder(&dir)? {
        return Ok(None);
    }
    Ok(Some((
        records::shift_run_id(filed_on.as_deref(), &name),
        name,
        dir,
    )))
}

fn read_shift(
    project: &Path,
    table: &LayoutTable,
    id: String,
    name: &str,
    dir: &Path,
) -> Result<Records, RunError> {
    let at = |key: &str| -> Result<PathBuf, RunError> { Ok(dir.join(in_run(table, key)?)) };
    let receipts_dir = at("receipts")?;
    let skipped = receipts_pages(table)?;
    let usage = at("usage")?;
    let ledger_dir = at("item-sessions")?;
    let own_dir = at("parked")?;
    let own = read_all(&own_dir, file_names(&own_dir, is_decision)?)?;
    let carried_dir = project
        .join(STATE_FOLDER)
        .join(shared(table, "project-decisions")?);
    let carried: Vec<(String, String)> =
        read_all(&carried_dir, file_names(&carried_dir, is_decision)?)?
            .into_iter()
            .filter(|(n, t)| run_field(t) == name && !own.iter().any(|(o, _)| o == n))
            .collect();
    let helpers = dir.join(nightshift_domain::layout::HELPERS_FOLDER);
    let mut workers = Vec::new();
    for folder in folder_names(&helpers)? {
        let Some((_, item)) = records::helper_dir_parts(&folder) else {
            continue;
        };
        if let Some(text) = head(&helpers.join(&folder).join(in_run(table, "worker-result")?))? {
            workers.push((item, text));
        }
    }
    workers.sort();
    Ok(Records {
        run_id: id,
        punch_list: head(&at("punch-list")?)?,
        shift_log: head(&at("shift-log")?)?,
        ended: head(&at("ended")?)?,
        pauses: head(&usage.join(PAUSES_FILE))?,
        resumes: head(&usage.join(RESUMES_FILE))?,
        marks: head(&usage.join(MARKS_FILE))?,
        mornings: read_all(&receipts_dir, file_names(&receipts_dir, is_morning)?)?
            .into_iter()
            .map(|(_, t)| t)
            .collect(),
        decisions: own.into_iter().chain(carried).collect(),
        receipts: read_all(
            &receipts_dir,
            file_names(&receipts_dir, |n| is_receipt(n, &skipped))?,
        )?,
        ledgers: read_all(&ledger_dir, file_names(&ledger_dir, is_ledger)?)?,
        workers,
    })
}

/// The word the contract gives a moment's kind.
#[must_use]
pub fn kind_word(kind: run_timeline::Kind) -> String {
    value("TIMELINE_KINDS", kind.key()).to_owned()
}

/// The shift `run_id` belongs to, its id and its moments.
///
/// # Errors
/// No such run, or its records cannot be read.
pub fn of(project: &Path, run_id: &str) -> Result<(String, Vec<Moment>), RunError> {
    let table = layout()?;
    let (id, name, dir) = shift_of(project, &table, run_id)?.ok_or(RunError::NotFound)?;
    let records = read_shift(project, &table, id.clone(), &name, &dir)?;
    Ok((id, run_timeline::build(&records, kind_word)))
}

/// The shifts whose timelines the project-relative `paths` may have changed, by id: a live or
/// filed shift's own records, and a carried decision's shift.
///
/// # Errors
/// The records cannot be read.
pub fn shifts_touched(project: &Path, paths: &[String]) -> Result<Vec<String>, RunError> {
    let table = layout()?;
    let state = format!("{STATE_FOLDER}/");
    let runs = format!("{}/", shared(&table, "runs")?);
    let archive = format!("{}/", shared(&table, "archive")?);
    let carried = format!("{}/", shared(&table, "project-decisions")?);
    let mut ids = Vec::new();
    for path in paths {
        let Some(rest) = path.strip_prefix(&state) else {
            continue;
        };
        if let Some(live) = rest.strip_prefix(&runs) {
            let name = live.split('/').next().unwrap_or("");
            if records::is_run_name(name) {
                ids.push(name.to_owned());
            }
        } else if let Some(filed) = rest.strip_prefix(&archive) {
            let mut parts = filed.split('/');
            let (bucket, folder, name) = (
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
                parts.next().unwrap_or(""),
            );
            if records::is_date_bucket(bucket)
                && format!("{folder}/") == runs
                && records::is_run_name(name)
            {
                ids.push(records::shift_run_id(Some(bucket), name));
            }
        } else if let Some(file) = rest
            .strip_prefix(&carried)
            .filter(|f| !f.contains('/') && has_extension(f, "md"))
        {
            let Some(text) = head(&project.join(STATE_FOLDER).join(&carried).join(file))? else {
                continue;
            };
            let shift = run_field(&text);
            if shift.is_empty() {
                continue;
            }
            let root = project.join(STATE_FOLDER);
            if folder(&root.join(&runs).join(&shift))? {
                ids.push(shift.clone());
            }
            let archive_dir = root.join(&archive);
            for bucket in folder_names(&archive_dir)?
                .into_iter()
                .filter(|b| records::is_date_bucket(b))
            {
                if folder(&archive_dir.join(&bucket).join(&runs).join(&shift))? {
                    ids.push(records::shift_run_id(Some(&bucket), &shift));
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}
