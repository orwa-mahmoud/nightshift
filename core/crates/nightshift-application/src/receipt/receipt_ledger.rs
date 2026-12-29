//! The runtime's session ledger for each live item, beside the receipt it draws. A journal is
//! written before the ledger changes, so an interrupted checkpoint is recovered whole on the next
//! refresh. Once a ledger exists, edits to the receipt cannot change it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::receipt_sessions as rs;
use nightshift_domain::session_words::{extra, shift_of, SHIFT_FIELD};
use nightshift_domain::usage_section::{section, Context};

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::keeper_of;
use crate::receipt::receipt_files::rewrite_keeping_time;
use crate::record::shared_text::kept;
use crate::system::clock::{local_time, Precision};
use crate::system::write;

const OVERLAP_UNKNOWN: &str = "Overlap between the dimensions is unknown for this host.";

fn refused(what: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{} is a link", what.display()),
    )
}

fn run_name_ok(name: &str) -> bool {
    !(name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\n']))
}

/// The site of the folder `receipts` of live items, on the shift that holds it; `None` for one
/// anywhere else, such as a folder already filed.
fn site_of(receipts: &Path) -> Option<Site> {
    let up = receipts.parent()?;
    let of_shift = up
        .parent()
        .filter(|shifts| {
            shifts
                .file_name()
                .is_some_and(|n| n == nightshift_domain::layout::SHIFTS_FOLDER)
        })
        .and_then(Path::parent)
        .and_then(keeper_of);
    let (workspace, run) = if let Some(workspace) = of_shift {
        let run = up.file_name()?.to_string_lossy().into_owned();
        if !run_name_ok(&run) {
            return None;
        }
        (workspace, Some(run))
    } else {
        (keeper_of(up)?, named_shift())
    };
    Site::open(&workspace, run).ok()
}

/// The shift the caller names, when it names one.
fn named_shift() -> Option<String> {
    crate::system::env::var("NIGHTSHIFT_SHIFT")
        .ok()
        .filter(|r| !r.is_empty())
}

/// The ledger file of a live item's receipt, kept under the shift's `item-sessions` folder; `None`
/// for a receipt anywhere else, such as one already filed.
#[must_use]
pub fn session_file(receipt: &Path) -> Option<PathBuf> {
    ledger_in(&ledgers_of(receipt.parent()?)?, receipt)
}

/// The folder with the ledgers of the live items whose receipts are in the folder `receipts`; `None`
/// for one anywhere else.
#[must_use]
pub fn ledgers_of(receipts: &Path) -> Option<PathBuf> {
    site_of(receipts)?.path("item-sessions")
}

/// The ledger of `receipt` in the folder `ledgers`.
fn ledger_in(ledgers: &Path, receipt: &Path) -> Option<PathBuf> {
    let name = receipt.file_name()?.to_string_lossy();
    Some(ledgers.join(format!("{name}.tsv")))
}

fn pending(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.pending", file.display()))
}

/// The session lines of a receipt: its journal's when one is pending, its ledger's, or an older
/// receipt's first runtime section.
///
/// # Errors
/// The ledger, its journal or a folder above them is a link.
pub fn session_data(receipt: &Path) -> io::Result<String> {
    session_data_in(receipt.parent().and_then(ledgers_of).as_deref(), receipt)
}

/// [`session_data`] of a receipt whose folder of ledgers is known.
///
/// # Errors
/// As [`session_data`].
pub fn session_data_in(ledgers: Option<&Path>, receipt: &Path) -> io::Result<String> {
    if let Some(file) = ledgers.and_then(|ledgers| ledger_in(ledgers, receipt)) {
        let journal = pending(&file);
        let dir = file.parent().unwrap_or(Path::new(""));
        for path in [
            dir,
            dir.parent().unwrap_or(dir),
            file.as_path(),
            journal.as_path(),
        ] {
            if path.is_link() {
                return Err(refused(path));
            }
        }
        if journal.holds_file() {
            let text = fs::read_to_string(&journal)?;
            return Ok(text
                .split_once('\n')
                .map_or(String::new(), |(_, rest)| rest.to_owned()));
        }
        if file.holds_file() {
            return fs::read_to_string(&file);
        }
    }
    if !is_plain_file(receipt) {
        return Ok(String::new());
    }
    Ok(rs::session_data(&fs::read_to_string(receipt)?))
}

/// A receipts repository made before the ledger existed learns to leave it out.
///
/// # Errors
/// The ignore file is a link or cannot be written.
pub fn ignore_sessions(receipt: &Path) -> io::Result<()> {
    let Some(ns) = receipt.parent().and_then(Path::parent) else {
        return Ok(());
    };
    let site = keeper_of(ns).and_then(|workspace| Site::open(&workspace, named_shift()).ok());
    let Some(site) = site else {
        return Ok(());
    };
    if !site.path("receipts-repo").is_some_and(|p| p.holds_folder())
        || site.path("item-sessions") != Some(ns.join(".item-sessions"))
    {
        return Ok(());
    }
    let Some(ignore) = site.path("gitignore") else {
        return Ok(());
    };
    if ignore.is_link() {
        return Err(refused(&ignore));
    }
    let text = fs::read_to_string(&ignore).unwrap_or_default();
    let listed = text.lines().any(|l| {
        let l = l.strip_prefix('/').unwrap_or(l);
        l.strip_prefix(".item-sessions/")
            .is_some_and(|rest| rest.chars().all(char::is_whitespace))
    });
    if listed {
        return Ok(());
    }
    write::append(&ignore, "\n.item-sessions/\n")
}

fn write_state(file: &Path, text: &str) -> io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new(""));
    for path in [dir, dir.parent().unwrap_or(dir), file] {
        if path.is_link() {
            return Err(refused(path));
        }
    }
    fs::create_dir_all(dir)?;
    write::replace(file, &format!("{text}\n"))
}

/// Store a receipt's session lines in its ledger.
///
/// # Errors
/// The ledger could not be written.
pub fn store_sessions(receipt: &Path, data: &str) -> io::Result<()> {
    let Some(file) = session_file(receipt) else {
        return Ok(());
    };
    ignore_sessions(receipt)?;
    write_state(&file, data)
}

/// Let the receipt itself say who worked its item: it came with a pull, and tells more than the
/// ledger this computer kept of its own sessions. A receipt that tells of none keeps its ledger.
///
/// # Errors
/// The receipt could not be read, or its ledger not removed.
pub fn follow_receipt(receipt: &Path) -> io::Result<()> {
    let Some(file) = session_file(receipt).filter(|_| is_plain_file(receipt)) else {
        return Ok(());
    };
    if rs::session_data(&fs::read_to_string(receipt)?).is_empty() {
        return Ok(());
    }
    forget_sessions(receipt)?;
    match fs::remove_file(pending(&file)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Drop a receipt's ledger, after the receipt moved to another name.
///
/// # Errors
/// A folder above the ledger is a link, or it could not be removed.
pub fn forget_sessions(receipt: &Path) -> io::Result<()> {
    let Some(file) = session_file(receipt) else {
        return Ok(());
    };
    let dir = file.parent().unwrap_or(Path::new(""));
    if dir.is_link() || dir.parent().unwrap_or(dir).is_link() {
        return Err(refused(dir));
    }
    match fs::remove_file(&file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn local(e: &str) -> Option<String> {
    nightshift_domain::words::is_digits(e)
        .then(|| local_time(e.parse().ok()?, Precision::Minute))
        .flatten()
}

/// The host's note on how its token dimensions overlap.
#[must_use]
pub fn overlap(host: &str) -> String {
    hosts::field(host, "USAGE_OVERLAP")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| OVERLAP_UNKNOWN.to_owned())
}

/// The usage section for some session lines, with the local clock and the hosts' overlap notes.
#[must_use]
pub fn usage_section(data: &str) -> String {
    section(
        data,
        &Context {
            local_time: &local,
            overlap: &overlap,
        },
    )
}

/// Draw the receipt's runtime section from `data`. A receipt that does not exist yet is created
/// with its heading; one that does keeps its modification time.
///
/// # Errors
/// The receipt is a link, or it could not be written.
pub fn redraw(receipt: &Path, label: &str, data: &str) -> io::Result<()> {
    if receipt.is_link() {
        return Err(refused(receipt));
    }
    if let Some(dir) = receipt.parent() {
        fs::create_dir_all(dir)?;
    }
    let fresh = !receipt.holds_file();
    if fresh {
        fs::write(receipt, format!("# {label}\n"))?;
    }
    let text = fs::read_to_string(receipt)?;
    let section = if data.trim().is_empty() {
        String::new()
    } else {
        usage_section(data)
    };
    let section = match receipt.parent().and_then(site_of) {
        Some(site) => kept(&site, receipt, &section),
        None => section,
    };
    let next = rs::redraw(&text, &section);
    if fresh {
        write::replace(receipt, &next)
    } else {
        rewrite_keeping_time(receipt, &next)
    }
}

/// Finish a checkpoint an interrupted write left in its journal.
///
/// # Errors
/// The journal could not be read or the receipt redrawn.
pub fn refresh(receipt: &Path) -> io::Result<()> {
    let Some(file) = session_file(receipt) else {
        return Ok(());
    };
    let journal = pending(&file);
    if journal.is_link() {
        return Err(refused(&journal));
    }
    if !journal.holds_file() {
        return Ok(());
    }
    let label = fs::read_to_string(&journal)?
        .split('\n')
        .next()
        .unwrap_or("")
        .to_owned();
    let data = trimmed(&session_data(receipt)?);
    store_sessions(receipt, &data)?;
    redraw(receipt, &label, &data)?;
    fs::remove_file(journal)
}

fn trimmed(text: &str) -> String {
    text.trim_end_matches('\n').to_owned()
}

/// Write session lines through the journal: the journal first, then the ledger and the receipt,
/// then the journal goes.
fn commit(receipt: &Path, label: &str, data: &str) -> io::Result<()> {
    ignore_sessions(receipt)?;
    let file = session_file(receipt);
    if let Some(file) = &file {
        write_state(&pending(file), &format!("{label}\n{data}"))?;
    }
    store_sessions(receipt, data)?;
    redraw(receipt, label, data)?;
    if let Some(file) = file {
        match fs::remove_file(pending(&file)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Add one session to an item's receipt and redraw its section. `row` is the seven positional
/// fields and any named ones; `run`, the shift that worked the session, is added when the row does
/// not name one. A session already recorded, by its row or its checkpoint, only finishes a
/// pending write.
///
/// # Errors
/// The ledger or the receipt could not be written.
pub fn add_session(receipt: &Path, label: &str, row: &str, run: Option<&str>) -> io::Result<()> {
    if receipt.is_link() {
        return Ok(());
    }
    let mut data = trimmed(&session_data(receipt)?);
    if data.is_empty() && is_plain_file(receipt) {
        data = trimmed(&rs::legacy_sessions(&fs::read_to_string(receipt)?));
    }
    let mut row = row.to_owned();
    if let Some(run) = run.filter(|r| !r.is_empty()) {
        if shift_of(&row).is_empty() {
            row.push(' ');
            row.push_str(SHIFT_FIELD);
            row.push('=');
            row.push_str(run);
        }
    }
    let key = extra(&row, "checkpoint");
    if data
        .split('\n')
        .any(|prior| prior == row || (!key.is_empty() && extra(prior, "checkpoint") == key))
    {
        return refresh(receipt);
    }
    let joined: Vec<&str> = data
        .split('\n')
        .chain(std::iter::once(row.as_str()))
        .filter(|l| !l.is_empty())
        .collect();
    commit(receipt, label, &joined.join("\n"))
}

/// Put `data` in place of a receipt's session lines and draw its section again. A receipt left with
/// no session and no words of anybody goes.
///
/// # Errors
/// The ledger or the receipt could not be written, or the receipt not removed.
pub fn replace_sessions(receipt: &Path, label: &str, data: &str) -> io::Result<()> {
    if receipt.is_link() {
        return Err(refused(receipt));
    }
    if data.is_empty() && !crate::receipt::receipts::is_written(receipt) {
        forget_sessions(receipt)?;
        return match fs::remove_file(receipt) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    commit(receipt, label, data)
}

/// Give the session that closed at `checkpoint` the Cursor turns that cover it, replacing any it
/// had; `model` fills a Cursor host recorded before its model was known.
///
/// # Errors
/// The ledger or the receipt could not be written.
pub fn set_turns(
    receipt: &Path,
    label: &str,
    checkpoint: &str,
    turns: &str,
    model: &str,
) -> io::Result<()> {
    if !is_plain_file(receipt) {
        return Ok(());
    }
    let data = trimmed(&session_data(receipt)?);
    if data.is_empty() {
        return Ok(());
    }
    let next = trimmed(&rs::set_turns(&data, checkpoint, turns, model));
    if next == data {
        return Ok(());
    }
    commit(receipt, label, &next)
}

/// Give every receipt the name its item's label calls for now, carrying its ledger, its evidence
/// folder and the links to both. A name already taken, by the receipt or its folder, is left.
///
/// # Errors
/// A receipt could not be renamed or its records moved; every item is still tried.
pub fn rename_receipts(site: &Site) -> io::Result<()> {
    let dir = crate::receipt::receipts::dir(site);
    let Some(punch) = site.path("punch-list").filter(|p| p.holds_file()) else {
        return Ok(());
    };
    if !crate::project::state_dir::is_plain_folder(&dir) {
        return Ok(());
    }
    let text = crate::shift::punch_file::read(&punch)?;
    let mut result = Ok(());
    for item in nightshift_domain::punch::items(&text) {
        if item.id.is_empty() {
            continue;
        }
        let Some(from) = crate::receipt::receipts::find_id(&dir, &item.id)
            .or_else(|| crate::receipt::receipts::legacy_file(&dir, &item.label))
        else {
            continue;
        };
        let want = dir.join(format!(
            "{}.md",
            crate::receipt::receipts::want(site, &item.label, &item.id)
        ));
        if from == want || want.is_there() || want.is_link() {
            continue;
        }
        let (old_folder, new_folder) = (from.with_extension(""), want.with_extension(""));
        if old_folder.holds_folder() && (new_folder.is_there() || new_folder.is_link()) {
            continue;
        }
        result = result.and(move_receipt(&dir, &from, &want));
    }
    result
}

fn move_receipt(dir: &Path, from: &Path, want: &Path) -> io::Result<()> {
    refresh(from)?;
    if session_file(from).is_some_and(|f| f.holds_file()) {
        store_sessions(want, &trimmed(&session_data(from)?))?;
    }
    fs::rename(from, want)?;
    let name = |p: &Path| {
        p.file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned())
    };
    let forgot = forget_sessions(from);
    let moved = crate::receipt::receipt_files::evidence_move(dir, &name(from), &name(want));
    let linked = crate::receipt::receipt_files::relink(dir, &name(from), &name(want));
    forgot.and(moved).and(linked)
}

/// An index row's usage cells for a receipt. A receipt with no token marker of its own is read
/// from its `x-` sidecar when one exists.
#[must_use]
pub fn usage_cells(receipt: &Path) -> nightshift_domain::receipt_cells::Cells {
    usage_cells_with(receipt, session_data(receipt).ok().as_deref())
}

/// [`usage_cells`] of a receipt whose session lines are read already; `None` when they cannot be.
pub fn usage_cells_with(
    receipt: &Path,
    sessions: Option<&str>,
) -> nightshift_domain::receipt_cells::Cells {
    let own = fs::read(receipt)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned());
    let marked = own
        .as_deref()
        .is_some_and(|t| t.contains("exact:") || t.contains("<!-- tokens "));
    let sidecar = receipt.with_file_name(format!(
        "x-{}",
        receipt
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned())
    ));
    let text = if !marked && sidecar.holds_file() {
        fs::read(&sidecar)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    } else {
        own
    };
    let exact = sessions.and_then(nightshift_domain::receipt_cells::exact_time);
    nightshift_domain::receipt_cells::usage_cells(text.as_deref(), exact)
}
