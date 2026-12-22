//! The rules that say what History cleanup keeps and drops: the one place that answers which rules
//! are in use and which file they come from, and that changes a project's own copy of them. The
//! rules shape the condensed history alone; they approve no deletion.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::template_copy::{self, Marker, Standing};

use crate::rule_change::{self, Scope};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::templates::{self, Template};
use crate::{paths, plugin, prefs, settings_view, write};

/// The setting that names a project's own copy.
pub const SETTING: &str = "archive.historyTemplatePath";
/// The built-in rules, below the plugin's folder.
pub const BUILT_IN: &str = "skills/nightshift/references/history/keep-drop.md";
/// The folder a new copy goes in, as the layout names it: it is shared with the rules themselves.
const FOLDER: &str = "settings";
/// What the name of a copy starts with.
const NAME: &str = "history-rules";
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
}

/// The rules the project uses.
///
/// # Errors
/// The project's settings or the built-in rules cannot be read.
pub fn in_use(plugin: &Path, site: &Site) -> Result<InUse, String> {
    let rules = settings_view::project_rules(site)?;
    answer(plugin, site, templates::named(&rules, SETTING))
}

/// The rules the shift of `site` uses: the copy its own settings name, else the project's.
///
/// # Errors
/// The built-in rules cannot be read.
pub fn in_use_by_shift(plugin: &Path, site: &Site) -> Result<InUse, String> {
    let (block, key) = SETTING.split_once('.').unwrap_or((SETTING, ""));
    let named = prefs::pref_read_only(site, block, key);
    answer(plugin, site, Some(named.as_str()).filter(|n| !n.is_empty()))
}

/// The rules of the copy at `named`, else the built-in ones.
fn answer(plugin: &Path, site: &Site, named: Option<&str>) -> Result<InUse, String> {
    let copy = named.map(|path| templates::read(plugin, site, SETTING, path, Some(BUILT_IN)));
    if let Some(own) = copy.as_ref().filter(|c| c.standing != Standing::Missing) {
        return Ok(InUse {
            source: Source::Copy,
            file: own.file.clone(),
            text: own.text.clone(),
            copy,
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
    })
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
    match now.copy.filter(|_| now.source == Source::Copy) {
        Some(copy) => {
            templates::rewrite(&copy.file, copy.marker.as_ref(), &text)?;
            Ok(Saved::Edited(copy.file))
        }
        None => {
            let marker = Marker::of(BUILT_IN, &plugin::version(plugin, None), &now.text);
            make(site, &template_copy::joined(Some(&marker), &text))
        }
    }
}

/// The folder the copies Nightshift makes are kept in.
fn folder(site: &Site) -> PathBuf {
    site.workspace().join(site.name(FOLDER))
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
            fs::symlink_metadata(&there).is_err()
                || fs::read_to_string(&there).is_ok_and(|held| held == text)
        })
        .ok_or_else(|| {
            format!(
                "{} holds {MOST_COPIES} copies of the history rules; remove the ones no longer used",
                paths::shown(&folder)
            )
        })?;
    let file = folder.join(&name);
    fs::create_dir_all(&folder)
        .and_then(|()| write::replace(&file, text))
        .map_err(|e| format!("{} was not written: {e}", paths::shown(&file)))?;
    Ok(Saved::Made {
        named: format!("{}/{name}", site.name(FOLDER)),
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
