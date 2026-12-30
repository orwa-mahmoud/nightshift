//! The receipts of a shift and the evidence beside them.

use std::path::{Path, PathBuf};

use crate::receipt::receipt_ledger;
use crate::record::record_files;
use crate::shift::shift_records;
use nightshift_domain::layout::{LayoutTable, FINDINGS_FILE, MARKS_FILE, RESUMES_FILE};
use nightshift_domain::observed;
use nightshift_domain::punch::ItemState;
use nightshift_domain::receipt_cells::{self, usage_cells as cells_of};
use nightshift_domain::receipt_sessions;
use nightshift_domain::receipts_index::{span_facts, workers_cell};
use nightshift_domain::shift_history::last_recorded_work;
use nightshift_domain::shift_records::{self as records, ShiftItem, Tokens};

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
    pub figures: Figures,
}

/// The figures a receipt's file holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figures {
    /// Who worked it, as the receipts index names them; none when the file records nobody.
    pub agent: Option<String>,
    /// When its first session began, as epoch seconds; none when the file records no start.
    pub started_at: Option<i64>,
    /// When its last session ended, as epoch seconds; none while the item is still at work, and
    /// when the file records no end.
    pub ended_at: Option<i64>,
    /// The seconds it was worked; none when the file records no working time.
    pub working_seconds: Option<u64>,
    /// The tokens its file records; none when usage was not recorded.
    pub tokens: Option<Tokens>,
    /// The item its work is counted with, when the two could not be told apart.
    pub counted_with: Option<String>,
}

/// What the receipt `file`, whose text is `markdown`, says its item took, its ledger in the folder
/// `ledgers`.
fn figures_of(
    ledgers: Option<&Path>,
    file: &Path,
    markdown: &str,
    owner: &str,
    at_work: bool,
) -> Figures {
    let kept = receipt_ledger::session_data_in(ledgers, file).ok();
    let data = kept
        .clone()
        .unwrap_or_else(|| receipt_sessions::session_data(markdown));
    let cells = if crate::project::state_dir::is_plain_file(file) {
        receipt_ledger::usage_cells_with(file, kept.as_deref())
    } else {
        cells_of(Some(markdown), receipt_cells::exact_time(&data))
    };
    let facts = span_facts(&data, owner);
    let worker = workers_cell(&facts);
    let agent = (worker != "—" && !worker.is_empty()).then_some(worker);
    Figures {
        agent,
        started_at: facts[0].parse().ok(),
        ended_at: facts[1].parse().ok().filter(|_| !at_work),
        working_seconds: receipt_cells::exact_time(&data)
            .map(|(work, _)| work)
            .or_else(|| {
                (cells.time != "—" && cells.time != "off" && cells.counted_with.is_none())
                    .then_some(cells.work)
            })
            .and_then(|work| u64::try_from(work.max(0)).ok()),
        tokens: tokens_of(&cells),
        counted_with: cells.counted_with,
    }
}

/// The five token counts when the receipt measured any of them.
fn tokens_of(cells: &receipt_cells::Cells) -> Option<Tokens> {
    if cells.usage == "—"
        || cells.usage == "unavailable"
        || cells.usage == "off"
        || cells.measured == "00000"
    {
        return None;
    }
    let n = |v: i128| u64::try_from(v.max(0)).unwrap_or(0);
    Some(Tokens {
        input: n(cells.tokens[0]),
        cache_write: n(cells.tokens[1]),
        cache_read: n(cells.tokens[2]),
        output: n(cells.tokens[3]),
        reasoning: n(cells.tokens[4]),
    })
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

/// Whether `file`, in a receipt's `folder`, is the page Nightshift writes there of what ran for the
/// item. The receipt shows it as a part of its own.
fn is_own_page(folder: &Path, file: &Path) -> bool {
    file.strip_prefix(folder)
        .is_ok_and(|inside| inside == Path::new(observed::PAGE))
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
        let folder = receipts_dir.join(id);
        for file in files_under(&folder)?
            .into_iter()
            .filter(|f| !is_own_page(&folder, f))
        {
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
    dir: &Path,
    owner: &str,
    receipts: &[(String, String, String)],
    items: &mut [ShiftItem],
) -> Result<Vec<ReceiptLink>, RecordError> {
    let receipt_ids: Vec<String> = receipts.iter().map(|(id, _, _)| id.clone()).collect();
    let links = records::link_receipts(items, &receipt_ids);
    let pages = crate::app::timeline::receipts_pages(table)?;
    let folder = in_folder(table, dir, "receipts")?;
    let ledgers = receipt_ledger::ledgers_of(&folder);
    let mut out: Vec<ReceiptLink> = links
        .into_iter()
        .zip(receipts)
        .map(|((id, item_id), (_, path, markdown))| {
            let file_name = format!("{id}{RECEIPT_SUFFIX}");
            let kind = if crate::app::timeline::is_morning(&file_name) {
                ReceiptKind::Morning
            } else if crate::app::timeline::is_receipt(&file_name, &pages) {
                ReceiptKind::Receipt
            } else {
                ReceiptKind::Page
            };
            let at_work = item_id.as_ref().is_some_and(|item| {
                items
                    .iter()
                    .any(|one| one.id == *item && one.stands(ItemState::Open))
            });
            let figures = figures_of(
                ledgers.as_deref(),
                &folder.join(&file_name),
                markdown,
                owner,
                at_work,
            );
            ReceiptLink {
                id,
                item_id,
                path: path.clone(),
                kind,
                figures,
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const RECEIPT: &str = "# Write it.\n\n<!-- usage -->\n| Tokens | Amount |\n| --- | ---: |\n| input | 126 |\n| cache write | 598.0k |\n| cache read | 17.5M |\n| output | 84.5k |\n| reasoning | 22.8k |\n\n<!-- tokens 126 597990 17488652 84548 22790 -->\n\n| Time | |\n| --- | --- |\n| working | 25m 7s |\n| paused | — |\n| wall | 25m 7s |\n\n<!-- session-data\nnight 1798232045 1798232189 144 18 15688 switched-away host=claude/claude-opus-5-6 shift=night\nnight 1798239175 1798239176 1 0 0 ticked host=claude/claude-opus-5-6 shift=night\n-->\n<!-- /usage -->\n";

    #[test]
    fn a_receipt_gives_the_figures_its_file_holds() {
        let dir =
            std::env::temp_dir().join(format!("nightshift-receipt-figures-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the folder");
        let file = dir.join("01-write-it.md");
        fs::write(&file, RECEIPT).expect("the receipt");
        let done = figures_of(None, &file, RECEIPT, "night", false);
        assert_eq!(done.started_at, Some(1_798_232_045));
        assert_eq!(done.ended_at, Some(1_798_239_176));
        assert_eq!(done.working_seconds, Some(145));
        let tokens = done.tokens.expect("the token line");
        assert_eq!(tokens.input, 126);
        assert_eq!(tokens.output, 84_548);
        assert!(done.agent.is_some());
        let working = figures_of(None, &file, RECEIPT, "night", true);
        assert_eq!(working.started_at, Some(1_798_232_045));
        assert_eq!(working.ended_at, None);
        assert_eq!(working.working_seconds, Some(145));
        let empty = dir.join("empty.md");
        fs::write(&empty, "# Morning\n").expect("the empty receipt");
        let none = figures_of(None, &empty, "# Morning\n", "night", false);
        assert_eq!(none, Figures::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
