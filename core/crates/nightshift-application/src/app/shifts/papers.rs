//! The receipts of a shift and the evidence beside them.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{LayoutTable, FINDINGS_FILE, MARKS_FILE, RESUMES_FILE};
use nightshift_domain::shift_history::last_recorded_work;
use nightshift_domain::shift_records::{self as records, ShiftItem};
use nightshift_infra::{record_files, shift_records};

use crate::app::contract::value;
use crate::app::records::{in_folder, relative, text, unreadable, RecordError};

/// The receipts folder's own index, which is not a receipt.
const RECEIPTS_INDEX: &str = "README.md";

pub(super) const RECEIPT_SUFFIX: &str = ".md";

/// What a file in a shift's receipts folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptKind {
    /// An item's receipt.
    Receipt,
    /// The shift's morning page.
    Morning,
    /// Another page the shift keeps there: its map, its architecture, an earlier report.
    Page,
}

impl ReceiptKind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Receipt => value("RECEIPT_KINDS", "receipt"),
            Self::Morning => value("RECEIPT_KINDS", "morning"),
            Self::Page => value("RECEIPT_KINDS", "page"),
        }
    }
}

/// A receipt of the shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptLink {
    pub id: String,
    pub item_id: Option<String>,
    pub path: String,
    pub kind: ReceiptKind,
}

/// A finding or a file the shift kept as evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceLink {
    pub id: String,
    pub path: String,
    pub finding: bool,
}

/// Every plain file under `folder`, sorted.
fn files_under(folder: &Path) -> Result<Vec<PathBuf>, RecordError> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), RecordError> {
        let (folders, files) = record_files::entries(dir).map_err(|e| unreadable(dir, &e))?;
        let mut names: Vec<(String, bool)> = folders
            .into_iter()
            .map(|f| (f, true))
            .chain(files.into_iter().map(|f| (f, false)))
            .collect();
        names.sort();
        for (name, is_dir) in names {
            let path = dir.join(name);
            if is_dir {
                walk(&path, found)?;
            } else {
                found.push(path);
            }
        }
        Ok(())
    }
    if !record_files::is_folder(folder).map_err(|e| unreadable(folder, &e))? {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    walk(folder, &mut found)?;
    found.sort();
    Ok(found)
}

/// The receipts of a shift folder: `(id, project-relative path, text)`, by name.
pub(super) fn receipts_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
) -> Result<Vec<(String, String, String)>, RecordError> {
    let folder = in_folder(table, dir, "receipts")?;
    let (_, files) = record_files::entries(&folder).map_err(|e| unreadable(&folder, &e))?;
    let mut out = Vec::new();
    for name in files {
        let Some(id) = name
            .strip_suffix(RECEIPT_SUFFIX)
            .filter(|_| name != RECEIPTS_INDEX)
        else {
            continue;
        };
        let file = folder.join(&name);
        if let Some(markdown) = text(&file)? {
            out.push((id.to_owned(), relative(project, &file), markdown));
        }
    }
    Ok(out)
}

/// The files a shift kept as evidence, under its receipts' folders and its evidence folder, and the
/// findings its findings file names, by id.
pub(super) fn evidence_of(
    table: &LayoutTable,
    project: &Path,
    dir: &Path,
    receipts: &[(String, String, String)],
) -> Result<Vec<EvidenceLink>, RecordError> {
    let at = |key: &str| -> Result<PathBuf, RecordError> { in_folder(table, dir, key) };
    let receipts_dir = at("receipts")?;
    let evidence_dir = at("evidence")?;
    let findings_file = evidence_dir.join(FINDINGS_FILE);
    let mut evidence = Vec::new();
    for (id, _, _) in receipts {
        for file in files_under(&receipts_dir.join(id))? {
            evidence.push(EvidenceLink {
                id: records::evidence_file_id(&relative(dir, &file)),
                path: relative(project, &file),
                finding: false,
            });
        }
    }
    for file in files_under(&evidence_dir)?
        .into_iter()
        .filter(|f| *f != findings_file)
    {
        evidence.push(EvidenceLink {
            id: records::evidence_file_id(&relative(dir, &file)),
            path: relative(project, &file),
            finding: false,
        });
    }
    if let Some(findings) = text(&findings_file)? {
        let path = relative(project, &findings_file);
        evidence.extend(
            records::finding_ids(&findings)
                .into_iter()
                .map(|id| EvidenceLink {
                    id,
                    path: path.clone(),
                    finding: true,
                }),
        );
    }
    evidence.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(evidence)
}

/// When the shift or agent whose folder is `dir` was last at work: its last tool call or the last
/// work its usage records name. `None` when neither was kept.
pub(super) fn last_work_in(table: &LayoutTable, dir: &Path) -> Result<Option<i64>, RecordError> {
    let usage = in_folder(table, dir, "usage")?;
    let recorded = |name: &str| -> Result<String, RecordError> {
        Ok(text(&usage.join(name))?.unwrap_or_default())
    };
    let call = text(&in_folder(table, dir, "pulse")?)?
        .as_deref()
        .and_then(shift_records::epoch_of_pulse);
    Ok(call.max(last_recorded_work(
        &recorded(MARKS_FILE)?,
        &recorded(RESUMES_FILE)?,
    )))
}

/// The links to a shift's `receipts`, by name, each joined with the one of `items` it is about.
pub(super) fn receipt_links(
    table: &LayoutTable,
    receipts: &[(String, String, String)],
    items: &mut [ShiftItem],
) -> Result<Vec<ReceiptLink>, RecordError> {
    let receipt_ids: Vec<String> = receipts.iter().map(|(id, _, _)| id.clone()).collect();
    let links = records::link_receipts(items, &receipt_ids);
    let pages = crate::app::timeline::receipts_pages(table)?;
    let mut out: Vec<ReceiptLink> = links
        .into_iter()
        .zip(receipts)
        .map(|((id, item_id), (_, path, _))| {
            let file = format!("{id}{RECEIPT_SUFFIX}");
            let kind = if crate::app::timeline::is_morning(&file) {
                ReceiptKind::Morning
            } else if crate::app::timeline::is_receipt(&file, &pages) {
                ReceiptKind::Receipt
            } else {
                ReceiptKind::Page
            };
            ReceiptLink {
                id,
                item_id,
                path: path.clone(),
                kind,
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}
