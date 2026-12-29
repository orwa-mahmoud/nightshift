//! What a shift may do of the elevation categories, and who says so: the plan's or the shift's own
//! rules, the member settings, a profile, the project, or nobody, so the value Nightshift ships with
//! answers. Read for a plan before it starts, for a shift, and for a profile that is about to be chosen.

use std::path::Path;

use nightshift_domain::profile::Profile;
use nightshift_domain::resolve::CATEGORIES;
use nightshift_domain::rule_schema;
use serde_json::{json, Map, Value};

use super::{held, row, site_of, Held, Place, Source};
use crate::project::site::Site;
use crate::rules::profile;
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

/// The title of the profile `key`, from the copy in `folder` when that is of this profile, else from
/// the catalog, else the key.
fn title(site: &Site, key: &str, folder: Option<&std::path::Path>) -> String {
    let named = |folder: &&std::path::Path| {
        crate::rules::profile::named_in_folder(folder).as_deref() == Some(key)
    };
    let text = folder.filter(named).and_then(|folder| {
        crate::rules::profile::read_copy(folder)
            .ok()
            .flatten()
            .map(|(text, _)| text)
    });
    crate::rules::profile::title_of(site, key, text.as_deref())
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
        profile::read(&site, key)?;
        held.own
            .insert(profile::BLOCK.into(), json!({ profile::FIELD: key }));
    }
    let named = profiles(&held);
    let folder = super::folder_of(&site, place);
    // A profile being looked at before it is chosen is read from the catalog, never from a copy.
    let folder = folder.as_deref().filter(|_| choosing.profile.is_none());
    let read = each_profile(&site, &held, &named, folder);
    let chosen = held.profile(&site, &schema, folder);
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
        let Some(found) = row(
            place,
            &held,
            leaf,
            &rule,
            says.as_ref(),
            named.first().map(String::as_str),
        ) else {
            continue;
        };
        let between: Vec<&Map<String, Value>> = held.between.iter().collect();
        let by = match found.source {
            Source::Own => By::Own,
            Source::Project if rule.among(&between).is_some() => By::Settings,
            Source::Project => By::Project,
            Source::BuiltIn => By::BuiltIn,
            Source::Profile => {
                let key = held
                    .freeze
                    .as_ref()
                    .and_then(|freeze| freeze.profile_key.as_deref())
                    .or_else(|| {
                        read.iter()
                            .find(|(_, p)| p.permissions.iter().any(|(c, _)| c == category))
                            .map(|(key, _)| key.as_str())
                    })
                    .unwrap_or(profile::RECOMMENDED);
                By::Profile(shown_title(&site, &held, key, folder))
            }
        };
        each.push(Permission {
            category,
            allowed: found.value.as_ref().and_then(Value::as_str) != Some("deny"),
            by,
        });
    }
    let in_use = named.first().map_or(profile::RECOMMENDED, String::as_str);
    let profile = shown_title(&site, &held, in_use, folder);
    Ok(Permissions { profile, each })
}

/// Each profile `named` reads as, from the copy in `folder` when the folder's own rules name it.
fn each_profile<'a>(
    site: &Site,
    held: &Held,
    named: &'a [String],
    folder: Option<&Path>,
) -> Vec<(&'a String, Profile)> {
    let own = held
        .own
        .get(profile::BLOCK)
        .and_then(|b| b.get(profile::FIELD))
        .and_then(Value::as_str);
    let copy = folder.and_then(|folder| profile::read_copy(folder).ok().flatten());
    named
        .iter()
        .filter_map(|key| {
            let copied = copy.as_ref().filter(|_| own == Some(key.as_str()));
            match copied {
                Some((_, profile)) => Some((key, profile.clone())),
                None => Some((key, profile::read(site, key).ok()?.1)),
            }
        })
        .collect()
}

/// The profile's name as the page says it: the one the shift started with, else its heading now.
fn shown_title(site: &Site, held: &Held, key: &str, folder: Option<&Path>) -> String {
    held.freeze
        .as_ref()
        .and_then(|freeze| freeze.profile_title.clone())
        .unwrap_or_else(|| title(site, key, folder))
}
