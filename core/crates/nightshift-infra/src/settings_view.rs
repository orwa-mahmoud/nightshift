//! Every setting of the rules file, as one screen shows it for the project, for a waiting plan or
//! for one shift: its value there, whose value it is, the project's and the built-in one, and a
//! change to it. A plan and a shift start from the project's settings; a value of their own is kept
//! in their own rules file and holds for them alone. A plan's own file becomes its shift's when the
//! plan starts.

use std::path::PathBuf;

use nightshift_domain::rule_schema::{self, Kind, Leaf};
use serde_json::{Map, Value};

use crate::rule_change::{self, Scope};
use crate::site::Site;
use crate::{plan_choice, plans, profile, rules_loader};

/// What the rules file records of the entries a plan took from the catalogs: records the app
/// writes, not settings a person chooses.
const RECORDS: [&str; 2] = ["plan.contract", "plan.itemTemplate"];

/// The setting whose choices are the profiles the project's catalog holds.
const PROFILE: &str = "plan.profile";

/// The setting a running shift changes elsewhere: its length is its deadline, moved with
/// `ns extend` or the shift page.
const DEADLINE: &str = "shift.hours";

/// Where the settings are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Project,
    /// A waiting plan, by its key.
    Plan(String),
    /// A shift that is not filed, by its name.
    Shift(String),
}

/// Whose value a setting has at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The plan's or the shift's own.
    Own,
    /// The project's rules.
    Project,
    /// No file says it; the value Nightshift ships with answers.
    BuiltIn,
}

impl Source {
    /// Its name, as the app's contract spells it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Project => "project",
            Self::BuiltIn => "built-in",
        }
    }
}

/// One setting at a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub leaf: Leaf,
    /// The value in force there; `None` when nothing says it and nothing is built in.
    pub value: Option<Value>,
    pub source: Source,
    /// What the project's rules say of it, before the built-in answers.
    pub project: Option<Value>,
    pub built_in: Option<Value>,
    /// It is changed at this place; a running shift's length is its deadline instead.
    pub changeable: bool,
}

impl Row {
    /// A plan's or a shift's own value that is not what the project would give it.
    #[must_use]
    pub fn differs(&self) -> bool {
        self.source == Source::Own
            && self.value != self.project.clone().or_else(|| self.built_in.clone())
    }
}

/// The plan's own rules file.
fn plan_file(site: &Site, key: &str) -> Result<PathBuf, String> {
    let plan = plans::named(site, key)?;
    plan_choice::rules_file(site, &plan.key)
        .ok_or_else(|| "this project's layout keeps no rules beside a plan".to_owned())
}

/// The project's rules: what its own file holds.
pub(crate) fn project_rules(site: &Site) -> Result<Map<String, Value>, String> {
    match site.path("rules").filter(|f| f.is_file()) {
        Some(file) => rule_change::document(&file),
        None => Ok(Map::new()),
    }
}

/// The rules the place keeps of its own, and the files that answer after them for a shift, in
/// the order they answer. The project's file is never among the shift's own.
fn own_rules(site: &Site, place: &Place) -> Result<(Map<String, Value>, Vec<PathBuf>), String> {
    match place {
        Place::Project => Ok((Map::new(), Vec::new())),
        Place::Plan(key) => Ok((plan_choice::read_rules(&plan_file(site, key)?)?, Vec::new())),
        Place::Shift(_) => {
            let own = rules_loader::shift_file_path(site);
            let shared = site.path("rules");
            let mut kept = Map::new();
            let mut between = Vec::new();
            for file in rules_loader::layers(site)? {
                if Some(&file) == own.as_ref() {
                    kept = rule_change::document(&file)?;
                } else if Some(&file) != shared.as_ref() {
                    between.push(file);
                }
            }
            Ok((kept, between))
        }
    }
}

/// The site a place's settings are read and written through.
fn site_of(site: &Site, place: &Place) -> Site {
    match place {
        Place::Shift(name) => rule_change::of_shift(&site.for_shift(name)),
        _ => site.clone(),
    }
}

/// Every setting at `place`, in the schema's order.
///
/// # Errors
/// The schema or a rules file cannot be read, or the plan is not there.
pub fn view(site: &Site, place: &Place) -> Result<Vec<Row>, String> {
    let site = site_of(site, place);
    let schema = rule_change::schema()?;
    let project = project_rules(&site)?;
    let (own, between) = own_rules(&site, place)?;
    let between = between
        .iter()
        .map(|f| rule_change::document(f))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = Vec::new();
    for mut leaf in rule_schema::leaves(&schema, &[]) {
        if RECORDS.contains(&leaf.name.as_str()) {
            continue;
        }
        if leaf.name == PROFILE {
            leaf.kind = Kind::Choice;
            leaf.choices = profile::keys(&site);
        }
        let Some(rule) = rule_schema::find(&schema, &leaf.name) else {
            continue;
        };
        let built_in = rule_change::built_in(&rule);
        let mine = rule.of(&own).cloned();
        let theirs = between
            .iter()
            .find_map(|doc| rule.of(doc).cloned())
            .or_else(|| rule.of(&project).cloned());
        // The project keeps no value of a plan's or a shift's own.
        let mine = mine.filter(|_| *place != Place::Project);
        let (value, source) = match (mine, &theirs) {
            (Some(v), _) => (Some(v), Source::Own),
            (None, Some(v)) => (Some(v.clone()), Source::Project),
            (None, None) => (built_in.clone(), Source::BuiltIn),
        };
        rows.push(Row {
            changeable: !(matches!(place, Place::Shift(_)) && leaf.name == DEADLINE),
            leaf,
            value,
            source,
            project: theirs,
            built_in,
        });
    }
    Ok(rows)
}

/// The words `ns set-rule` takes for `value`: a string as it is, anything else as JSON.
fn words(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// Set the setting `name` at `place` to `value`, JSON null included where the setting takes it, or
/// with `None` take the place's own value off, so the project's answers for a plan or a shift, and
/// the built-in one for the project. `said` is how
/// the person asked, for the log of each running shift the change reaches.
///
/// # Errors
/// The setting is no setting, the value is not one it takes, or the rules cannot be written; in
/// words a person reads.
pub fn change(
    site: &Site,
    place: &Place,
    name: &str,
    value: Option<&Value>,
    said: &str,
) -> Result<(), String> {
    if RECORDS.contains(&name) {
        return Err(format!(
            "{name} records what the plan took; it is not a setting"
        ));
    }
    if name == PROFILE {
        if let Some(key) = value.and_then(Value::as_str) {
            profile::read(site, key)?;
        }
    }
    let text = value.map(words);
    match place {
        Place::Project => {
            rule_change::change(site, name, text.as_deref(), Scope::Project, said).map(|_| ())
        }
        Place::Shift(shift) => {
            let site = site.for_shift(shift);
            rule_change::change(&site, name, text.as_deref(), Scope::Shift, said).map(|_| ())
        }
        Place::Plan(key) => plan_change(site, key, name, text.as_deref()),
    }
}

/// A plan's own value of `name` set to `text`, or taken off with `None`.
fn plan_change(site: &Site, key: &str, name: &str, text: Option<&str>) -> Result<(), String> {
    let schema = rule_change::schema()?;
    let rule = rule_schema::find(&schema, name)
        .ok_or_else(|| format!("{name} is not a setting of rules.json"))?;
    let value = text.map(|t| rule.read(t)).transpose()?;
    if let Some(value) = &value {
        rule_change::named(site, &rule, value)?;
    }
    let file = plan_file(site, key)?;
    let mut rules = plan_choice::read_rules(&file)?;
    rule.put(&mut rules, value.as_ref())?;
    let next = nightshift_domain::json::pretty(&Value::Object(rules.clone())) + "\n";
    nightshift_domain::rules::scan(&next).map_err(|e| format!("the rules would not load: {e}"))?;
    plan_choice::write_rules(&file, &rules)
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}
