//! Where filed shifts live: the archive root, a folder inside the records folder that no live
//! record shares.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::records_in;
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::schedule::date_ok;

use crate::filed_copies::Copies;
use crate::prefs::pref;
use crate::sharing::{Repo, IGNORE_FILE};
use crate::shift_folder::CLAIM;
use crate::site::Site;
use crate::write;

/// The folders of records in use, which the archive never shares.
const LIVE: [&str; 7] = [
    "receipts", "inbox", "staging", "product", "runtime", "shifts", "plans",
];

/// The field of a claim that names no shift id: the live shift that made it.
pub(crate) const CLAIMED_FOR: &str = "shift";

/// The field of a filed shift's claim that gives the day it was archived.
const ARCHIVED_ON: &str = "archived";

/// A nested path under the state folder, refused when any part is empty, hidden or a link, an
/// existing part is not a folder, or the deepest existing part resolves outside the state folder.
#[must_use]
pub fn state_path(ns: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty()
        || rel == "."
        || nightshift_domain::path_text::is_absolute(rel)
        || rel.starts_with('~')
    {
        return None;
    }
    let mut path = ns.to_path_buf();
    let mut deepest = ns.to_path_buf();
    for comp in rel.split('/') {
        if comp.is_empty() || comp.starts_with('.') {
            return None;
        }
        path.push(comp);
        let meta = fs::symlink_metadata(&path);
        if meta.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            return None;
        }
        if path.exists() {
            if !path.is_dir() {
                return None;
            }
            deepest.clone_from(&path);
        }
    }
    let canon_ns = crate::paths::resolved(ns).ok()?;
    let canon_deep = crate::paths::resolved(&deepest).ok()?;
    canon_deep.starts_with(&canon_ns).then_some(path)
}

/// The archive root, or `None` when its setting names a live record's folder or a path outside
/// the state folder.
#[must_use]
pub fn root(site: &Site) -> Option<PathBuf> {
    root_named(site, &pref(site, "archive", "root")).ok()
}

/// The archive root an `archive.root` of `named` gives; empty for the layout's own.
///
/// # Errors
/// Nothing can be filed there: why, and which folders can be named.
pub fn root_named(site: &Site, named: &str) -> Result<PathBuf, String> {
    let own = site
        .layout()
        .relative("archive", "")
        .ok_or_else(|| root_outside(site))?;
    let name: &str = if named.is_empty() { &own } else { named };
    let records = site.records_name();
    let live = LIVE
        .into_iter()
        .filter_map(|key| site.layout().relative(key, ""))
        .find(|live| name == live || name.starts_with(&format!("{live}/")));
    if let Some(live) = live {
        return Err(format!(
            "archive.root cannot be {name}: {records}/{live}/ holds records in use; name another folder inside {records}/, such as {own}"
        ));
    }
    state_path(site.state().root(), name).ok_or_else(|| {
        format!(
            "archive.root cannot be {name}: finished shifts are filed inside {records}/; name a folder by its path from there, such as {own}, with no hidden folder, link or file on the way"
        )
    })
}

pub(crate) fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The id a folder's `.shift-id` records, when it has one.
pub(crate) fn shift_id_of(dir: &Path) -> Option<String> {
    let f = dir.join(".shift-id");
    if !crate::state_dir::is_plain_file(&f) {
        return None;
    }
    let text = fs::read_to_string(f).ok()?;
    let id = text.split('\n').next().unwrap_or_default();
    (!id.is_empty()).then(|| id.to_owned())
}

/// The day the shift filed in `dir` was archived, as its claim records it; `None` for one archived
/// before the day was kept.
#[must_use]
pub fn archived_on(dir: &Path) -> Option<String> {
    crate::records::field(&dir.join(CLAIM), ARCHIVED_ON).filter(|day| date_ok(day))
}

/// Record that the shift filed in `dir` was archived on `day`, unless its claim gives a day already.
///
/// # Errors
/// The claim could not be written.
pub fn record_archived_on(dir: &Path, day: &str) -> std::io::Result<()> {
    if archived_on(dir).is_some() {
        return Ok(());
    }
    crate::records::set(&dir.join(CLAIM), ARCHIVED_ON, day)
}

/// The claim of the shift `id` on its filed folder, with the day it was archived when that is known.
pub(crate) fn claim_of(id: &str, archived_on: Option<&str>) -> String {
    let day = archived_on.map_or_default(|day| format!("{ARCHIVED_ON}={day}\n"));
    format!("{id}\n{day}")
}

/// Whether the archive folder `dir` is nobody's: it holds nothing, or only a claim that names no
/// shift, as a filing stopped while it took or gave up the name leaves it.
pub(crate) fn unclaimed(dir: &Path) -> bool {
    let empty_claim = |path: &Path| {
        path.file_name().is_some_and(|n| n == CLAIM)
            && fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == 0)
    };
    fs::read_dir(dir).is_ok_and(|mut all| all.all(|e| e.is_ok_and(|e| empty_claim(&e.path()))))
}

/// The folder under `root` a shift gets by `layout`, claimed for it with a `.shift-id` record:
/// a name another shift holds takes `-shift-2`, `-shift-3` and so on, and a shift filed again
/// comes back to its own, by its id alone: a shift whose id is not known yet never takes a
/// folder another shift claimed, whatever their names and dates, and its claim says which live
/// shift `run` made it. A candidate that is a link or not a folder is returned as it is, for the
/// caller to refuse. `tag` ends the name on a site that shares its records.
///
/// # Errors
/// A folder or its record could not be written.
fn named_dir(
    root: &Path,
    layout: &str,
    date: &str,
    (id, run): (&str, Option<&str>),
    name: &str,
    tag: &str,
) -> std::io::Result<PathBuf> {
    if layout == "shift" && id != "unknown" {
        return Ok(root.join(format!("shift-{id}")));
    }
    let mut base = nightshift_domain::archive::named_base(layout, date, id, name);
    if !tag.is_empty() {
        base = format!("{base}-{tag}");
    }
    let text = run.map_or_else(
        || format!("{id}\n"),
        |run| format!("{id}\n{CLAIMED_FOR}={run}\n"),
    );
    let claim = |dir: &Path| write::replace(&dir.join(CLAIM), &text);
    let mut dir = root.join(&base);
    let mut n = 1;
    loop {
        if is_link(&dir) || (dir.exists() && !dir.is_dir()) {
            return Ok(dir);
        }
        if !dir.exists() || unclaimed(&dir) {
            fs::create_dir_all(&dir)?;
            claim(&dir)?;
            return Ok(dir);
        }
        if id != "unknown" && shift_id_of(&dir).as_deref() == Some(id) {
            return Ok(dir);
        }
        n += 1;
        dir = root.join(format!("{base}-shift-{n}"));
    }
}

/// The archive folder the live shift `run` took while its records gave no id: it holds nothing but
/// that claim, as a filing that stopped before the first record moved leaves it, or copies the
/// shift itself has on record. One that holds anything else is an earlier shift's of that name.
fn begun_for(site: &Site, root: &Path, run: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    dirs.sort();
    let copies = Copies::read(site.path("filed-copies"), site.state().root())
        .unwrap_or_else(|e| {
            eprintln!("nightshift: what {run} filed before cannot be read: {e}");
            Copies::default()
        })
        .standing();
    dirs.into_iter().find(|dir| {
        !is_link(dir)
            && crate::records::field(&dir.join(CLAIM), CLAIMED_FOR).as_deref() == Some(run)
            && (copies.iter().any(|copy| copy.starts_with(dir))
                || !crate::shift_folder::holds_records(dir))
    })
}

/// Whether the site's records could be shared at all, told from its folder alone: it has ignore
/// rules of its own, or a repository of its own.
#[must_use]
pub fn may_share(site: &Site) -> bool {
    let state = site.state().root();
    state.join(IGNORE_FILE).is_file() || crate::git::holds_repository(state)
}

/// Whether Git shares the record at `path`, there or yet to be written: others get the site's
/// records from the repository that holds them, and Git's rules let this one in.
#[must_use]
pub fn shares(site: &Site, path: &Path) -> bool {
    let state = site.state().root();
    if !may_share(site) {
        return false;
    }
    let Ok(rel) = path.strip_prefix(state) else {
        return false;
    };
    let rel = rel.to_string_lossy().replace('\\', "/");
    let hidden = crate::git::succeeds(state, &["check-ignore", "-q", "--no-index", "--", &rel]);
    !hidden && Repo::of(site.workspace()).shared()
}

/// Whether Git shares this kind of record of the site, by one record of it that may not be there.
#[must_use]
pub fn site_shares(site: &Site, record: &str) -> bool {
    let now = |key: &str, instance: &str| {
        site.table()
            .path_at(nightshift_domain::layout::LAYOUT_VERSION, key)
            .map(|p| p.replacen('*', instance, 1))
    };
    let probe = match record {
        "plans" => now("plan-list", "plan"),
        "decisions" => now("plan-threads", "plan").map(|p| format!("{p}/thread.md")),
        "drafts" => now("drafts", "").map(|p| format!("{p}/draft.md")),
        "rules" => now("rules", ""),
        "punch-list" => now("punch-list", "shift"),
        "receipts" => now("receipts", "shift").map(|p| format!("{p}/receipt.md")),
        "summaries" => {
            let mut archive = pref(site, "archive", "root");
            if archive.is_empty() {
                archive = site.layout().relative("archive", "").unwrap_or_default();
            }
            (!archive.is_empty()).then(|| format!("{archive}/shift/punch-list.md"))
        }
        _ => None,
    };
    probe.is_some_and(|probe| shares(site, &site.state().root().join(probe)))
}

/// The project's folder as a punch list or a plan writes it: `.` where Git shares `record`, since
/// each clone of the project is somewhere else, else its place on the disk.
#[must_use]
pub fn written_home(site: &Site, record: &str) -> String {
    if site_shares(site, record) {
        ".".to_owned()
    } else {
        site.workspace().display().to_string()
    }
}

/// The records folder as a punch list or a plan writes it, where it writes the project's folder as
/// `home`, which [`written_home`] gives: its place on the disk, or the way to it from the project
/// where `home` names no place.
#[must_use]
pub fn written_records(site: &Site, home: &str) -> String {
    let records = site.records_name();
    if home == "." && is_absolute(&records) {
        let workspace = crate::paths::resolved_as_far(site.workspace());
        return crate::paths::relative(&workspace.display().to_string(), &records);
    }
    records_in(home, &records)
}

/// What is said of an `archive.root` that leads out of the records of `site`.
#[must_use]
pub fn root_outside(site: &Site) -> String {
    format!(
        "archive.root must name a directory inside {}/",
        site.records_name()
    )
}

/// Six random hex digits naming one run or filed shift on a shared site.
#[must_use]
pub fn share_tag() -> String {
    crate::ids::random_hex(6)
}

/// The folder one shift is filed into: the one it claimed at an earlier ending, whatever day that
/// was and whatever it was called then, or at a filing that stopped before anything moved, else a
/// new one named by the archive layout.
///
/// # Errors
/// The archive root is refused or the folder could not be claimed.
pub fn archive_dir(site: &Site, date: &str, id: &str, name: &str) -> Result<PathBuf, String> {
    let root = root(site).ok_or_else(|| root_outside(site))?;
    if let Some(own) = folder_of(site, id) {
        return Ok(own);
    }
    let run = site.selected_shift();
    if let Some(own) = run.as_deref().and_then(|run| begun_for(site, &root, run)) {
        if id != "unknown" {
            write::replace(&own.join(CLAIM), &claim_of(id, None)).map_err(|e| e.to_string())?;
        }
        return Ok(own);
    }
    let run = run.filter(|_| id == "unknown");
    let tag = if site_shares(site, "summaries") {
        if id == "unknown" {
            share_tag()
        } else {
            id.chars().take(6).collect()
        }
    } else {
        String::new()
    };
    let claimant = (id, run.as_deref());
    named_dir(&root, &layout(site), date, claimant, name, &tag).map_err(|e| e.to_string())
}

/// How the site names its archive folders: `archive.layout`, by the plan's name when it says
/// nothing.
#[must_use]
pub fn layout(site: &Site) -> String {
    nightshift_domain::archive::folder_layout(&pref(site, "archive", "layout")).to_owned()
}

fn ended(site: &Site, key: &str) -> String {
    site.path("ended")
        .and_then(|e| crate::records::field(&e, key))
        .unwrap_or_default()
}

/// The folder the ending marker names for the shift, when that shift still owns it.
#[must_use]
pub fn group_if_claimed(site: &Site, id: &str) -> Option<PathBuf> {
    if ended(site, "shiftId") != id {
        return None;
    }
    let folder = ended(site, "archiveFolder");
    if folder.is_empty() || folder.contains('/') || folder.starts_with('.') {
        return None;
    }
    let dir = root(site)?.join(folder);
    (!is_link(&dir) && shift_id_of(&dir).as_deref() == Some(id)).then_some(dir)
}

/// The folder one shift files into: the one its ending claimed, else named from the date, the id
/// and the shift's name.
///
/// # Errors
/// The archive root is refused or the folder could not be claimed.
pub fn group(site: &Site, date: &str, id: &str) -> Result<PathBuf, String> {
    let id = if id.is_empty() { "unknown" } else { id };
    if let Some(dir) = group_if_claimed(site, id).filter(|d| d.is_dir()) {
        return Ok(dir);
    }
    let mut name = if ended(site, "shiftId") == id {
        ended(site, "shiftName")
    } else {
        String::new()
    };
    if name.is_empty() {
        name = site
            .path("punch-list")
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or_default(|t| nightshift_domain::punch::shift_name(&t));
    }
    archive_dir(site, date, id, &name)
}

/// The archive folder a shift with that id claimed. When several carry its claim, the one that
/// holds its punch list is the shift, and the others were left by an earlier ending of it.
#[must_use]
pub fn folder_of(site: &Site, id: &str) -> Option<PathBuf> {
    if id.is_empty()
        || id == "unknown"
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(root(site)?)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.retain(|d| d.is_dir() && !is_link(d) && shift_id_of(d).as_deref() == Some(id));
    let list = site
        .layout()
        .relative("punch-list", "")
        .map(|rel| nightshift_domain::layout::filed_rel(&rel).to_owned())?;
    let whole = dirs.iter().position(|d| d.join(&list).is_file());
    dirs.into_iter().nth(whole.unwrap_or_default())
}

/// The shift policy filed for that shift, where it is filed now or under the older names.
#[must_use]
pub fn archived_policy(site: &Site, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id == "unknown" || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return None;
    }
    let root = root(site).filter(|r| r.is_dir() && !is_link(r))?;
    let filed = [group_if_claimed(site, id), folder_of(site, id)]
        .into_iter()
        .flatten()
        .find_map(|folder| policy_in(&folder, id));
    filed.or_else(|| first_named(root, &format!("shift-policy-{id}.json")))
}

/// The shift policy of shift `id` in its filed folder, under any name it has been filed by.
fn policy_in(folder: &Path, id: &str) -> Option<PathBuf> {
    [
        &format!(
            "{}/shift-policy.json",
            nightshift_domain::layout::RUNTIME_FOLDER
        ),
        "shift-policy.json",
        &format!("shift-policy-{id}.json"),
    ]
    .into_iter()
    .map(|f| folder.join(f))
    .find(|p| crate::state_dir::is_plain_file(p))
}

/// The first file called `name` anywhere under `root`, in path order.
fn first_named(root: PathBuf, name: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if e.file_name().to_string_lossy() == name {
                found.push(p);
            }
        }
    }
    found.into_iter().min()
}

/// The folder, relative to the state folder, a live record at `record` is kept in.
fn live_dir(record: &Path, ns: &Path) -> Option<String> {
    let rel = record.strip_prefix(ns).ok()?;
    Some(
        rel.parent()
            .map_or_default(|p| p.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")),
    )
}

/// A live record's text with its links repointed for where its copy `filed` sits inside
/// `group`.
#[must_use]
pub fn relocate(record: &Path, filed: &Path, group: &Path, ns: &Path) -> Option<String> {
    relocate_text(
        &fs::read_to_string(record).ok()?,
        &live_dir(record, ns)?,
        filed,
        group,
        ns,
    )
}

/// The folder a record filed at `in_group` (a folder inside the shift's archive folder) was kept
/// in live: the shift's own folder `shift` for its own records, its own path for a record every
/// shift shares, which is filed under that path.
#[must_use]
pub fn live_dir_of_filed(site: &Site, shift: &str, in_group: &str) -> String {
    let version = nightshift_domain::layout::LAYOUT_VERSION;
    let top = in_group.split('/').next().unwrap_or("");
    let shared_top = !top.is_empty()
        && site.table().rows().iter().any(|r| {
            r.kind.resolves()
                && !nightshift_domain::layout::is_per_shift(&r.path)
                && r.path.split('/').next() == Some(top)
                && site.table().path_at(version, &r.key) == Some(r.path.as_str())
        })
        && !site.table().rows().iter().any(|r| {
            nightshift_domain::layout::shift_tail(&r.path)
                .is_some_and(|tail| tail.split('/').next() == Some(top))
        });
    match (shared_top, in_group.is_empty()) {
        (true, _) => in_group.to_owned(),
        (false, true) => shift.to_owned(),
        (false, false) => format!("{shift}/{in_group}"),
    }
}

/// Text kept live in the folder `live` (relative to the state folder), with its links repointed
/// for where its copy `filed` sits inside `group`.
#[must_use]
pub fn relocate_text(
    text: &str,
    live: &str,
    filed: &Path,
    group: &Path,
    ns: &Path,
) -> Option<String> {
    let link_name = |path: &Path| {
        path.to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    };
    let from = filed.strip_prefix(group).ok()?;
    let dir = from.parent().map_or_default(link_name);
    let depth = filed
        .strip_prefix(ns)
        .ok()?
        .parent()
        .map_or(0, |path| path.components().count());
    let back = "../".repeat(depth);
    let mut moved = std::collections::HashSet::new();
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
            } else if !name.starts_with('.') && !name.ends_with(".original.md") {
                moved.insert(p.strip_prefix(group).map_or_default(link_name));
            }
        }
    }
    let r = nightshift_domain::archive::Relocation {
        back,
        dir,
        live: live.to_owned(),
        moved: &moved,
    };
    Some(r.relocate(text))
}

/// Whether the filed copy is this record: the same bytes, or the record with its links repointed
/// for the archive.
#[must_use]
pub fn same(source: &Path, filed: &Path, group: Option<(&Path, &Path)>) -> bool {
    let (Ok(a), Ok(b)) = (fs::read(source), fs::read(filed)) else {
        return false;
    };
    if a == b {
        return true;
    }
    group
        .and_then(|(g, ns)| relocate(source, filed, g, ns))
        .is_some_and(|view| view.as_bytes() == b.as_slice())
}
