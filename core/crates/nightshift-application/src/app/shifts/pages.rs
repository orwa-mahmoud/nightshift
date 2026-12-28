//! A shift's receipts, their pictures and its timeline, each read as one page.

use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::receipt::receipts_index;
use crate::receipt::receipts_index::TIMELINE_FILE;
use crate::record::record_files;
use nightshift_domain::byte_range::{self, Asked, Part};

use super::one;
use super::papers::{ReceiptLink, RECEIPT_SUFFIX};
use crate::app::contract::number;
use crate::app::records::{folder_of, in_folder, layout, text, unreadable, RecordError};

/// A receipt's id, project-relative path, item and text.
///
/// # Errors
/// No such shift or receipt, or it cannot be read.
pub fn receipt(
    project: &Path,
    shift_id: &str,
    receipt_id: &str,
) -> Result<(ReceiptLink, String), RecordError> {
    let (shift, _) = one(project, shift_id)?;
    let link = shift
        .receipts
        .into_iter()
        .find(|r| r.id == receipt_id)
        .ok_or(RecordError::NotFound)?;
    let markdown = text(&receipt_file(&shift.dir, receipt_id)?)?.ok_or(RecordError::NotFound)?;
    Ok((link, markdown))
}

/// Where the shift in `dir` keeps the receipt `receipt_id`.
///
/// # Errors
/// The layout table cannot be read.
pub fn receipt_file(dir: &Path, receipt_id: &str) -> Result<PathBuf, RecordError> {
    Ok(in_folder(&layout()?, dir, "receipts")?.join(format!("{receipt_id}{RECEIPT_SUFFIX}")))
}

/// The type a receipts-relative image path is served as; `None` for a path that steps outside its
/// folder or names a type the app does not serve.
#[must_use]
pub fn image_type(path: &str) -> Option<&'static str> {
    type_in("RECEIPT_IMAGE_TYPES", path)
}

/// The type a receipts-relative recording is served as; `None` as for [`image_type`].
#[must_use]
pub fn clip_type(path: &str) -> Option<&'static str> {
    type_in("RECEIPT_CLIP_TYPES", path)
}

/// The type the contract's `table` gives a receipts-relative path by its extension.
fn type_in(table: &str, path: &str) -> Option<&'static str> {
    if path.is_empty() || path.contains('\\') || path.contains('\0') || path.starts_with('/') {
        return None;
    }
    if path
        .split('/')
        .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    let extension = path.rsplit('.').next()?.to_ascii_lowercase();
    crate::app::contract::entries(table)
        .iter()
        .find(|(k, _)| *k == extension)
        .map(|(_, v)| *v)
}

/// The timeline of a shift that is still in its place, drawn from its records; `None` where `file`,
/// the one drawn before, is the one to show, as for a shift in the archive.
fn timeline_now(project: &Path, shift_id: &str, file: &Path) -> Option<String> {
    let site = Site::open(project, Some(shift_id.to_owned())).ok()?;
    let is_its_own = crate::receipt::receipts::dir(&site).join(TIMELINE_FILE) == file;
    is_its_own
        .then(|| receipts_index::timeline_now(&site))
        .flatten()
}

/// A recording of the shift's receipts folder, or the part of it a player asked for.
pub struct Clip {
    pub kind: &'static str,
    /// How many bytes the whole recording holds.
    pub length: u64,
    pub sent: ClipSent,
}

/// What of a recording goes out.
pub enum ClipSent {
    Whole(Vec<u8>),
    Part(Part, Vec<u8>),
    /// The part asked for starts past its end.
    Outside,
}

/// A recording of the shift's receipts folder, as `range`, the request's `Range` header, asks.
///
/// # Errors
/// No such shift or recording, a path the app does not serve, or a recording asked for whole that
/// is too large to send at once.
pub fn clip(
    project: &Path,
    shift_id: &str,
    path: &str,
    range: Option<&str>,
) -> Result<Clip, RecordError> {
    let kind = clip_type(path).ok_or(RecordError::NotFound)?;
    let dir = folder_of(project, shift_id)?.ok_or(RecordError::NotFound)?;
    let file = in_folder(&layout()?, &dir, "receipts")?.join(path);
    let failed = |e: std::io::Error| unreadable(&file, &e);
    let length = record_files::length(&file)
        .map_err(failed)?
        .ok_or(RecordError::NotFound)?;
    let sent = match byte_range::asked(range, length, number("RECEIPT_CLIP_PART_BYTES")) {
        Asked::Outside => ClipSent::Outside,
        Asked::Whole => ClipSent::Whole(
            record_files::bytes(&file, number("RECEIPT_IMAGE_MAX_BYTES"))
                .map_err(failed)?
                .ok_or(RecordError::NotFound)?,
        ),
        Asked::Part(part) => ClipSent::Part(
            part,
            record_files::part(&file, part.first, part.last)
                .map_err(failed)?
                .ok_or(RecordError::NotFound)?,
        ),
    };
    Ok(Clip { kind, length, sent })
}

/// An image from the shift's receipts folder and its type.
///
/// # Errors
/// No such shift or image, a path the app does not serve, or an image too large to send.
pub fn image(
    project: &Path,
    shift_id: &str,
    path: &str,
) -> Result<(Vec<u8>, &'static str), RecordError> {
    let kind = image_type(path).ok_or(RecordError::NotFound)?;
    let dir = folder_of(project, shift_id)?.ok_or(RecordError::NotFound)?;
    let table = layout()?;
    let file = in_folder(&table, &dir, "receipts")?.join(path);
    if path == TIMELINE_FILE {
        if let Some(drawn) = timeline_now(project, shift_id, &file) {
            return Ok((drawn.into_bytes(), kind));
        }
    }
    let bytes = record_files::bytes(&file, number("RECEIPT_IMAGE_MAX_BYTES"))
        .map_err(|e| unreadable(&file, &e))?
        .ok_or(RecordError::NotFound)?;
    Ok((bytes, kind))
}
