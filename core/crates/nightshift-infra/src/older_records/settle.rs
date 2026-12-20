//! Filing an older planning record with its shift: a plan's record joins the shift's own, and an
//! entry of the notebook joins its discussion. The copy is read back before the original goes, so
//! a filing cut short leaves both, and the next one finds the copy and only removes the original.

use std::fs;
use std::path::Path;

use nightshift_domain::archive::{has_scheme, links, resolve};
use nightshift_domain::inbox;
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::punch::shift_name;

use super::shifts::record_in;
use super::{named, read, shifts, text_at, Older, Owner, ShiftAt};
use crate::archive_files::{file_under, leave_pointer};
use crate::filing_links::link_on_the_way;
use crate::revise::{revise, Attempt, Revised};
use crate::site::Site;
use crate::{drafts, filing_git, shift_folder, trail, write};

/// What filing the older records did.
#[derive(Debug, Default)]
pub struct Settled {
    /// What was filed, one line each.
    pub lines: Vec<String>,
    /// What is still where it was, with why.
    pub left: Vec<String>,
}

/// File every older record that belongs to one shift with it: those of the shift in the folder
/// `only`, or of every shift.
///
/// # Errors
/// The records cannot be read, or the site lock is busy.
pub fn settle(site: &Site, only: Option<&str>) -> Result<Settled, String> {
    let _held = drafts::hold(site)?;
    let mut done = Settled::default();
    let known = shifts(site);
    // The notebook first: filing a record updates the links of every page that names it, and an
    // entry is known by its text.
    let mut all = read(site)?;
    all.sort_by_key(Older::is_record);
    for older in all {
        let Some(dir) = older.shift().filter(|dir| only.is_none_or(|o| o == *dir)) else {
            continue;
        };
        let Some(shift) = known.iter().find(|s| s.dir == dir) else {
            continue;
        };
        match file(site, &older, shift) {
            Ok(line) => done.lines.push(line),
            Err(why) => done.left.push(format!("{} stays: {why}", older.called())),
        }
    }
    Ok(done)
}

/// File the one record called `name` with the shift the owner names.
///
/// # Errors
/// No such record or shift, a record of a plan that waits, or a step of the filing failed.
pub fn choose(site: &Site, name: &str, shift: &str) -> Result<String, String> {
    let _held = drafts::hold(site)?;
    let all = read(site)?;
    let older = all.iter().find(|o| o.name() == name).ok_or_else(|| {
        format!(
            "{name} is no older planning record; it may be filed, or edited since it was listed"
        )
    })?;
    if let Owner::Plan(plan) = &older.owner {
        return Err(format!("{name} belongs to the waiting plan {plan}"));
    }
    let known = shifts(site);
    match named(&known, shift).as_slice() {
        [one] => file(site, older, one),
        [] => Err(format!("no shift called {shift} is in this project")),
        several => {
            let dirs: Vec<&str> = several.iter().map(|s| s.dir.as_str()).collect();
            Err(format!(
                "{shift} is more than one shift: {}",
                dirs.join(", ")
            ))
        }
    }
}

/// File `older` with `shift`; the caller holds the site lock.
fn file(site: &Site, older: &Older, shift: &ShiftAt) -> Result<String, String> {
    let root = site.state().root();
    if !shift.filed {
        if site.for_shift(shift.name()).is_live() {
            return Err(format!("the shift in {} is armed", shift.dir));
        }
        if let Some(who) = shift_folder::at_work(site, &root.join(&shift.dir)) {
            return Err(who);
        }
    }
    let key = if older.is_record() {
        "shift-plan-record"
    } else {
        "shift-discussion"
    };
    let to = record_in(site, &shift.dir, key).ok_or("this layout keeps no such record")?;
    let (from_path, to_path) = (root.join(&older.file), root.join(&to));
    for path in [&from_path, &to_path] {
        if let Some(link) = link_on_the_way(root, path) {
            return Err(format!("{} is a link", link.display()));
        }
    }
    if fs::symlink_metadata(&to_path).is_ok_and(|m| !m.is_file()) {
        return Err(format!("{to} is not a plain file"));
    }
    if !filing_git::newly_visible(site, &[(from_path.clone(), to_path.clone())])?.is_empty() {
        return Err(format!(
            "Git ignores it where it is and would show it as {to}; add that path to the ignore rules first"
        ));
    }
    let said = format!("{} is filed in {to}", older.called());
    if older.is_record() {
        join_record(older, shift, (&from_path, &to_path), site)?;
        trail::refresh_held(site, &[(older.file.clone(), to)]).map_err(|e| {
            format!("it is filed, and its links are not updated: {e}; run ns pages")
        })?;
    } else {
        join_discussion(older, shift, (&from_path, &to_path), site)?;
    }
    Ok(said)
}

/// The folder of a file, relative to the state folder.
fn folder_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Add every line of the plan record `older` that the shift's own lacks to it, then remove the
/// older one.
fn join_record(
    older: &Older,
    shift: &ShiftAt,
    (from, to): (&Path, &Path),
    site: &Site,
) -> Result<(), String> {
    let root = site.state().root();
    let group = root.join(&shift.dir);
    let older_text = text_at(site, &older.file)?.ok_or("it is gone")?;
    let moved =
        crate::archive::relocate_text(&older_text, folder_of(&older.file), to, &group, root)
            .ok_or_else(|| format!("{} is outside the shift's folder", to.display()))?;
    let failed = |e: std::io::Error| format!("{} was not written: {e}", to.display());
    let rel = format!(
        "{}/{}",
        shift.dir,
        crate::filing_links::place(to.strip_prefix(&group).unwrap_or(to))
    );
    let own = text_at(site, &rel)?.unwrap_or_default();
    let joined = with_lines_of(&own, &moved);
    if joined != own {
        write::replace(to, &joined).map_err(failed)?;
    }
    let back =
        fs::read_to_string(to).map_err(|e| format!("{} does not read back: {e}", to.display()))?;
    if with_lines_of(&back, &moved) != back {
        return Err(format!("{} does not hold every line of it", to.display()));
    }
    match revise(from, older_text.as_bytes(), None) {
        Ok(Revised::Done) => Ok(()),
        Ok(Revised::Changed) => Err("it was edited meanwhile; run this again".into()),
        Err(e) => Err(format!("it was not removed: {e}")),
    }
}

/// The record `own` with each line of `more` it lacks after its own; `more` itself when there is no
/// record yet. Each record's heading stays its own.
fn with_lines_of(own: &str, more: &str) -> String {
    if own.trim().is_empty() {
        return more.to_owned();
    }
    let plain = |l: &str| l.trim_end().to_owned();
    let have: std::collections::HashSet<String> = own.lines().map(plain).collect();
    let mut out = own.to_owned();
    for line in more.lines() {
        let heading = line.starts_with("# ");
        if heading || line.trim().is_empty() || have.contains(&plain(line)) {
            continue;
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// `text`, kept in the folder `dir`, with every relative link as the state path it names.
fn named_from_state(text: &str, dir: &str) -> String {
    let text = links(text.trim_end(), |target| {
        if has_scheme(target) || is_absolute(target) || target.starts_with('#') {
            target.to_owned()
        } else {
            resolve(dir, target)
        }
    });
    text.trim_end().to_owned()
}

/// Add the notebook entry `older` to the shift's discussion, and leave a pointer to it.
fn join_discussion(
    older: &Older,
    shift: &ShiftAt,
    (from, to): (&Path, &Path),
    site: &Site,
) -> Result<(), String> {
    let root = site.state().root();
    let group = root.join(&shift.dir);
    let there = fs::read_to_string(to).unwrap_or_default();
    let place = folder_of(&older.file);
    let entry = named_from_state(&older.text, place);
    // A copy an earlier filing made may have had its links updated since.
    let copied = inbox::read(&there)
        .entries()
        .any(|(_, text)| named_from_state(text, &shift.dir) == entry);
    if !copied {
        let title = Some(shift_name(&shift.list))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| shift.name().to_owned());
        let head = format!("# Discussion — {title}\n\n---\n");
        let entry = format!("{}\n", older.text);
        file_under(to, (&head, &entry), place, &group, root)
            .map_err(|_| format!("{} was not written whole", to.display()))?;
    }
    let text = fs::read_to_string(from).map_err(|e| format!("it cannot be read again: {e}"))?;
    let (left, gone) = inbox::read(&text).part(|entry| entry == older.text);
    if gone.is_empty() {
        return Err("it was edited meanwhile; run this again".into());
    }
    match leave_pointer((from, &text), to, shift.name(), left) {
        Ok(Attempt::Done(())) => Ok(()),
        Ok(Attempt::Again) => Err("the notebook was edited meanwhile; run this again".into()),
        Err(_) => Err(format!("{} was not written", from.display())),
    }
}
