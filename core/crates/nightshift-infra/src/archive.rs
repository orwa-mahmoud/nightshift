//! Where filed shifts live: the archive root, a folder inside `.nightshift/` that no live record
//! shares.

use std::fs;
use std::path::{Path, PathBuf};

use crate::prefs::pref;
use crate::site::Site;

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
    let mut name = pref(site, "archive", "root");
    if name.is_empty() {
        name = site.layout().relative("archive", "")?;
    }
    for key in ["receipts", "inbox", "staging", "product", "run"] {
        let Some(live) = site.layout().relative(key, "") else {
            continue;
        };
        if name == live || name.starts_with(&format!("{live}/")) {
            return None;
        }
    }
    state_path(site.state().root(), &name)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn shift_id_of(dir: &Path) -> Option<String> {
    let f = dir.join(".shift-id");
    if !crate::state_dir::is_plain_file(&f) {
        return None;
    }
    Some(
        fs::read_to_string(f)
            .ok()?
            .split('\n')
            .next()
            .unwrap_or("")
            .to_owned(),
    )
}

/// The folder under `root` a shift gets by `layout`, claimed for it with a `.shift-id` record:
/// a name another shift holds takes `-shift-2`, `-shift-3` and so on, and a shift filed again
/// comes back to its own. A candidate that is a link or not a folder is returned as it is, for the
/// caller to refuse. `tag` ends the name on a site that shares its records.
///
/// # Errors
/// A folder or its record could not be written.
pub fn named_dir(
    root: &Path,
    layout: &str,
    date: &str,
    id: &str,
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
    let mut dir = root.join(&base);
    let mut n = 1;
    loop {
        if is_link(&dir) || (dir.exists() && !dir.is_dir()) {
            return Ok(dir);
        }
        if !dir.exists() {
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(".shift-id"), format!("{id}\n"))?;
            return Ok(dir);
        }
        let owner = match shift_id_of(&dir) {
            Some(o) => Some(o),
            None if !dir.join(".shift-id").exists()
                && fs::read_dir(&dir).is_ok_and(|mut e| e.next().is_none()) =>
            {
                fs::write(dir.join(".shift-id"), format!("{id}\n"))?;
                Some(id.to_owned())
            }
            None => None,
        };
        if owner.as_deref() == Some(id) {
            return Ok(dir);
        }
        n += 1;
        dir = root.join(format!("{base}-shift-{n}"));
    }
}

/// Whether Git shares this record of the site: the site keeps its own `.gitignore`, sits inside a
/// Git repository, and Git's rules let the record in.
#[must_use]
pub fn site_shares(site: &Site, record: &str) -> bool {
    let ns = site.state().root();
    if !ns.is_dir() || !ns.join(".gitignore").is_file() || ns.join(".git").exists() {
        return false;
    }
    let inside = std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !inside {
        return false;
    }
    let at3 = |key: &str| site.table().path_at(3, key).map(str::to_owned);
    let probe = match record {
        "plans" => at3("plans").map(|p| format!("{p}/plan.md")),
        "decisions" => at3("decisions").map(|p| format!("{p}/thread.md")),
        "drafts" => at3("drafts").map(|p| format!("{p}/draft.md")),
        "rules" => at3("rules"),
        "receipts" => at3("receipts").map(|p| format!("{}/receipt.md", p.replacen('*', "run", 1))),
        "summaries" => {
            let mut archive = pref(site, "archive", "root");
            if archive.is_empty() {
                archive = site.layout().relative("archive", "").unwrap_or_default();
            }
            (!archive.is_empty()).then(|| format!("{archive}/shift/punch-list.md"))
        }
        _ => None,
    };
    let Some(probe) = probe else { return false };
    !std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["check-ignore", "-q", "--no-index", "--", &probe])
        .status()
        .is_ok_and(|s| s.success())
}

/// Six random hex digits naming one run or filed shift on a shared site.
#[must_use]
pub fn share_tag() -> String {
    crate::ids::random_hex(6)
}

/// The folder one shift is filed into, by the archive layout.
///
/// # Errors
/// The archive root is refused or the folder could not be claimed.
pub fn archive_dir(site: &Site, date: &str, id: &str, name: &str) -> Result<PathBuf, String> {
    let root = root(site).ok_or("archive.root must name a directory inside .nightshift/")?;
    let tag = if site_shares(site, "summaries") {
        if id == "unknown" {
            share_tag()
        } else {
            id.chars().take(6).collect()
        }
    } else {
        String::new()
    };
    named_dir(
        &root,
        &pref(site, "archive", "layout"),
        date,
        id,
        name,
        &tag,
    )
    .map_err(|e| e.to_string())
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

/// The archive folder a shift with that id claimed.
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
    dirs.into_iter()
        .find(|d| d.is_dir() && !is_link(d) && shift_id_of(d).as_deref() == Some(id))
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
        "run/shift-policy.json",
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

/// A record's text with its links repointed for where its copy `filed` sits inside `group`.
#[must_use]
pub fn relocate(record: &Path, filed: &Path, group: &Path, ns: &Path) -> Option<String> {
    relocate_text(&fs::read_to_string(record).ok()?, filed, group, ns)
}

/// Text with its links repointed for where its copy `filed` sits inside `group`.
#[must_use]
pub fn relocate_text(text: &str, filed: &Path, group: &Path, ns: &Path) -> Option<String> {
    let from = filed.strip_prefix(group).ok()?;
    let dir = from.parent().map_or_default(|p| p.display().to_string());
    let rel = filed
        .strip_prefix(ns)
        .ok()?
        .parent()
        .map_or_default(|p| p.display().to_string());
    let back = rel
        .split('/')
        .filter(|s| !s.is_empty())
        .fold(String::new(), |b, _| format!("../{b}"));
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
                moved.insert(
                    p.strip_prefix(group)
                        .map_or_default(|r| r.display().to_string()),
                );
            }
        }
    }
    let r = nightshift_domain::archive::Relocation {
        back,
        dir,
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
