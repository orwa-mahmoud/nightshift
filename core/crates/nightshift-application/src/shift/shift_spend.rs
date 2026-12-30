//! What a shift spent with its agents, wherever its folder is.

use std::io;
use std::path::Path;

use nightshift_domain::layout::{LayoutTable, SEGMENTS_FILE};
use nightshift_domain::session_spend;
use nightshift_domain::shift_records::{Model, Tokens};

use crate::filing::filed_shift::{agents_folder, in_folder};
use crate::receipt::receipt_ledger::session_data;
use crate::record::record_files;

/// The usage segments files of the shift in `dir` and of its agents.
fn segments(table: &LayoutTable, dir: &Path) -> io::Result<Vec<String>> {
    let agents = agents_folder(dir);
    let mut all = Vec::new();
    let folders = record_files::entries(&agents)?.0;
    for folder in std::iter::once(dir.to_owned()).chain(folders.iter().map(|n| agents.join(n))) {
        if let Some(usage) = in_folder(table, &folder, "usage") {
            all.extend(record_files::text(&usage.join(SEGMENTS_FILE))?);
        }
    }
    Ok(all)
}

/// What the shift in `dir` and its agents spent by host and model, `lines` being their sessions.
///
/// # Errors
/// A record is there but cannot be read.
pub fn by_model(
    table: &LayoutTable,
    dir: &Path,
    lines: &[&str],
) -> io::Result<Vec<(Model, Tokens)>> {
    Ok(session_spend::by_model(&segments(table, dir)?, lines))
}

/// All that the shift in `dir` and its agents spent.
///
/// # Errors
/// A record is there but cannot be read.
pub fn whole(table: &LayoutTable, dir: &Path) -> io::Result<Tokens> {
    let mut data = String::new();
    if let Some(receipts) = in_folder(table, dir, "receipts") {
        for name in record_files::entries(&receipts)?.1 {
            if Path::new(&name).extension().is_some_and(|x| x == "md") {
                data += &session_data(&receipts.join(name))?;
            }
        }
    }
    let lines: Vec<&str> = data.lines().collect();
    Ok(session_spend::whole(&segments(table, dir)?, &lines))
}
