//! What a shift may do of the elevation categories, and who says so: the plan's or the shift's own
//! rules, the member settings, a profile, the project, or nobody, so the value Nightshift ships with
//! answers. Read for a plan before it starts, for a shift, and for a profile that is about to be chosen.

use nightshift_domain::resolve::CATEGORIES;
use nightshift_domain::rule_schema;
use serde_json::{json, Map, Value};

use super::{held, row, site_of, Held, Place, Source};
use crate::project::site::Site;
use crate::rules::catalog;
use crate::rules::profile::{self, PROFILES};
use crate::rules::rule_change;
use crate::rules::rules_check;

/// Who says whether a shift may do something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    /// The plan's or the shift's own rules.
    Own,
    /// The member settings laid over the project's.
    Settings,
    /// The profile of this title.
    Profile(String),
    Project,
    BuiltIn,
}

impl By {
    /// Its name, as the app's contract spells it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Own => Source::Own.key(),
            Self::Profile(_) => Source::Profile.key(),
            Self::Project => Source::Project.key(),
            Self::BuiltIn => Source::BuiltIn.key(),
        }
    }

    fn words(&self) -> String {
        match self {
            Self::Own => "the shift's own rules".to_owned(),
            Self::Settings => "the member settings".to_owned(),
            Self::Profile(title) => format!("the profile {title}"),
            Self::Project => "the project".to_owned(),
            Self::BuiltIn => "nothing decides, so the default".to_owned(),
        }
    }
}

/// Whether a shift may do one thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    /// The elevation category.
    pub category: &'static str,
    pub allowed: bool,
    pub by: By,
}

/// What a shift may do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permissions {
    /// The title of the profile in use, the recommended one where none is chosen.
    pub profile: String,
    /// Every category, in the order the plugin names them.
    pub each: Vec<Permission>,
}

impl Permissions {
    /// All of it in one line: what is allowed and what is not, each with who says so.
    #[must_use]
    pub fn line(&self) -> String {
        let told = |allowed: bool| {
            let mut groups: Vec<(&By, Vec<&str>)> = Vec::new();
            for p in self.each.iter().filter(|p| p.allowed == allowed) {
                match groups.iter_mut().find(|(by, _)| **by == p.by) {
                    Some((_, named)) => named.push(p.category),
                    None => groups.push((&p.by, vec![p.category])),
                }
            }
            if groups.is_empty() {
                return "nothing".to_owned();
            }
            let groups: Vec<String> = groups
                .iter()
                .map(|(by, named)| format!("{} ({})", named.join(", "), by.words()))
                .collect();
            groups.join("; ")
        };
        format!(
            "profile {}; allowed: {}; not allowed: {}",
            self.profile,
            told(true),
            told(false)
        )
    }
}

/// What is about to be chosen, beside what the place's files say.
#[derive(Debug, Clone, Copy, Default)]
pub struct Choosing<'a> {
    /// The profile a new plan would take.
    pub profile: Option<&'a str>,
    /// The member settings a start would take.
    pub settings: Option<&'a str>,
}

/// The title of the profile `key`, or the key of one no catalog holds.
fn title(site: &Site, key: &str) -> String {
    crate::installed::plugin::root()
        .and_then(|root| {
            catalog::index("ns profile", &root, Some(site), PROFILES)
                .into_iter()
                .find(|entry| entry.key == key)
        })
        .map_or_else(|| key.to_owned(), |entry| entry.title)
}

/// The profiles that answer for `held`, the first one first: the one chosen there, then the
/// project's, which answers for what the first leaves out.
fn profiles(held: &Held) -> Vec<String> {
    let project = profile::named_in(&held.project);
    let mut named: Vec<String> = std::iter::once(&held.own)
        .chain(&held.between)
        .find_map(profile::named_in)
        .into_iter()
        .chain(project)
        .collect();
    named.dedup();
    named
}

/// The member settings `name`, as a start lays them over the project's rules.
fn member(site: &Site, name: &str) -> Result<Map<String, Value>, String> {
    if let Some(problem) = rules_check::member_problems(site, name).into_iter().next() {
        return Err(problem);
    }
    let folder = site
        .path("settings")
        .ok_or("this project's layout keeps no member settings")?;
    rule_change::document(&folder.join(format!("{name}.json")))
}

/// What a shift of `place` may do, with what is `choosing` in force.
///
/// # Errors
/// The schema, a rules file or the member settings cannot be read, or the plan is not there.
pub fn permissions(site: &Site, place: &Place, choosing: Choosing) -> Result<Permissions, String> {
    let site = site_of(site, place);
    let schema = rule_change::schema()?;
    let mut held = held(&site, place)?;
    if let Some(name) = choosing.settings {
        held.between = vec![member(&site, name)?];
    }
    if let Some(key) = choosing.profile {
        held.own
            .insert(profile::BLOCK.into(), json!({ profile::FIELD: key }));
    }
    let named = profiles(&held);
    let read: Vec<_> = named
        .iter()
        .filter_map(|key| Some((key, profile::read(&site, key).ok()?.1)))
        .collect();
    let chosen = held.profile(&site, &schema);
    let leaves = rule_schema::leaves(&schema, &super::RECORDS);
    let mut each = Vec::new();
    for category in CATEGORIES {
        let name = format!("elevation.{category}.policy");
        let known = rule_schema::find(&schema, &name)
            .zip(leaves.iter().find(|leaf| leaf.name == name).cloned());
        let Some((rule, leaf)) = known else {
            continue;
        };
        let says = chosen.as_ref().and_then(|p| profile::says(p, &name));
        let Some(found) = row(place, &held, leaf, &rule, says.as_ref()) else {
            continue;
        };
        let between: Vec<&Map<String, Value>> = held.between.iter().collect();
        let by = match found.source {
            Source::Own => By::Own,
            Source::Project if rule.among(&between).is_some() => By::Settings,
            Source::Project => By::Project,
            Source::BuiltIn => By::BuiltIn,
            Source::Profile => {
                let key = read
                    .iter()
                    .find(|(_, p)| p.permissions.iter().any(|(c, _)| c == category))
                    .map_or(profile::RECOMMENDED, |(key, _)| key.as_str());
                By::Profile(title(&site, key))
            }
        };
        each.push(Permission {
            category,
            allowed: found.value.as_ref().and_then(Value::as_str) != Some("deny"),
            by,
        });
    }
    let in_use = named.first().map_or(profile::RECOMMENDED, String::as_str);
    Ok(Permissions {
        profile: title(&site, in_use),
        each,
    })
}
