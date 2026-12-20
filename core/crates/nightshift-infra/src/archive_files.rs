//! Filing one shift's records into its archive folder: the punch list, the shift log, the review
//! files with a pointer left live.

use std::fs;
use std::path::{Component, Path, PathBuf};

use nightshift_domain::archive as arc;
use nightshift_domain::inbox;
use nightshift_domain::plan::{split_items, Split};
use nightshift_domain::punch;
use nightshift_domain::record;

use crate::older_records;
use crate::paths::{relative, resolved};
use crate::revise::{attempted, revise, Attempt, Revised};
use crate::shift_page::REVIEW_DISPOSITIONS;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::write;

/// What closes a plan record's entries.
pub const PLAN_RECORD_CLOSED: &str = "captured|dropped";

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Why filing stopped: 2 a write or check failed, 3 a different record is already filed.
pub type Failure = u8;

/// The live record at `path`, which read `seen`, as `now`, or gone; false when it was edited since.
fn put_over(path: &Path, seen: &str, now: Option<&str>) -> Result<bool, Failure> {
    match revise(path, seen.as_bytes(), now.map(str::as_bytes)) {
        Ok(revised) => Ok(revised == Revised::Done),
        Err(e) => {
            eprintln!("archive-receipts: {} was not written: {e}", path.display());
            Err(2)
        }
    }
}

/// Whether a filed copy may be written at `dest`: nothing there, or a plain file.
#[must_use]
pub fn dest_ok(dest: &Path) -> bool {
    !is_link(dest) && (!dest.exists() || dest.is_file())
}

/// The folder, relative to the state folder, of the live record at the layout path `rel`.
fn live_folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn tmp_relocated(text: &str, live: &str, dest: &Path, group: &Path, ns: &Path) -> Option<String> {
    crate::archive::relocate_text(text, live, dest, group, ns)
}

/// Remove a partial copy a failed write left; one already gone is fine.
fn discard(path: &Path) {
    if let Err(e) = fs::remove_file(path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("archive-receipts: could not remove {}: {e}", path.display());
        }
    }
}

fn upto_items(text: &str) -> String {
    let mut out = String::new();
    for line in text.split_terminator('\n') {
        out.push_str(line);
        out.push('\n');
        if line
            .strip_suffix('\r')
            .unwrap_or(line)
            .strip_prefix("## Items")
            .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            break;
        }
    }
    out
}

/// File the ended shift's ticked items into `group` at the path the list has live, and take them
/// out of the live list; with nothing open or stopped the whole list is filed and the live one
/// goes. Returns the filed path, or `None` when an open list has nothing ticked.
///
/// # Errors
/// 3 when a list with a different contract is already filed there; 2 when a write failed.
pub fn punch_list(site: &Site, group: &Path) -> Result<Option<PathBuf>, Failure> {
    attempted(2, || punch_list_once(site, group))
}

/// [`punch_list`] once: again when the live list was edited meanwhile.
fn punch_list_once(site: &Site, group: &Path) -> Result<Attempt<Option<PathBuf>>, Failure> {
    let ns = site.state().root();
    let (Some(live), Some(rel)) = (
        site.path("punch-list"),
        site.layout().relative("punch-list", ""),
    ) else {
        return Ok(Attempt::Done(None));
    };
    if !is_plain_file(&live) {
        return Ok(Attempt::Done(None));
    }
    let text = fs::read_to_string(&live).map_err(|_| 2_u8)?;
    let ticked = punch::items(&text)
        .iter()
        .filter(|i| i.state.as_str() == "ticked")
        .count();
    let (open, stopped) = (
        punch::count_boxes(&text, ' '),
        punch::count_boxes(&text, '-'),
    );
    if ticked == 0 && (open > 0 || stopped > 0) {
        return Ok(Attempt::Done(None));
    }
    let dest = group.join(nightshift_domain::layout::filed_rel(&rel));
    if !dest_ok(&dest) {
        return Err(2);
    }
    fs::create_dir_all(dest.parent().ok_or(2_u8)?).map_err(|_| 2_u8)?;
    let live_dir = live_folder(&rel);
    let chunk = tmp_relocated(
        &split_items(&text, Split::Ticked),
        live_dir,
        &dest,
        group,
        ns,
    )
    .ok_or(2_u8)?;
    let closed = tmp_relocated(
        &split_items(&text, Split::Closed),
        live_dir,
        &dest,
        group,
        ns,
    )
    .ok_or(2_u8)?;
    if dest.exists() {
        let filed = fs::read_to_string(&dest).map_err(|_| 2_u8)?;
        if upto_items(&closed) != upto_items(&filed) {
            return Err(3);
        }
        let missing = arc::missing_blocks(&filed, &chunk);
        if !missing.is_empty() {
            write::replace(&dest, &arc::insert_items_text(&filed, &missing)).map_err(|_| 2_u8)?;
        }
    } else if write::replace(&dest, &closed).is_err() {
        discard(&dest);
        return Err(2);
    }
    if !arc::missing_blocks(&fs::read_to_string(&dest).map_err(|_| 2_u8)?, &chunk).is_empty() {
        return Err(2);
    }
    let left = (open > 0 || stopped > 0).then(|| arc::drop_ticked(&text));
    let done = put_over(&live, &text, left.as_deref())?;
    Ok(if done {
        Attempt::Done(Some(dest))
    } else {
        Attempt::Again
    })
}

/// Move the shift log into `group` and start the live one again under its heading; a log filed
/// there before keeps every line and gains the new ones. `None` when the log holds nothing past
/// its heading.
///
/// # Errors
/// A write failed.
pub fn journal(site: &Site, group: &Path) -> Result<Option<PathBuf>, Failure> {
    attempted(2, || journal_once(site, group))
}

/// [`journal`] once: again when the live log was edited meanwhile.
fn journal_once(site: &Site, group: &Path) -> Result<Attempt<Option<PathBuf>>, Failure> {
    let (Some(live), Some(rel)) = (
        site.path("shift-log"),
        site.layout().relative("shift-log", ""),
    ) else {
        return Ok(Attempt::Done(None));
    };
    if !is_plain_file(&live) {
        return Ok(Attempt::Done(None));
    }
    let text = fs::read_to_string(&live).map_err(|_| 2_u8)?;
    let first = text.split('\n').next().unwrap_or("").trim_end_matches('\r');
    let head = if first.starts_with("# ") {
        first.to_owned()
    } else {
        "# Shift Log".to_owned()
    };
    let body: Vec<&str> = text
        .split_terminator('\n')
        .enumerate()
        .filter(|(i, l)| !(*i == 0 && *l == head))
        .map(|(_, l)| l)
        .collect();
    if !body.iter().any(|l| !l.trim().is_empty()) {
        return Ok(Attempt::Done(None));
    }
    let dest = group.join(nightshift_domain::layout::filed_rel(&rel));
    if !dest_ok(&dest) {
        return Err(2);
    }
    fs::create_dir_all(dest.parent().ok_or(2_u8)?).map_err(|_| 2_u8)?;
    let merged = if dest.is_file() {
        // A filing cut short before the live log started again has these lines there already.
        let filed = fs::read_to_string(&dest).map_err(|_| 2_u8)?;
        crate::shift_folder::merged_log(&format!("{head}\n{}\n", body.join("\n")), &filed)
    } else {
        text.clone()
    };
    write::replace(&dest, &merged).map_err(|_| 2_u8)?;
    let done = put_over(&live, &text, Some(&format!("{head}\n")))?;
    Ok(if done {
        Attempt::Done(Some(dest))
    } else {
        Attempt::Again
    })
}

/// Whether nothing of the owner's is left in a review page: no entry and no paragraph below its rule.
#[must_use]
pub fn page_stub(file: &Path) -> bool {
    if !is_plain_file(file) {
        return false;
    }
    let ib = inbox::read(&fs::read_to_string(file).unwrap_or_default());
    ib.keys().is_empty() && ib.strays().is_empty()
}

/// Move every answered decision file into the shift's folder, at its live path. One that differs
/// from the decision filed under its name stays, and is named.
fn answered(site: &Site, group: &Path) -> Result<Vec<String>, Failure> {
    let mut kept = Vec::new();
    let (Some(dir), Some(rel)) = (site.path("parked"), site.layout().relative("parked", "")) else {
        return Ok(kept);
    };
    for f in md_files(&dir) {
        let status = record::get(&fs::read_to_string(&f).unwrap_or_default(), "status");
        if status.is_empty() || status == "open" {
            continue;
        }
        let to = group.join(nightshift_domain::layout::filed_rel(&rel));
        let dest = to.join(f.file_name().ok_or(2_u8)?);
        if !dest_ok(&dest) || fs::create_dir_all(&to).is_err() {
            return Err(2);
        }
        if !dest.exists() {
            fs::rename(&f, &dest).map_err(|_| 2_u8)?;
        } else if crate::archive::same(&f, &dest, Some((group, site.state().root()))) {
            fs::remove_file(&f).map_err(|_| 2_u8)?;
        } else {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            kept.push(format!(
                "{name} (a different decision is already filed under that name)"
            ));
        }
    }
    Ok(kept)
}

fn md_files(dir: &Path) -> Vec<PathBuf> {
    if !is_plain_folder(dir) {
        return Vec::new();
    }
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                is_plain_file(p)
                    && p.extension().is_some_and(|x| x == "md")
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            })
            .collect()
    });
    v.sort();
    v
}

/// File the handled entries of a live review file (`snag-log`, `parking-lot` or `plan-record`)
/// into `group`, and leave one pointer to the filed copy. Returns the decisions that stay live
/// though they were answered, each with why.
///
/// # Errors
/// A write or a read-back check failed.
pub fn review_source(
    site: &Site,
    key: &str,
    group: &Path,
    label: &str,
) -> Result<Vec<String>, Failure> {
    let kept = if key == "parking-lot" {
        answered(site, group)?
    } else {
        Vec::new()
    };
    attempted(2, || review_source_once(site, key, group, label))?;
    Ok(kept)
}

/// The entries of [`review_source`] once: again when the live file was edited meanwhile.
fn review_source_once(
    site: &Site,
    key: &str,
    group: &Path,
    label: &str,
) -> Result<Attempt<()>, Failure> {
    let ns = site.state().root();
    let (Some(live), Some(rel)) = (site.path(key), site.layout().relative(key, "")) else {
        return Err(2);
    };
    if !is_plain_file(&live) {
        return Ok(Attempt::Done(()));
    }
    let text = fs::read_to_string(&live).map_err(|_| 2_u8)?;
    if !has_entries(&text) {
        return Ok(Attempt::Done(()));
    }
    let dest = group.join(nightshift_domain::layout::filed_rel(&rel));
    if !dest.starts_with(ns) || !dest_ok(&dest) {
        return Err(2);
    }
    let (left, filed) = if key == "plan-record" {
        notebook(site, &text, group)?
    } else {
        inbox::read(&text).split(REVIEW_DISPOSITIONS, false)
    };
    if filed.is_empty() {
        return Ok(Attempt::Done(()));
    }
    file_entries(&dest, (&text, &filed), live_folder(&rel), group, ns)?;
    leave_pointer((&live, &text), &dest, label, left)
}

/// The planning notebook split into what stays and what is filed at `group`: its closed entries,
/// but for those of a plan that waits or of another shift.
fn notebook(site: &Site, text: &str, group: &Path) -> Result<(String, String), Failure> {
    let dir = group.strip_prefix(site.state().root()).map_err(|_| 2_u8)?;
    let others = older_records::of_others(site, &crate::filing_links::place(dir)).map_err(|e| {
        eprintln!("archive-receipts: {e}");
        2_u8
    })?;
    Ok(inbox::read(text)
        .part(|entry| inbox::handled(entry, PLAN_RECORD_CLOSED) && !others.contains(entry)))
}

/// The live review file at `live`, which read `text`, rewritten as what stays in it, `left`, with a
/// pointer named `label` to where its entries were filed, `dest`; again when it was edited since.
///
/// # Errors
/// `dest` has no relative path from `live`, or the write failed.
pub(crate) fn leave_pointer(
    (live, text): (&Path, &str),
    dest: &Path,
    label: &str,
    left: String,
) -> Result<Attempt<()>, Failure> {
    let from = live.parent().map_or_default(|p| p.display().to_string());
    let prel = relative(&from, &dest.display().to_string());
    if prel.is_empty() || nightshift_domain::path_text::is_absolute(&prel) {
        return Err(2);
    }
    let out = with_line(left, &arc::pointer_line(label, &prel));
    let done = put_over(live, text, Some(&out))?;
    Ok(if done {
        Attempt::Done(())
    } else {
        Attempt::Again
    })
}

/// The `filed` entries of the review file `text` written into the group's copy at `dest`, its
/// links relocated: appended to a copy already there, else a new copy under the file's head; then
/// read back to check every entry landed.
///
/// # Errors
/// A write failed, or the copy does not hold every entry once written.
fn file_entries(
    dest: &Path,
    (text, filed): (&str, &str),
    live: &str,
    group: &Path,
    ns: &Path,
) -> Result<(), Failure> {
    file_under(dest, (&arc::review_head(text), filed), live, group, ns)
}

/// As [`file_entries`], with `head` as what a new copy opens with.
///
/// # Errors
/// As for [`file_entries`].
pub(crate) fn file_under(
    dest: &Path,
    (head, filed): (&str, &str),
    live: &str,
    group: &Path,
    ns: &Path,
) -> Result<(), Failure> {
    fs::create_dir_all(dest.parent().ok_or(2_u8)?).map_err(|_| 2_u8)?;
    let chunk = tmp_relocated(filed, live, dest, group, ns).ok_or(2_u8)?;
    if dest.exists() {
        append_missing(dest, &chunk)?;
    } else {
        let view = format!("{head}\n{}", arc::missing_blocks("", filed));
        let first = tmp_relocated(&view, live, dest, group, ns).ok_or(2_u8)?;
        if write::replace(dest, &first).is_err() {
            discard(dest);
            return Err(2);
        }
    }
    if arc::missing_blocks(&fs::read_to_string(dest).map_err(|_| 2_u8)?, &chunk).is_empty() {
        Ok(())
    } else {
        Err(2)
    }
}

/// Whether a review file holds any entry, its `Filed:` pointers aside.
fn has_entries(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("- ") && !l.starts_with("- Filed:"))
}

/// The blocks of `chunk` that `dest` does not hold yet, appended to it.
fn append_missing(dest: &Path, chunk: &str) -> Result<(), Failure> {
    let have = fs::read_to_string(dest).map_err(|_| 2_u8)?;
    let missing = arc::missing_blocks(&have, chunk);
    if missing.is_empty() {
        return Ok(());
    }
    let sep = if have.is_empty() || have.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    write::replace(dest, &format!("{have}{sep}{missing}")).map_err(|_| 2_u8)
}

/// `text` with `line` as its last line, unless a line of it already reads so.
fn with_line(mut text: String, line: &str) -> String {
    if text.lines().any(|l| l == line) {
        return text;
    }
    if text.lines().last().is_some_and(|l| !l.trim().is_empty()) {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    text
}

/// One snag per Filed pointer whose target is not a readable file inside the state folder.
///
/// # Errors
/// The snag log could not be written.
pub fn check_pointers(site: &Site) -> Result<(), Failure> {
    let Some(snag) = site.path("snag-log") else {
        return Ok(());
    };
    let ns = resolved(site.state().root());
    for key in ["snag-log", "parking-lot", "plan-record"] {
        let Some(live) = site.path(key).filter(|l| is_plain_file(l)) else {
            continue;
        };
        let text = fs::read_to_string(&live).unwrap_or_default();
        for rel in text.split_terminator('\n').filter_map(filed_pointer) {
            if !ns.as_ref().is_ok_and(|ns| pointer_resolves(&live, rel, ns)) {
                log_broken_pointer(&snag, rel)?;
            }
        }
    }
    Ok(())
}

/// The path a well-formed `Filed: [label](path)` line points at.
fn filed_pointer(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("Filed: [")?;
    let (label, tail) = rest.split_once("](")?;
    tail.strip_suffix(')')
        .filter(|r| !label.is_empty() && !label.contains(']') && !r.is_empty() && !r.contains(')'))
}

/// Whether the relative pointer `rel` in `live` names a plain file inside the state folder `ns`.
fn pointer_resolves(live: &Path, rel: &str, ns: &Path) -> bool {
    let path = Path::new(rel);
    if nightshift_domain::path_text::is_absolute(rel)
        || matches!(path.components().next(), Some(Component::Prefix(_)))
    {
        return false;
    }
    let Some(parent) = live.parent() else {
        return false;
    };
    let dest = parent.join(path);
    is_plain_file(&dest) && resolved(&dest).is_ok_and(|dest| dest.starts_with(ns))
}

/// A `broken archive pointer` snag for `rel`, once, in the snag log at `snag`.
fn log_broken_pointer(snag: &Path, rel: &str) -> Result<(), Failure> {
    let have = fs::read_to_string(snag).unwrap_or_default();
    if have.contains(&format!("broken archive pointer · {rel} ")) {
        return Ok(());
    }
    let mut text = if snag.is_file() {
        have
    } else {
        "# Snag Log\n\n".to_owned()
    };
    if let Some(parent) = snag.parent() {
        fs::create_dir_all(parent).map_err(|_| 2_u8)?;
    }
    for part in [
        "- broken archive pointer · ",
        rel,
        " is not a readable file\n",
    ] {
        text.push_str(part);
    }
    fs::write(snag, text).map_err(|_| 2_u8)
}

/// Anchor the receipts repository's ignore entry for the shared runtime folder to the state
/// folder's top, so a shift's own runtime folder filed under the archive is kept in it.
///
/// # Errors
/// The ignore file is a link or could not be rewritten.
pub fn anchor_runtime_ignore(site: &Site) -> std::io::Result<()> {
    let (Some(run), Some(ignore)) = (
        site.layout().relative("runtime", ""),
        site.path("gitignore"),
    ) else {
        return Ok(());
    };
    if is_link(&ignore) {
        return Err(std::io::Error::other(format!(
            "{} is a symlink",
            ignore.display()
        )));
    }
    let (old, new) = (format!("{run}/"), format!("/{run}/"));
    let Ok(text) = fs::read_to_string(&ignore) else {
        return Ok(());
    };
    if !text.lines().any(|l| l == old) {
        return Ok(());
    }
    let mut has = text.lines().any(|l| l == new);
    let mut out = String::new();
    for line in text.split_terminator('\n') {
        if line == old {
            if has {
                continue;
            }
            has = true;
            out.push_str(&new);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    write::replace(&ignore, &out)
}

/// Move each agent of `parent` still kept beside it, at `shifts/<parent>-<role>-<item>/`, into the
/// shift at `shifts/<parent>/agents/<role>-<item>/`; one already there, or named otherwise, stays.
///
/// # Errors
/// An agent folder could not be moved.
pub fn adopt_agents(site: &Site, parent: &str) -> std::io::Result<()> {
    use nightshift_domain::layout::{shift_dir, shifts, AGENTS_FOLDER, SHIFTS_FOLDER};
    if parent.is_empty() {
        return Ok(());
    }
    let ns = site.state().root();
    let layout = site.layout();
    for h in shifts(site.state()) {
        if layout.agent_field(&h, "parent").as_deref() != Some(parent) {
            continue;
        }
        let Some(rel) = shift_dir(site.state(), &h) else {
            continue;
        };
        if rel != format!("{SHIFTS_FOLDER}/{h}") {
            continue;
        }
        let role = layout
            .agent_field(&h, "role")
            .filter(|r| nightshift_domain::layout::agent_role_ok(r))
            .unwrap_or_else(|| nightshift_domain::shift_records::BUILDER.to_owned());
        let Some(item) = layout.agent_field(&h, "item").filter(|i| {
            i.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        }) else {
            continue;
        };
        if h != format!("{parent}-{role}-{item}") {
            continue;
        }
        let dest = ns.join(format!(
            "{SHIFTS_FOLDER}/{parent}/{AGENTS_FOLDER}/{role}-{item}"
        ));
        if dest.exists() || is_link(&dest) {
            continue;
        }
        if let Some(up) = dest.parent() {
            fs::create_dir_all(up)?;
        }
        fs::rename(ns.join(&rel), &dest)?;
    }
    Ok(())
}
