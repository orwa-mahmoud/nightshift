//! Applying a removal: each unit checked again just before it goes, the refusals said in words,
//! and every removal kept in the retention log.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeMap;
use std::path::Path;

use super::archive::{export, Exported};
use nightshift_domain::retention::{
    self as rules, Category, LogLine, Logged, LOG_FILE, LOG_HEADING,
};

use super::expiry::Basis;
use nightshift_domain::freed::Freed;

use super::units::Unit;
use super::{preview_of, state_rel, Judged, Left, Preview, Standing, WHOLE_WORKSPACE};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::said::{said, Said};
use crate::system::lock::PidLock;

/// What an apply did with each approved candidate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// `(path, room given back, category, missing)`: missing when it was already gone, which is not expiry.
    pub removed: Vec<(String, Freed, Option<Category>, bool)>,
    pub skipped: Vec<Left>,
    pub failed: Vec<Left>,
    pub exported: Option<Exported>,
}

pub(super) fn append_log(site: &Site, archive: &str, lines: &[LogLine]) -> Result<(), String> {
    let path = site.state().root().join(archive).join(LOG_FILE);
    if path.is_link() {
        return Err(format!(
            "{} is a link; the retention log is never written through one",
            path.display()
        ));
    }
    let mut text = if is_plain_file(&path) {
        fs::read_to_string(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?
    } else {
        format!("{LOG_HEADING}\n\n")
    };
    for l in lines {
        text.push_str(&rules::log_line(l));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not created: {e}", dir.display()))?;
    }
    crate::system::write::replace(&path, &text)
        .map_err(|e| format!("{} was not written: {e}", path.display()))
}

pub(super) fn line(what: Logged, path: &str, detail: String) -> LogLine {
    LogLine {
        at: crate::system::clock::plain_now(),
        what,
        path: path.to_owned(),
        detail,
    }
}

/// Refuse what no removal may go past: a run armed, rules that do not read, no archive root to
/// record the removal in.
pub(super) fn removal_refusal(p: &Preview) -> Option<Said> {
    if let Some(shift) = &p.armed {
        return Some(if shift == WHOLE_WORKSPACE {
            said!("historyArmed", "refuse to delete while the shift is armed")
        } else {
            said!(
                "historyArmedShift",
                "refuse to delete while the shift {shift} is armed",
                shift = shift
            )
        });
    }
    if p.settings.unreadable {
        return Some(said!(
            "historyRulesUnread",
            "the rules file cannot be read, so nothing was removed"
        ));
    }
    p.archive.is_none().then(|| {
        said!(
            "historyNoArchive",
            "the archive root does not resolve, so no removal could be recorded; nothing was removed"
        )
    })
}

/// That the retention log could not be written, `why`, and what `done` removed before that.
fn not_logged(done: &Applied, why: &str) -> Said {
    if done.removed.is_empty() {
        return said!(
            "historyNotLogged",
            "the retention log was not written ({why}); nothing was removed",
            why = why
        );
    }
    let paths: Vec<&str> = done.removed.iter().map(|r| r.0.as_str()).collect();
    said!(
        "historyRemovedNotLogged",
        "the retention log was not written ({why}); removed: {paths}",
        why = why,
        paths = paths.join(" ")
    )
}

/// Each approved item as it stands under the lock: the ones that still go, and a skip or a
/// missing record for each of the others.
pub(super) fn recheck<'a>(
    site: &Site,
    now: &'a Preview,
    asked: &BTreeMap<String, String>,
    done: &mut Applied,
    log: &mut Vec<LogLine>,
) -> Vec<&'a Judged> {
    let mut going: Vec<&Judged> = Vec::new();
    for (rel, fp) in asked {
        let Some(j) = now.judged.iter().find(|j| j.unit.rel == *rel) else {
            if fs::symlink_metadata(site.state().root().join(rel)).is_err() {
                done.removed
                    .push((rel.clone(), Freed::default(), None, true));
                log.push(line(
                    Logged::Missing,
                    rel,
                    "approved, and already gone before the apply: missing, not expired".into(),
                ));
            } else {
                let why = said!(
                    "leftNotGoverned",
                    "it is no longer an item retention governs"
                );
                log.push(line(Logged::Skipped, rel, why.text.clone()));
                done.skipped.push((rel.clone(), why));
            }
            continue;
        };
        let skip = match &j.standing {
            Standing::Candidate { .. } if j.unit.fingerprint != *fp => {
                Some(said!("leftChanged", "it changed since the preview"))
            }
            Standing::Candidate { .. } | Standing::GoesWith(_) => None,
            Standing::Protected { detail, .. } => Some(said!(
                "leftProtected",
                "it is protected now: {why}",
                why = detail
            )),
            Standing::Excluded(p) => Some(said!(
                "leftExcluded",
                "the exclusion {pattern} keeps it now",
                pattern = p
            )),
            Standing::Kept => Some(said!("leftNotExpired", "nothing expires it now")),
        };
        if let Some(why) = skip {
            log.push(line(Logged::Skipped, rel, why.text.clone()));
            done.skipped.push((rel.clone(), why));
        } else {
            going.push(j);
        }
    }
    going
}

/// Remove the approved candidates, each `(path, fingerprint)` as a preview showed it: under the
/// site lock `held`, every one is judged again with only the approved ones going, and removed
/// only when it is still a candidate with the same fingerprint and nothing kept now needs it.
/// Each removal, skip and missing one is recorded in the retention log; with `export_to`, the
/// approved candidates are exported and verified first, and nothing goes when that fails.
///
/// # Errors
/// A run is armed, the rules do not read, the archive root does not resolve, or the export failed.
pub fn apply(
    site: &Site,
    held: &PidLock,
    approved: &[(String, String)],
    basis: Basis,
    export_to: Option<&Path>,
) -> Result<Applied, Said> {
    apply_in(site, held, approved, basis, export_to, None)
}

/// The same removal, limited to one filed shift's archive folder when `shift` names one.
///
/// # Errors
/// A run is armed, the rules do not read, the archive root does not resolve, or the export failed.
pub fn apply_in(
    site: &Site,
    held: &PidLock,
    approved: &[(String, String)],
    basis: Basis,
    export_to: Option<&Path>,
    shift: Option<&str>,
) -> Result<Applied, Said> {
    let asked: BTreeMap<String, String> = approved
        .iter()
        .filter_map(|(path, fp)| Some((state_rel(site, path)?, fp.clone())))
        .collect();
    let now = preview_of(site, basis, shift, &|u| asked.contains_key(&u.rel));
    if let Some(r) = removal_refusal(&now) {
        return Err(r);
    }
    let archive = now.archive.clone().unwrap_or_default();
    let mut done = Applied::default();
    let mut log: Vec<LogLine> = Vec::new();
    for (path, _) in approved
        .iter()
        .filter(|(p, _)| state_rel(site, p).is_none())
    {
        let why = said!(
            "leftOutside",
            "not a path inside {records}/",
            records = site.records_name()
        );
        done.skipped.push((path.clone(), why));
    }
    let mut going = recheck(site, &now, &asked, &mut done, &mut log);
    if let Some(dir) = export_to.filter(|_| !going.is_empty()) {
        let units: Vec<&Unit> = going.iter().map(|j| &j.unit).collect();
        let exported = export(site, held, &units, dir).map_err(|why| {
            said!(
                "historyNotExported",
                "{why}; nothing was removed",
                why = why
            )
        })?;
        going.retain(|j| exported.items.contains(&j.unit.rel));
        for (rel, why) in &exported.skipped {
            let why = said!("leftNotExported", "not exported: {why}", why = why);
            log.push(line(Logged::Skipped, rel, why.text.clone()));
            done.skipped.push((rel.clone(), why));
        }
        done.exported = Some(exported);
    }
    for j in going {
        expire_one(site, &now, j, &mut done, &mut log);
    }
    append_log(site, &archive, &log).map_err(|e| not_logged(&done, &e))?;
    Ok(done)
}

/// Remove one item that still goes, and record it: expired, or not removed and why.
pub(super) fn expire_one(
    site: &Site,
    now: &Preview,
    j: &Judged,
    done: &mut Applied,
    log: &mut Vec<LogLine>,
) {
    let u = &j.unit;
    let held = done
        .exported
        .as_ref()
        .map(|e| e.archive.clone())
        .or_else(|| now.export_of(u).map(|h| h.archive.clone()));
    let rules_text = match &j.standing {
        Standing::Candidate { rules, .. } => rules.join(", "),
        Standing::GoesWith(shift) => format!("with its filed shift {shift}"),
        _ => String::new(),
    };
    let detail = format!(
        "{}, {rules_text}, {} bytes, {}",
        u.category.word(),
        u.bytes,
        held.map_or_else(|| "not exported".to_owned(), |a| format!("exported to {a}"))
    );
    let freed = crate::system::disk_use::freed_by(&u.path);
    let covered = matches!(j.standing, Standing::GoesWith(_));
    let result = if covered {
        Ok(())
    } else {
        removable(site, u)
            .and_then(|()| crate::system::write::drop_path(&u.path).map_err(|e| system(&e)))
    };
    match result {
        Ok(()) => {
            done.removed
                .push((u.rel.clone(), freed, Some(u.category), false));
            log.push(line(Logged::Expired, &u.rel, detail));
        }
        Err(e) => {
            log.push(line(
                Logged::Skipped,
                &u.rel,
                format!("not removed: {}", e.text),
            ));
            done.failed.push((u.rel.clone(), e));
        }
    }
}

/// What the system said when it would not do it.
fn system(error: &std::io::Error) -> Said {
    said!("leftSystem", "{error}", error = error)
}

/// Whether the item is still a plain file or folder inside the state folder, reached through no
/// link.
pub(super) fn removable(site: &Site, u: &Unit) -> Result<(), Said> {
    let ns = crate::system::fs::resolved(site.state().root()).map_err(|e| system(&e))?;
    let meta = fs::symlink_metadata(&u.path).map_err(|e| system(&e))?;
    if meta.file_type().is_symlink() {
        return Err(said!("leftLink", "it is a link now"));
    }
    let parent = u
        .path
        .parent()
        .and_then(|p| crate::system::fs::resolved(p).ok())
        .ok_or_else(|| said!("leftNoFolder", "its folder does not resolve"))?;
    (parent.starts_with(&ns) && parent.join(u.path.file_name().unwrap_or_default()) != ns)
        .then_some(())
        .ok_or_else(|| {
            said!(
                "leftMoved",
                "it is not inside {records}/ now",
                records = site.records_name()
            )
        })
}
