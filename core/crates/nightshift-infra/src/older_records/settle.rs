//! Filing an older planning record with its shift: a plan's record joins the shift's own, and an
//! entry of the notebook joins its discussion. The copy is read back before the original goes, so
//! a filing cut short leaves both, and the next one finds the copy and only removes the original.

use std::fs;
use std::path::Path;

use nightshift_domain::archive::{has_scheme, links, resolve};
use nightshift_domain::inbox;
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::punch::shift_name;

use super::join::joined;
use super::shifts::record_in;
use super::{everything, named, read, records, shifts, text_at, Older, Owner, ShiftAt};
use crate::archive_files::leave_pointer;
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
            Err(why) => done
                .left
                .push(format!("{} stays: {why}", older.called().text)),
        }
    }
    Ok(done)
}

/// File the one record called `name` with the shift the owner names.
///
/// # Errors
/// No such record or shift, a record of a plan that waits or one the project's repository holds, or
/// a step of the filing failed.
pub fn choose(site: &Site, name: &str, shift: &str) -> Result<String, String> {
    let _held = drafts::hold(site)?;
    let all = everything(site)?;
    let older = all.iter().find(|o| o.name() == name).ok_or_else(|| {
        format!(
            "{name} is no older planning record; it may be filed, or edited since it was listed"
        )
    })?;
    match &older.owner {
        Owner::Plan(plan) => return Err(format!("{name} belongs to the waiting plan {plan}")),
        Owner::Team => return Err(format!("{name} stays: {}", super::team_holds().text)),
        _ => {}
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
    let to = place_in(site, older, shift)?;
    let (from_path, to_path) = (root.join(&older.file), root.join(&to));
    let said = format!("{} is filed in {to}", older.called().text);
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

/// Where `shift` keeps what `older` is, relative to the state folder, once it can be written there.
fn place_in(site: &Site, older: &Older, shift: &ShiftAt) -> Result<String, String> {
    let root = site.state().root();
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
    Ok(to)
}

/// Add the record an earlier layout staged for the plan `key` to the one of the shift in the folder
/// `dir`, which Start made of that plan, when the staged one is that shift's by what it says.
///
/// # Errors
/// The records cannot be read, or a step of the joining failed.
pub(crate) fn take(site: &Site, key: &str, dir: &str) -> Result<(), String> {
    let name = format!("{key}.md");
    let staged = records(site)?
        .into_iter()
        .find(|o| o.shift() == Some(dir) && o.file.rsplit('/').next() == Some(&name));
    let (Some(older), Some(shift)) = (staged, shifts(site).into_iter().find(|s| s.dir == dir))
    else {
        return Ok(());
    };
    let root = site.state().root();
    let to = root.join(place_in(site, &older, &shift)?);
    join_record(&older, &shift, (&root.join(&older.file), &to), site)
}

/// The folder of a file, relative to the state folder.
fn folder_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Add every entry of the plan record `older` that the shift's own lacks to it, then remove the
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
    // A copy an earlier filing made may have had its links updated since.
    let with_older = |own: &str| {
        joined(own, &moved, |entry| {
            named_from_state(entry, folder_of(&rel))
        })
    };
    let own = text_at(site, &rel)?.unwrap_or_default();
    let both = with_older(&own);
    if both != own {
        write::replace(to, &both).map_err(failed)?;
    }
    let back =
        fs::read_to_string(to).map_err(|e| format!("{} does not read back: {e}", to.display()))?;
    if with_older(&back) != back {
        return Err(format!("{} does not hold every entry of it", to.display()));
    }
    match revise(from, older_text.as_bytes(), None) {
        Ok(Revised::Done) => Ok(()),
        Ok(Revised::Changed) => Err("it was edited meanwhile; run this again".into()),
        Err(e) => Err(format!("it was not removed: {e}")),
    }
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
    let place = folder_of(&older.file);
    let entry = named_from_state(&older.text, place);
    // A copy an earlier filing made may have had its links updated since.
    let holds = |discussion: &str| {
        inbox::read(discussion)
            .entries()
            .any(|(_, text)| named_from_state(text, &shift.dir) == entry)
    };
    let unread = |e: std::io::Error| format!("{} cannot be read: {e}", to.display());
    let there = match fs::read_to_string(to) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        there => Some(there.map_err(unread)?),
    };
    if !there.as_deref().is_some_and(holds) {
        let title = Some(shift_name(&shift.list))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| shift.name().to_owned());
        let moved = crate::archive::relocate_text(&older.text, place, to, &group, root)
            .ok_or_else(|| format!("{} is outside the shift's folder", to.display()))?;
        let mut text = there.unwrap_or_else(|| format!("# Discussion — {title}\n\n---\n\n"));
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(moved.trim_end());
        text.push('\n');
        write::replace(to, &text).map_err(|e| format!("{} was not written: {e}", to.display()))?;
    }
    if !holds(&fs::read_to_string(to).map_err(unread)?) {
        return Err(format!("{} does not hold it whole", to.display()));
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
