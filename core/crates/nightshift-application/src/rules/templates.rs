//! The templates a project's settings name: which file each setting points at, how it stands
//! against the built-in file it was made from, and what the two say differently. A template is the
//! person's: nothing said about it changes it, and [`seen`] writes its first line alone.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::TEMPLATE_SETTING;
use nightshift_domain::line_ends;
use nightshift_domain::template_copy::{self, Line, Marker, Standing};
use serde_json::{Map, Value};

use crate::installed::plugin;
use crate::project::paths;
use crate::project::site::Site;
use crate::rules::catalog;
use crate::rules::history_rules;
use crate::rules::settings_view;
use crate::system::write;

/// The settings that name a template no one built-in file stands for: what each was made from is
/// said by the copy alone.
const NO_ONE_FILE: [&str; 3] = [
    "receipts.templatePath",
    "handoff.templatePath",
    "archive.templatePath",
];

/// A template of the person's own, as one setting names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// The setting that names it.
    pub setting: String,
    /// Its path as the setting says it.
    pub named: String,
    pub file: PathBuf,
    pub marker: Option<Marker>,
    /// Its text without the marker's line; empty when it cannot be read.
    pub text: String,
    pub standing: Standing,
    /// The built-in file it is set beside, below the plugin's folder; `None` when none is known.
    pub built_in: Option<String>,
    /// Every line of the two; empty when they say the same or there is nothing to set beside it.
    pub difference: Vec<Line>,
}

/// The path the project's `rules` give the setting `name`; `None` when they name no file.
pub(crate) fn named<'r>(rules: &'r Map<String, Value>, name: &str) -> Option<&'r str> {
    let (block, rest) = name.split_once('.')?;
    rest.split('.')
        .try_fold(rules.get(block)?, |at, key| at.get(key))?
        .as_str()
        .filter(|path| !path.trim().is_empty())
}

/// The setting that names the template of the catalog `name`.
fn of_catalog(name: &str) -> String {
    format!("catalogs.{name}.template")
}

/// Checks that `setting` is one that can name a template: a catalog's own, or its earlier one.
///
/// # Errors
/// It names none, said with the ones that do.
pub fn check_setting(setting: &str) -> Result<(), String> {
    let mut all = Vec::from(NO_ONE_FILE.map(str::to_owned));
    all.push(history_rules::SETTING.to_owned());
    let mut earlier = Vec::new();
    for catalog in catalog::names().iter().filter_map(|n| catalog::row(n)) {
        all.push(of_catalog(&catalog.name));
        earlier.push(catalog.legacy_template);
    }
    let known = all.iter().chain(&earlier).any(|one| one == setting);
    if known && !setting.is_empty() {
        return Ok(());
    }
    Err(TEMPLATE_SETTING.refusal(setting, &all))
}

/// Each setting that can name a template, with the built-in file a copy for it starts from. A
/// catalog's earlier setting answers where its own says nothing.
fn settings(rules: &Map<String, Value>) -> Vec<(String, Option<String>)> {
    let mut all: Vec<_> = NO_ONE_FILE
        .iter()
        .map(|name| ((*name).to_owned(), None))
        .collect();
    all.push((
        history_rules::SETTING.to_owned(),
        Some(history_rules::BUILT_IN.to_owned()),
    ));
    for catalog in catalog::names().iter().filter_map(|n| catalog::row(n)) {
        let own = of_catalog(&catalog.name);
        let earlier = named(rules, &own).is_none() && !catalog.legacy_template.is_empty();
        let name = if earlier {
            catalog.legacy_template
        } else {
            own
        };
        all.push((name, Some(catalog.template)));
    }
    all
}

/// Whether `file`, there or not, is in the project.
pub(crate) fn in_project(site: &Site, file: &Path) -> bool {
    let file = paths::resolved_as_far(file);
    [site.workspace(), site.state().root()]
        .iter()
        .any(|folder| {
            crate::system::fs::resolved(folder).is_ok_and(|folder| file.starts_with(folder))
        })
}

/// The template at the path `named` that `setting` gives, set beside the file its marker names, or
/// `built_in` when it names none the plugin still has.
pub(crate) fn read(
    plugin: &Path,
    site: &Site,
    setting: &str,
    named: &str,
    built_in: Option<&str>,
) -> Template {
    let file = catalog::resolve(Some(site), named);
    // The history rules are read only from the project; any other template may be kept elsewhere.
    let reachable = setting != history_rules::SETTING || in_project(site, &file);
    let copy = fs::read_to_string(&file).ok().filter(|_| reachable);
    let mut found = Template {
        setting: setting.to_owned(),
        named: named.to_owned(),
        file,
        marker: None,
        text: String::new(),
        standing: Standing::Missing,
        built_in: built_in.map(str::to_owned),
        difference: Vec::new(),
    };
    let Some(copy) = copy else {
        return found;
    };
    let shipped = |file: &str| {
        let text = fs::read_to_string(plugin.join(file)).ok()?;
        Some((file.to_owned(), text))
    };
    let (marker, text) = template_copy::split(&copy);
    let made_from = marker.as_ref().and_then(|m| shipped(&m.file));
    found.standing = Standing::of(marker.as_ref(), made_from.as_ref().map(|(_, t)| t.as_str()));
    if let Some((beside, now)) = made_from.or_else(|| built_in.and_then(shipped)) {
        found.difference = template_copy::difference(text, &now);
        found.built_in = Some(beside);
        if found.difference.is_empty() {
            found.standing = Standing::Current;
        }
    }
    text.clone_into(&mut found.text);
    found.marker = marker;
    found
}

/// Every template the project's settings name.
///
/// # Errors
/// The project's rules cannot be read.
pub fn in_use(plugin: &Path, site: &Site) -> Result<Vec<Template>, String> {
    let rules = settings_view::project_rules(site)?;
    Ok(settings(&rules)
        .iter()
        .filter_map(|(setting, built_in)| {
            let path = named(&rules, setting)?;
            Some(read(plugin, site, setting, path, built_in.as_deref()))
        })
        .collect())
}

/// Write `text` under `marker`'s line in `file`, each line that stays with the line end it had.
pub(crate) fn rewrite(file: &Path, marker: Option<&Marker>, text: &str) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{} was not written: {e}", paths::shown(file));
    let before = fs::read_to_string(file).map_err(failed)?;
    let next = line_ends::kept(&before, &template_copy::joined(marker, text));
    write::replace(file, &next).map_err(failed)
}

/// Note that the person has read what the built-in file says now: the first line of the template
/// `setting` names then says it was compared with that one, and every other line stays.
///
/// # Errors
/// The setting names no template that can be compared, or its file cannot be written.
pub fn seen(plugin: &Path, site: &Site, setting: &str) -> Result<Template, String> {
    let own = in_use(plugin, site)?
        .into_iter()
        .find(|t| t.setting == setting)
        .ok_or_else(|| format!("{setting} names no template of your own"))?;
    if own.standing == Standing::Missing {
        return Err(format!(
            "{setting} names {}, which cannot be read; there is nothing to compare",
            own.named
        ));
    }
    let Some(built_in) = own.built_in.as_deref() else {
        return Err(format!(
            "{} does not say which built-in file it was made from, and {setting} can take a copy of several; there is nothing to compare it with",
            own.named
        ));
    };
    let file = plugin.join(built_in);
    let now = fs::read_to_string(&file)
        .map_err(|e| format!("{} cannot be read: {e}", paths::shown(&file)))?;
    let marker = Marker::of(built_in, &plugin::version(plugin, None), &now);
    rewrite(&own.file, Some(&marker), &own.text)?;
    Ok(read(plugin, site, setting, &own.named, Some(built_in)))
}
