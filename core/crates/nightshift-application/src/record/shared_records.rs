//! The records others get through Git, and what they hold of this computer: which of them name one
//! of its paths or a conversation by its id, which seem to hold a password, key or token, and the
//! same records written without them. The shift at work writes its own that way; any other record
//! is written again only when the person names it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use nightshift_domain::path_text::name_of;
use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::Path;

use nightshift_domain::layout::{
    filed_rel, shift_dir, AGENTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER,
};
use nightshift_domain::secret_text::{self, Found, Look};
use nightshift_domain::sharing::{covers, is_filed_private, Category};

use crate::at_once;
use crate::filing::archive;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_files::revise_keeping_time;
use crate::record::revise::Revised;
use crate::record::shared_text::Shared;
use crate::record::sharing::{ignored_now, tree, Repo};
use crate::rules::rules_loader;
use crate::shift::list_history::rewriting_paths;
use crate::shift::shift_log;

/// How much of a file says whether it is text.
const OPENING: u64 = 8192;

/// Why a record is not one Nightshift writes again for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    /// Nightshift reads it as settings, which a program must still be able to open.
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
                "{rel} holds settings Nightshift reads, so it is not written again: keep the file personal, or share it as it is"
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

/// The text of the record at `path`; `None` for a link, a folder, a file that is no text, or one
/// that is gone.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    let unreadable = |e: std::io::Error| format!("{} cannot be read: {e}", path.display());
    if !is_plain_file(path) {
        return Ok(None);
    }
    let mut file = match fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        opened => opened.map_err(unreadable)?,
    };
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
        .any(|path| name_of(path.trim_end_matches('/')) == part)
}

/// Whether Nightshift reads the state file `rel` as settings.
pub(crate) fn is_settings(site: &Site, rel: &str) -> bool {
    let at = |key: &str| site.table().path_at(LAYOUT_VERSION, key);
    // A plan's rules and a shift's have the name of the project's.
    at("rules").is_some_and(|rules| name_of(rules) == name_of(rel))
        || [Category::Rules, Category::Catalogs]
            .into_iter()
            .flat_map(Category::keys)
            .filter_map(|key| at(key))
            .any(|pattern| covers(pattern.trim_end_matches('/'), rel))
}

/// Whether the state file `rel` holds one JSON record a line, as an event stream does.
fn is_stream(rel: &str) -> bool {
    Path::new(rel)
        .extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("jsonl"))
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
            conversations = conversations.max(shared.holds(name_of(rel)).1);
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

/// One find in a text: its kind and line, never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFind {
    pub kind: &'static str,
    pub line: usize,
}

/// A record, named from the state folder, whose text seems to hold a password, key or token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seeming {
    pub path: String,
    pub finds: Vec<SecretFind>,
    /// Why it is not one to write again; `None` for one that is.
    pub fixed: Option<Fixed>,
}

/// Of `files`, named from the state folder, those whose text seems to hold a password, key or
/// token. The finds name the kind and the line, never the value. A pattern of the owner's that
/// cannot be read is left unused; Nightshift's own list still runs.
///
/// # Errors
/// One of them cannot be read.
pub fn seeming<'a>(
    site: &Site,
    files: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<Seeming>, String> {
    let (look, _) = look_in_use(site);
    let root = site.state().root();
    let files: Vec<&String> = files.into_iter().collect();
    let read = at_once::each(&files, |rel| {
        let text = text_of(&root.join(rel))?;
        Ok(text.map(|text| (found_in(&text, &look), text)))
    });
    let mut out = Vec::new();
    for (rel, read) in files.into_iter().zip(read) {
        let read: Result<_, String> = read;
        let Some((mut found, text)) = read?.filter(|(found, _)| !found.is_empty()) else {
            continue;
        };
        found.sort_by(|a, b| a.line.cmp(&b.line).then(a.kind.cmp(b.kind)));
        out.push(Seeming {
            path: rel.clone(),
            finds: found
                .into_iter()
                .map(|one| SecretFind {
                    kind: one.kind,
                    line: one.line,
                })
                .collect(),
            fixed: fixed(site, rel, &text),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// The look the project's secret settings describe.
fn look_of(site: &Site) -> Look {
    let rules = rules_loader::in_force(site);
    let scalar = |name: &str| rules.as_ref().and_then(|held| held.get_scalar(name));
    let on = |name: &str| scalar(name).is_none_or(|value| value != "false");
    Look::of(
        on(secret_text::TAKE_OUT),
        on(secret_text::OWN_LIST),
        scalar(secret_text::ALSO).unwrap_or_default(),
        scalar(secret_text::NEVER).unwrap_or_default(),
    )
}

/// The look in use, and why a pattern of the owner's cannot be read. An unreadable pattern is
/// left unused; Nightshift's own list still runs.
fn look_in_use(site: &Site) -> (Look, Option<String>) {
    let mut look = look_of(site);
    if !look.take_out {
        return (look, None);
    }
    let mut problem = None;
    if let Err(why) = secret_text::pattern_ok(&look.also) {
        problem = Some(format!("{} {why}", secret_text::ALSO));
        look.also.clear();
    }
    if let Err(why) = secret_text::pattern_ok(&look.never) {
        let named = format!("{} {why}", secret_text::NEVER);
        problem = Some(match problem {
            Some(first) => format!("{first}; {named}"),
            None => named,
        });
        look.never.clear();
    }
    (look, problem)
}

/// Why a pattern of the owner's cannot be read; `None` when both can.
#[must_use]
pub fn secret_problem(site: &Site) -> Option<String> {
    look_in_use(site).1
}

/// `text` with each password, key or token replaced by `…`, and the finds that named them.
fn without_secrets(site: &Site, text: &str) -> (String, Vec<Found>) {
    let (look, problem) = look_in_use(site);
    if let Some(why) = problem {
        shift_log::note(site, &why);
    }
    if !look.take_out {
        return (text.to_owned(), Vec::new());
    }
    let found = found_in(text, &look);
    (secret_text::taken_out(text, &found), found)
}

/// The finds in `text` under `look`. A pattern that still cannot be read is left unused.
fn found_in(text: &str, look: &Look) -> Vec<Found> {
    if let Ok(found) = secret_text::finds(text, look) {
        found
    } else {
        let fallback = Look {
            also: String::new(),
            never: String::new(),
            ..look.clone()
        };
        secret_text::finds(text, &fallback).unwrap_or_default()
    }
}

/// What the shift log says of secrets taken out of `rel`, never the value.
fn told(rel: &str, found: &[Found]) -> String {
    let parts: Vec<String> = found
        .iter()
        .map(|one| format!("a {} on line {}", one.kind, one.line))
        .collect();
    format!("took {} out of {rel}", parts.join(" and "))
}

/// Write the record `rel` as a shared one, and answer the secrets taken out of it; `None` when it
/// was one already. An event stream named after a conversation is then named by that
/// conversation's label.
fn write(site: &Site, shared: &mut Shared<'_>, rel: &str) -> Result<Option<Vec<Found>>, String> {
    let path = site.state().root().join(rel);
    let Some(text) = text_of(&path)? else {
        return Ok(None);
    };
    let placed = shared.text(&text);
    let (next, found) = without_secrets(site, &placed);
    let called = if is_stream(rel) {
        shared.text(name_of(rel))
    } else {
        name_of(rel).to_owned()
    };
    if next == text && called == name_of(rel) {
        return Ok(None);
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
    if called != name_of(rel) {
        let to = path.with_file_name(&called);
        if to.is_named() {
            return Err(format!(
                "{} cannot be called {called}: there is a file of that name",
                path.display()
            ));
        }
        fs::rename(&path, &to).map_err(failed)?;
    }
    Ok(Some(found))
}

/// As [`write`], where the record may be a punch list whose changes are followed.
fn write_followed(site: &Site, shared: &mut Shared<'_>, rel: &str) -> Result<Vec<Found>, String> {
    let mut taken = Vec::new();
    rewriting_paths(site, rel, || {
        let written = write(site, shared, rel)?;
        let changed = written.is_some();
        taken = written.unwrap_or_default();
        Ok::<bool, String>(changed)
    })?;
    Ok(taken)
}

/// Whether every one of `paths`, named from the state folder, is a record to write again.
///
/// # Errors
/// One is not, and why.
pub fn check(site: &Site, paths: &[String]) -> Result<(), String> {
    for rel in paths {
        let Some(text) = text_of(&site.state().root().join(rel))? else {
            continue;
        };
        if let Some(why) = fixed(site, rel, &text) {
            return Err(why.refusal(rel));
        }
    }
    Ok(())
}

/// Write each of `paths`, named from the state folder, as a shared record: without this
/// computer's paths and conversation ids, and without a password, key or token.
///
/// # Errors
/// One is not to be written again, and then none is; or one could not be read or written, and
/// those before it are.
pub fn clean(site: &Site, paths: &[String]) -> Result<(), String> {
    check(site, paths)?;
    let mut shared = Shared::of(site);
    for rel in paths {
        write_followed(site, &mut shared, rel)?;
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
        .map(|root| crate::project::paths::shown(&root));
    // An agent's folder is filed inside its shift's.
    let shift = dir
        .split(&format!("/{AGENTS_FOLDER}/"))
        .next()
        .unwrap_or(dir);
    let places = |rel: &str| -> Vec<String> {
        let filed = archive
            .as_ref()
            .map(|archive| format!("{archive}/{}/{}", name_of(shift), filed_rel(rel)));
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
/// the shift log, and the others still are. A password, key or token taken out is named there too,
/// by file, kind and line, never by its value.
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
        match write_followed(site, &mut shared, &rel) {
            Ok(found) if !found.is_empty() => shift_log::note(site, &told(&rel, &found)),
            Ok(_) => {}
            Err(why) => left(site, &why),
        }
    }
}

fn left(site: &Site, why: &str) {
    shift_log::note_once(
        site,
        &format!("a shared record still names this computer: {why}"),
    );
}
