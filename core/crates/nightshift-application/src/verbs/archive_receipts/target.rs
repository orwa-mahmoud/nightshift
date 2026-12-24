//! Where a shift's records are filed: the archive folder it gets, and one that is there already.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_infra::site::Site;
use nightshift_infra::{archive, archive_journal, drafts, receipts, records, work_target};

use super::fail;
use crate::verbs::is_link;

fn ended_field(site: &Site, key: &str) -> String {
    site.path("ended")
        .and_then(|e| records::field(&e, key))
        .unwrap_or_default()
}

pub(super) fn rel(site: &Site, key: &str) -> String {
    site.layout().relative(key, "").unwrap_or_default()
}

/// Where the record `key` sits inside the shift's archive folder.
pub(super) fn filed(site: &Site, key: &str) -> String {
    nightshift_domain::layout::filed_rel(&rel(site, key)).to_owned()
}

/// Every `.md` page under `group` that is not hidden, relative to it.
pub(super) fn pages_under(group: &Path, only_md: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![group.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if e.file_type().is_ok_and(|t| t.is_file())
                && !name.starts_with('.')
                && (!only_md || Path::new(&name).extension().is_some_and(|x| x == "md"))
            {
                if let Ok(r) = p.strip_prefix(group) {
                    out.push(r.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"));
                }
            }
        }
    }
    out.sort();
    out
}

/// The shift's archive folder: the one a filing already begun was given, else the one the shift
/// claims now. A shift that has ended claims it under the site lock, so two shifts filed at once
/// never take one name.
fn destination(
    site: &Site,
    date: &str,
    shift_id: &str,
    (rotate, begun): (bool, Option<&archive_journal::Journal>),
) -> Result<PathBuf, u8> {
    if let Some(begun) = begun {
        return archive::state_path(site.state().root(), &begun.dest).ok_or_else(|| {
            fail(
                &format!(
                    "the filing of {} was begun into {}, which is not a plain folder inside {}/",
                    begun.run,
                    begun.dest,
                    site.records_name()
                ),
                2,
            )
        });
    }
    let _held = if rotate {
        Some(drafts::hold(site).map_err(|why| fail(&why, 2))?)
    } else {
        None
    };
    archive::group(site, date, shift_id).map_err(|_| fail(&archive::root_outside(site), 2))
}

/// Where this shift's records go and whose they are.
pub(super) struct Target {
    pub(super) shift_id: String,
    pub(super) policy_id: String,
    pub(super) group: PathBuf,
}

/// The id a filing of the shift files it under: the one a filing already begun took, else the one
/// its end record names when it is filed whole or its policy names none, else its policy's.
pub(crate) fn filing_id(
    site: &Site,
    rotate: bool,
    begun: Option<&archive_journal::Journal>,
) -> String {
    let policy_id = work_target::policy_shift_id(site).unwrap_or_default();
    let ended_id = ended_field(site, "shiftId");
    if let Some(begun) = begun {
        begun.shift_id.clone()
    } else if (rotate && !ended_id.is_empty())
        || ((policy_id.is_empty() || policy_id == "unknown") && !ended_id.is_empty())
    {
        ended_id
    } else {
        policy_id
    }
}

pub(super) fn target(
    site: &Site,
    date: &str,
    rotate: bool,
    begun: Option<&archive_journal::Journal>,
) -> Result<Target, u8> {
    let Some(root) = archive::root(site) else {
        return Err(fail(
            &format!(
                "{} — an absolute path, a path with .., or a symlink is not supported",
                archive::root_outside(site)
            ),
            2,
        ));
    };
    let policy_id = work_target::policy_shift_id(site).unwrap_or_default();
    let shift_id = filing_id(site, rotate, begun);
    let group = destination(site, date, &shift_id, (rotate, begun))?;
    let dest = group.join(filed(site, "receipts"));
    let src = receipts::dir(site);
    if is_link(&src) {
        return Err(fail("refuse to write through a symlink receipts path", 2));
    }
    if src.exists() && !src.is_dir() {
        return Err(fail("receipts path is not a directory", 2));
    }
    if [&root, &group, &dest].iter().any(|p| is_link(p)) {
        return Err(fail("refuse to write through a symlink archive path", 2));
    }
    if [&root, &group, &dest]
        .iter()
        .any(|p| p.exists() && !p.is_dir())
    {
        return Err(fail(
            "refuse to write through a non-directory archive path",
            2,
        ));
    }
    Ok(Target {
        shift_id,
        policy_id,
        group,
    })
}
