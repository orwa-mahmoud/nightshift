//! The rules that say what History cleanup keeps and drops: the one place that answers which rules
//! are in use and which file they come from, and that changes a project's own copy of them. A
//! project can also hold extra rules in a file of their own, which are followed on top of the ones
//! in use, built-in or a copy, and win where the two disagree. The rules shape the condensed
//! history alone; they approve no deletion.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::line_ends;
use nightshift_domain::template_copy::{self, Marker, Standing};

use crate::installed::plugin;
use crate::project::paths;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::catalog;
use crate::rules::prefs;
use crate::rules::rule_change::{self, Scope};
use crate::rules::settings_view;
use crate::rules::templates::{self, Template};
use crate::system::write;

/// The setting that names a project's own copy.
pub const SETTING: &str = "archive.historyTemplatePath";
/// The built-in rules, below the plugin's folder.
pub const BUILT_IN: &str = "skills/nightshift/references/history/keep-drop.md";
/// The folder a new copy goes in, as the layout names it: it is shared with the rules themselves.
const FOLDER: &str = "settings";
/// What the name of a copy starts with.
const NAME: &str = "history-rules";
/// The file of the extra rules, in the same folder. Its name does not start as a copy's does, so a
/// reset never removes it.
const EXTRA: &str = "extra-history-rules.md";
/// The most copies looked through for a free name.
const MOST_COPIES: u32 = 100;

/// Where the rules in use come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The plugin's own file.
    BuiltIn,
    /// The copy the setting names.
    Copy,
}

impl Source {
    /// Its name, as the app's contract and `ns history-rules` spell it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::BuiltIn => "built-in",
            Self::Copy => "copy",
        }
    }
}

/// The project's extra rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Their file, as a message names it.
    pub named: String,
    /// The rules, as Markdown.
    pub text: String,
}

/// The rules in use and where they come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub source: Source,
    /// The file they are read from.
    pub file: PathBuf,
    /// The rules, as Markdown.
    pub text: String,
    /// The copy the setting names, also when it cannot be read and the built-in rules answer.
    pub copy: Option<Template>,
    /// The rules followed on top of these, which win where the two disagree.
    pub extra: Option<Extra>,
}

/// The rules the project uses.
///
/// # Errors
/// The project's settings, its extra rules or the built-in rules cannot be read.
pub fn in_use(plugin: &Path, site: &Site) -> Result<InUse, String> {
    let rules = settings_view::project_rules(site)?;
    answer(plugin, site, templates::named(&rules, SETTING))
}

/// The rules the shift of `site` uses: the copy its own settings name, else the project's.
///
/// # Errors
/// The extra rules or the built-in rules cannot be read.
pub fn in_use_by_shift(plugin: &Path, site: &Site) -> Result<InUse, String> {
    let (block, key) = SETTING.split_once('.').unwrap_or((SETTING, ""));
    let named = prefs::pref_read_only(site, block, key);
    answer(plugin, site, Some(named.as_str()).filter(|n| !n.is_empty()))
}

/// Whether the rules can be read from the file at `named`: a copy is the project's own, so one kept
/// anywhere else is passed over for the built-in rules.
///
/// # Errors
/// It is outside the project; what to do instead.
pub fn can_name(site: &Site, named: &str) -> Result<(), String> {
    let file = catalog::resolve(Some(site), named);
    if templates::in_project(site, &file) {
        return Ok(());
    }
    Err(format!(
        "{SETTING} cannot be {named}: the history rules are read only from a file inside the project; keep the file there and give its path from the project's folder"
    ))
}

/// The rules of the copy at `named`, else the built-in ones, with the extra rules.
fn answer(plugin: &Path, site: &Site, named: Option<&str>) -> Result<InUse, String> {
    let extra = extra_rules(site)?;
    let copy = named.map(|path| templates::read(plugin, site, SETTING, path, Some(BUILT_IN)));
    if let Some(own) = copy.as_ref().filter(|c| c.standing != Standing::Missing) {
        return Ok(InUse {
            source: Source::Copy,
            file: own.file.clone(),
            text: own.text.clone(),
            copy,
            extra,
        });
    }
    let file = plugin.join(BUILT_IN);
    let text = fs::read_to_string(&file).map_err(|e| {
        format!(
            "the built-in history rules at {} cannot be read: {e}; install Nightshift again",
            paths::shown(&file)
        )
    })?;
    Ok(InUse {
        source: Source::BuiltIn,
        file,
        text,
        copy,
        extra,
    })
}

/// Where the extra rules are kept, as a message names it.
#[must_use]
pub fn extra_named(site: &Site) -> String {
    format!("{}/{EXTRA}", site.name(FOLDER))
}

/// The project's extra rules; `None` when it has none.
///
/// # Errors
/// Their file is there and cannot be read. A clean-up that went on would drop what they keep.
fn extra_rules(site: &Site) -> Result<Option<Extra>, String> {
    let named = extra_named(site);
    let file = folder(site).join(EXTRA);
    let unread = |why: &str| {
        format!(
            "the extra history rules in {named} cannot be read: {why}. Save the file as plain UTF-8 text in the project, or take the extra rules away with ns history-rules remove-extra"
        )
    };
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unread(&e.to_string())),
    };
    if !templates::in_project(site, &file) {
        return Err(unread("it leads to a file outside the project"));
    }
    Ok(Some(Extra { named, text }).filter(|extra| !extra.text.trim().is_empty()))
}

/// Write `text` as the project's extra rules, in place of the ones it has; the rules they are
/// followed on top of stay as they are. Answers whether anything was written.
///
/// # Errors
/// The text holds no rules, or the file cannot be read or written.
pub fn save_extra(site: &Site, text: &str) -> Result<bool, String> {
    if text.trim().is_empty() {
        return Err("the extra rules are empty; write at least one, or take them away".to_owned());
    }
    let held = extra_rules(site)?.map_or_else(String::new, |extra| extra.text);
    let next = line_ends::kept(&held, &format!("{}\n", text.trim_end()));
    if next == held {
        return Ok(false);
    }
    put(&folder(site).join(EXTRA), &next)?;
    Ok(true)
}

/// Take the project's extra rules away; the rules they were followed on top of stay as they are.
/// Answers whether there were any.
///
/// # Errors
/// Their file could not be removed.
pub fn remove_extra(site: &Site) -> Result<bool, String> {
    match fs::remove_file(folder(site).join(EXTRA)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{} was not removed: {e}", extra_named(site))),
    }
}

/// What saving rules did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// The rules in use say this already, so nothing was written.
    Same,
    /// The copy the setting names was changed in place.
    Edited(PathBuf),
    /// A copy was written, and is used once the setting names it as `named`.
    Made { file: PathBuf, named: String },
}

/// Write `text` as the project's own rules: into the copy in use, or a new one that says which
/// built-in rules it was made from. The setting that names a new copy is the caller's to change.
///
/// # Errors
/// The text holds no rules, or a file cannot be read or written.
pub fn write_rules(plugin: &Path, site: &Site, text: &str) -> Result<Saved, String> {
    let (_, text) = template_copy::split(text);
    if text.trim().is_empty() {
        return Err(
            "the rules are empty; write what to keep and what to drop, or reset them to the built-in rules"
                .to_owned(),
        );
    }
    let now = in_use(plugin, site)?;
    if template_copy::difference(text, &now.text).is_empty() {
        return Ok(Saved::Same);
    }
    let text = format!("{}\n", text.trim_end());
    if let Some(copy) = now.copy.filter(|_| now.source == Source::Copy) {
        templates::rewrite(&copy.file, copy.marker.as_ref(), &text)?;
        Ok(Saved::Edited(copy.file))
    } else {
        let marker = Marker::of(BUILT_IN, &plugin::version(plugin, None), &now.text);
        make(site, &template_copy::joined(Some(&marker), &text))
    }
}

/// The folder the copies Nightshift makes and the extra rules are kept in.
fn folder(site: &Site) -> PathBuf {
    site.workspace().join(site.name(FOLDER))
}

/// Write `text` to `file`, whose folder is made when it is not there.
fn put(file: &Path, text: &str) -> Result<(), String> {
    file.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| write::replace(file, text))
        .map_err(|e| format!("{} was not written: {e}", paths::shown(file)))
}

/// Write `text` as a new copy, under the first name no other text has.
fn make(site: &Site, text: &str) -> Result<Saved, String> {
    let folder = folder(site);
    let name = (1..=MOST_COPIES)
        .map(|n| match n {
            1 => format!("{NAME}.md"),
            n => format!("{NAME}-{n}.md"),
        })
        .find(|name| {
            let there = folder.join(name);
            !there.is_named()
                || fs::read_to_string(&there).is_ok_and(|held| held == text)
        })
        .ok_or_else(|| {
            format!(
                "{} holds {MOST_COPIES} copies of the history rules; remove the ones no longer used",
                paths::shown(&folder)
            )
        })?;
    let file = folder.join(&name);
    put(&file, text)?;
    Ok(Saved::Made {
        // By the default name, which leads to the records folder wherever each clone keeps it.
        named: format!("{STATE_FOLDER}/{FOLDER}/{name}"),
        file,
    })
}

/// Save `text` as the project's own rules and use them from now on. `said` is how the person asked,
/// for the log of each running shift.
///
/// # Errors
/// Why the rules in use are what they were.
pub fn save(plugin: &Path, site: &Site, text: &str, said: &str) -> Result<(), String> {
    let Saved::Made { file, named } = write_rules(plugin, site, text)? else {
        return Ok(());
    };
    rule_change::change(site, SETTING, Some(&named), Scope::Project, said)
        .map(|_| ())
        .map_err(|why| {
            format!(
                "{why}. What you wrote is kept in {} and is not used yet",
                paths::shown(&file)
            )
        })
}

/// Whether the copy at `file` is one Nightshift made, which goes when the rules are reset. A file
/// the person keeps anywhere else is theirs and stays.
#[must_use]
pub fn goes_with_reset(site: &Site, file: &Path) -> bool {
    file.parent() == Some(folder(site).as_path())
        && file
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(NAME))
        && is_plain_file(file)
}

/// Remove the copy at `file`, which no setting names any more, when Nightshift made it. Answers
/// whether it went.
///
/// # Errors
/// It could not be removed.
pub fn let_go(site: &Site, file: &Path) -> Result<bool, String> {
    if !goes_with_reset(site, file) {
        return Ok(false);
    }
    write::drop_path(file).map_err(|e| {
        format!(
            "the built-in rules are used again, but {} was not removed: {e}",
            paths::shown(file)
        )
    })?;
    Ok(true)
}

/// Use the built-in rules again: the setting names no copy, and one Nightshift made is removed.
/// `said` is as [`save`] takes it.
///
/// # Errors
/// Why the copy is still in use, or still there.
pub fn reset(plugin: &Path, site: &Site, said: &str) -> Result<(), String> {
    let Some(copy) = in_use(plugin, site)?.copy else {
        return Ok(());
    };
    rule_change::change(site, SETTING, None, Scope::Project, said)?;
    let_go(site, &copy.file).map(|_| ())
}
