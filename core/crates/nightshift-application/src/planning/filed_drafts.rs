//! Closing a draft on the archived shift whose unfinished item it was, because the work was done
//! already or is not needed: the draft moves into that shift's folder, and the shift's item says how
//! it was closed.
//!
//! The draft is written at its new place and the item closed before the project's own copy goes, so a
//! closing cut short leaves the draft where it was, and doing it again finishes it.

use crate::system::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::archive::resolve;
use nightshift_domain::carry;
use nightshift_domain::draft::CLOSED;
use nightshift_domain::item_closing::Closing;
use nightshift_domain::record;

use crate::filing::archive;
use crate::filing::carry_forward::{plain_store, put, put_list_over};
use crate::filing::filed_shift;
use crate::filing::filing_git;
use crate::filing::filing_links::place;
use crate::planning::drafts::{closed_at, Kept};
use crate::project::site::Site;
use crate::record::revise::{attempted, revise, Attempt, Revised};
use crate::record::sharing::IGNORE_FILE;
use crate::record::trail;
use crate::system::clock::{local_now, today, Precision};

/// The ignore file of a folder that keeps all it holds out of Git.
const IGNORES_ALL: &str = "*\n";

/// The archived shift whose unfinished item a draft is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The shift's folder in the archive.
    pub shift: PathBuf,
    /// Its punch list.
    list: PathBuf,
    /// What its item and the draft are told apart by.
    identity: String,
}

/// Where `kept` came from, when that is an item an archived shift's list still holds.
///
/// # Errors
/// The list is there and cannot be read.
pub fn origin(site: &Site, kept: &Kept) -> Result<Option<Origin>, String> {
    let root = site.state().root();
    let folder = kept
        .file
        .parent()
        .and_then(|dir| dir.strip_prefix(root).ok());
    let (Some((list, identity)), Some(folder)) = (kept.draft.left_by(), folder) else {
        return Ok(None);
    };
    let list = crate::shift::punch_file::list_of(&root.join(resolve(&place(folder), &list)));
    let archived = archive::root(site).is_some_and(|archive| list.starts_with(archive));
    let Some(shift) = list.parent().filter(|_| archived).map(Path::to_path_buf) else {
        return Ok(None);
    };
    let text = match crate::shift::punch_file::read(&list) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{} cannot be read: {e}", list.display())),
    };
    Ok(carry::carried_from(&text, identity).map(|_| Origin {
        shift,
        identity: identity.to_owned(),
        list,
    }))
}

/// Close `kept` on the shift it came from as `closing`, with the `reason` when one is given: where the
/// draft is now. The caller holds the site lock.
///
/// # Errors
/// A record could not be written, or was edited meanwhile; the draft is still the project's then.
pub fn close(
    site: &Site,
    kept: &Kept,
    origin: &Origin,
    closing: Closing,
    reason: &str,
) -> Result<PathBuf, String> {
    let dest = place_in(site, kept, origin)?;
    let text = fs::read_to_string(&kept.file)
        .map_err(|e| format!("{} cannot be read: {e}", kept.file.display()))?;
    put(
        &dest,
        &filed_text(site, kept, (&text, &dest), closing, reason)?,
    )?;
    close_item(origin, kept, &dest, closing)?;
    match revise(&kept.file, text.as_bytes(), None) {
        Ok(Revised::Done) => Ok(dest),
        Ok(Revised::Changed) => Err(format!(
            "{} was edited while it was moved; run this again",
            kept.file.display()
        )),
        Err(e) => Err(format!("{} was not removed: {e}", kept.file.display())),
    }
}

/// The file `kept` gets in its shift's folder, once it can be written there.
fn place_in(site: &Site, kept: &Kept, origin: &Origin) -> Result<PathBuf, String> {
    let folder = filed_shift::in_folder(site.table(), &origin.shift, "shift-drafts")
        .ok_or("this layout keeps no drafts with a shift")?;
    let name = kept.file.file_name().ok_or("the draft has no file name")?;
    let dest = folder.join(name);
    plain_store(site, &dest)?;
    fs::create_dir_all(&folder).map_err(|e| format!("{} cannot be made: {e}", folder.display()))?;
    keep_private(site, &kept.file, &dest)?;
    Ok(dest)
}

/// Keep a draft that Git ignores at `from` ignored at `dest`: its folder there then ignores all it
/// holds, whatever the project shares of its archive.
fn keep_private(site: &Site, from: &Path, dest: &Path) -> Result<(), String> {
    let shown = || {
        let move_of_it = [(from.to_path_buf(), dest.to_path_buf())];
        filing_git::newly_visible(site, &move_of_it).map(|seen| !seen.is_empty())
    };
    if !shown()? {
        return Ok(());
    }
    put(&dest.with_file_name(IGNORE_FILE), IGNORES_ALL)?;
    if shown()? {
        return Err(format!(
            "Git ignores the draft where it is and would see it at {}; ignore that folder too, or share the drafts",
            dest.display()
        ));
    }
    Ok(())
}

/// The draft's record, which reads `text`, as it is kept at `dest`.
fn filed_text(
    site: &Site,
    kept: &Kept,
    (text, dest): (&str, &Path),
    closing: Closing,
    reason: &str,
) -> Result<String, String> {
    let closed = closed_at(&local_now(Precision::Minute), reason);
    let text = record::set(text, "status", closing.key())
        .and_then(|text| record::set(&text, CLOSED, &closed))
        .ok_or_else(|| format!("{} has no header to change", kept.file.display()))?;
    Ok(match (kept.file.parent(), dest.parent()) {
        (Some(from), Some(to)) => trail::moved(site, &text, from, to),
        _ => text,
    })
}

/// Say on the item the draft was made of how it is closed, with the way to the draft at `dest`.
fn close_item(origin: &Origin, kept: &Kept, dest: &Path, closing: Closing) -> Result<(), String> {
    let list = &origin.list;
    let link = carry::draft_link(
        &kept.draft.title,
        &place(dest.strip_prefix(&origin.shift).unwrap_or(dest)),
        &origin.identity,
    );
    let gave_up = format!("{} changed each time it was read", list.display());
    attempted(gave_up, || {
        let text = crate::shift::punch_file::read(list)
            .map_err(|e| format!("{} cannot be read: {e}", list.display()))?;
        let now = carry::closed_item(&text, &origin.identity, (closing, &today()), &link)
            .ok_or_else(|| format!("{} no longer holds the item", list.display()))?;
        Ok(if now == text || put_list_over(list, &text, &now)? {
            crate::shift::punch_file::home(list).map_err(|e| format!("{}: {e}", list.display()))?;
            Attempt::Done(())
        } else {
            Attempt::Again
        })
    })
}
