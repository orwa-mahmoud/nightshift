//! The records others get through Git, and what they hold of this computer: which of them name one
//! of its paths or a conversation by its id, and the same records written without them. The shift at
//! work writes its own that way; any other record is written again only when the person names it.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read as _;
use std::path::Path;

use nightshift_domain::layout::{
    filed_rel, shift_dir, AGENTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER,
};
use nightshift_domain::sharing::{covers, is_filed_private, Category};

use crate::receipt_files::revise_keeping_time;
use crate::revise::Revised;
use crate::shared_text::Shared;
use crate::sharing::{ignored_now, tree, Repo};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{archive, list_history, shift_log};

/// How much of a file says whether it is text.
const OPENING: u64 = 8192;

/// Why a record is not one Nightshift writes again for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    /// Nightshift reads it as settings: a path in it must stay one a program can open.
    Settings,
    /// People signed lines of it, and a line written again is no longer the one they signed.
    Signed,
    /// It is what totals and the runtime itself are read back from.
    Raw,
}

impl Fixed {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Signed => "signed",
            Self::Raw => "raw",
        }
    }

    /// Why `rel` stays as it is, and what the person can do about it.
    fn refusal(self, rel: &str) -> String {
        match self {
            Self::Settings => format!(
                "{rel} holds settings Nightshift reads, so its paths are yours to change: write a path in your home folder from ~, or keep the file personal"
            ),
            Self::Signed => format!(
                "{rel} holds lines people signed, which would no longer hold if they were written again: keep the file personal, or share it as it is"
            ),
            Self::Raw => format!(
                "{rel} is raw data of a shift, which its totals are counted from: keep the file personal"
            ),
        }
    }
}

/// A record, named from the state folder, that holds something of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holding {
    pub path: String,
    /// Whether it holds a path of this computer.
    pub paths: bool,
    /// How many conversations it names by their ids.
    pub conversations: usize,
    /// Why it is not one to write again; `None` for one that is.
    pub fixed: Option<Fixed>,
}

/// The text of the record at `path`; `None` for a link, a folder, or a file that is no text.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    let unreadable = |e: std::io::Error| format!("{} cannot be read: {e}", path.display());
    if !is_plain_file(path) {
        return Ok(None);
    }
    let mut file = fs::File::open(path).map_err(unreadable)?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(OPENING)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    file.read_to_end(&mut bytes).map_err(unreadable)?;
    Ok(String::from_utf8(bytes).ok())
}

/// The last part of the path `rel`.
fn name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// Whether the state file `rel` is one the runtime reads back as it wrote it: a filed shift's raw
/// data, or what a runtime folder holds beside the parts a project can share.
fn is_raw(site: &Site, rel: &str) -> bool {
    let at = |key: &str| site.table().path_at(LAYOUT_VERSION, key);
    if at("archive").is_some_and(|archive| is_filed_private(archive.trim_end_matches('/'), rel)) {
        return true;
    }
    let in_shift = filed_rel(rel);
    let own = in_shift
        .strip_prefix(AGENTS_FOLDER)
        .and_then(|agents| agents.strip_prefix('/')?.split_once('/'))
        .map_or(in_shift, |(_, own)| own);
    let Some((RUNTIME_FOLDER, below)) = own.split_once('/') else {
        return false;
    };
    let part = below.split('/').next().unwrap_or(below);
    !Category::ALL
        .into_iter()
        .flat_map(Category::keys)
        .filter_map(|key| at(key))
        .any(|path| name(path.trim_end_matches('/')) == part)
}

/// Whether Nightshift reads the state file `rel` as settings.
fn is_settings(site: &Site, rel: &str) -> bool {
    let at = |key: &str| site.table().path_at(LAYOUT_VERSION, key);
    // A plan's rules and a shift's have the name of the project's.
    at("rules").is_some_and(|rules| name(rules) == name(rel))
        || [Category::Rules, Category::Catalogs]
            .into_iter()
            .flat_map(Category::keys)
            .filter_map(|key| at(key))
            .any(|pattern| covers(pattern.trim_end_matches('/'), rel))
}

/// Whether the state file `rel` holds one JSON record a line, as an event stream does.
fn is_stream(rel: &str) -> bool {
    rel.ends_with(".jsonl")
}

/// Why the state file `rel`, which reads `text`, is not one to write again; `None` for one that is.
fn fixed(site: &Site, rel: &str, text: &str) -> Option<Fixed> {
    if is_raw(site, rel) {
        Some(Fixed::Raw)
    } else if is_settings(site, rel) {
        Some(Fixed::Settings)
    } else if is_stream(rel) && text.contains("\"signature\":") {
        Some(Fixed::Signed)
    } else {
        None
    }
}

/// Of `files`, named from the state folder, those that hold something of this computer.
///
/// # Errors
/// One of them cannot be read.
pub fn holding<'a>(
    site: &Site,
    files: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<Holding>, String> {
    let shared = Shared::of(site);
    let mut out = Vec::new();
    for rel in files {
        let Some(text) = text_of(&site.state().root().join(rel))? else {
            continue;
        };
        let (paths, mut conversations) = shared.holds(&text);
        if is_stream(rel) {
            conversations = conversations.max(shared.holds(name(rel)).1);
        }
        if paths || conversations > 0 {
            out.push(Holding {
                path: rel.clone(),
                paths,
                conversations,
                fixed: fixed(site, rel, &text),
            });
        }
    }
    Ok(out)
}

/// Write the record `rel` as a shared one, and answer whether it changed. An event stream named
/// after a conversation is then named by that conversation's label.
fn write(site: &Site, shared: &mut Shared<'_>, rel: &str) -> Result<bool, String> {
    let path = site.state().root().join(rel);
    let Some(text) = text_of(&path)? else {
        return Ok(false);
    };
    let next = shared.text(&text);
    let called = if is_stream(rel) {
        shared.text(name(rel))
    } else {
        name(rel).to_owned()
    };
    if next == text && called == name(rel) {
        return Ok(false);
    }
    if let Some(why) = fixed(site, rel, &text) {
        return Err(why.refusal(rel));
    }
    let failed = |e: std::io::Error| format!("{} cannot be written: {e}", path.display());
    if next != text && revise_keeping_time(&path, &text, &next).map_err(failed)? != Revised::Done {
        return Err(format!(
            "{} was being written by something else and stays as it is; try again",
            path.display()
        ));
    }
    if called != name(rel) {
        let to = path.with_file_name(&called);
        if fs::symlink_metadata(&to).is_ok() {
            return Err(format!(
                "{} cannot be called {called}: there is a file of that name",
                path.display()
            ));
        }
        fs::rename(&path, &to).map_err(failed)?;
    }
    Ok(true)
}

/// [`write`], for a file that may be the punch list of a shift whose list is followed: what else
/// changed in it is told before its paths are written again, and they are no change of what it asks.
fn write_any(site: &Site, shared: &mut Shared<'_>, rel: &str) -> Result<bool, String> {
    let shift = rel
        .strip_prefix(SHIFTS_FOLDER)
        .and_then(|below| below.strip_prefix('/')?.split_once('/'))
        .map(|(shift, _)| site.for_shift(shift))
        .filter(|shift| shift.path("punch-list") == Some(site.state().root().join(rel)))
        .filter(|shift| shift.path("list-seen").is_some_and(|seen| seen.is_file()));
    let Some(shift) = shift else {
        return write(site, shared, rel);
    };
    let _ = list_history::note(&shift);
    let changed = write(site, shared, rel)?;
    if changed {
        list_history::settle(&shift);
    }
    Ok(changed)
}

/// Whether every one of `files` is a record to write again.
///
/// # Errors
/// One is not, and why.
pub fn check(files: &[Holding]) -> Result<(), String> {
    let fixed = files.iter().find_map(|f| Some((&f.path, f.fixed?)));
    fixed.map_or(Ok(()), |(rel, why)| Err(why.refusal(rel)))
}

/// Write each of `files`, named from the state folder, as a shared record.
///
/// # Errors
/// One is not to be written again, and then none is; or one could not be read or written, and
/// those before it are.
pub fn clean(site: &Site, files: &[Holding]) -> Result<(), String> {
    check(files)?;
    let mut shared = Shared::of(site);
    for file in files {
        write_any(site, &mut shared, &file.path)?;
    }
    Ok(())
}

/// The files of the shift folder `dir` that Git shares where they are, or will once the shift is
/// filed.
fn reachable(site: &Site, dir: &str) -> Result<Vec<String>, String> {
    let repo = Repo::of(site.workspace());
    if !repo.shared() {
        return Ok(Vec::new());
    }
    let archive = archive::root(site)
        .and_then(|root| {
            root.strip_prefix(site.state().root())
                .ok()
                .map(Path::to_path_buf)
        })
        .map(|root| root.to_string_lossy().replace('\\', "/"));
    // An agent's folder is filed inside its shift's.
    let shift = dir.split(&format!("/{AGENTS_FOLDER}/")).next().unwrap_or(dir);
    let places = |rel: &str| -> Vec<String> {
        let filed = archive
            .as_ref()
            .map(|archive| format!("{archive}/{}/{}", name(shift), filed_rel(rel)));
        std::iter::once(rel.to_owned())
            .chain(filed)
            .map(|rel| repo.from_top(&rel))
            .collect()
    };
    let files: Vec<String> = tree(&site.state().root().join(dir))?
        .files
        .into_iter()
        .map(|file| format!("{dir}/{file}"))
        .collect();
    let asked: Vec<String> = files.iter().flat_map(|rel| places(rel)).collect();
    let hidden: BTreeSet<String> = ignored_now(&repo, &asked)?;
    Ok(files
        .into_iter()
        .filter(|rel| places(rel).iter().any(|place| !hidden.contains(place)))
        .filter(|rel| !is_raw(site, rel) && !is_settings(site, rel))
        .collect())
}

/// Write what the shift has recorded so far as shared records: everything in its folder that Git
/// shares there, or will where the shift is filed. A record that cannot be written so is named in
/// the shift log, and the others still are.
pub fn settle(site: &Site) {
    if !archive::may_share(site) {
        return;
    }
    let Some(dir) = site
        .selected_shift()
        .and_then(|run| shift_dir(site.state(), &run))
    else {
        return;
    };
    let files = match reachable(site, &dir) {
        Ok(files) => files,
        Err(why) => return left(site, &why),
    };
    if files.is_empty() {
        return;
    }
    let mut shared = Shared::of(site);
    for rel in files {
        if let Err(why) = write_any(site, &mut shared, &rel) {
            left(site, &why);
        }
    }
}

fn left(site: &Site, why: &str) {
    shift_log::note_once(
        site,
        &format!("a shared record still names this computer: {why}"),
    );
}
