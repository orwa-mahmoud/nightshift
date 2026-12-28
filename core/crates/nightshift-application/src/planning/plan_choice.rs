//! What a plan starts from and how its shift works, kept beside its text: the plan contract and
//! plan item template it took from the catalogs, and its own settings (questions, checks and
//! length), in the plan folder's own `rules.json`. Start moves the folder whole, so that file
//! becomes the shift's own rules file, and the plan's text holds only its contract's own words.
//!
//! A catalog with one entry gives it without asking; with more, the person picks, and the entry
//! offered first is the one in use: the pick of the profile the project chooses, else the shipped
//! one. The profile a plan chooses is kept here too, beside the entries it took.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use nightshift_domain::line_ends::without_mark;
use nightshift_domain::plan;
use nightshift_domain::shift_choices::{Choices, Setting};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::catalog;
use crate::system::write;

/// The block of a plan's own rules that names the catalog entries it took.
const BLOCK: &str = "plan";
/// The field of that block that names the plan contract.
const CONTRACT: &str = "contract";
/// The field of that block that names the plan item template.
const ITEM_TEMPLATE: &str = "itemTemplate";

/// The shipped contract every plan is offered first, for a core that finds no plugin copy to read
/// the catalog from.
const SHIPPED_CONTRACT: &str = include_str!(
    "../../../../../plugins/nightshift/skills/nightshift/references/plan/contracts/recommended.md"
);

/// One entry a plan can start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub key: String,
    pub title: String,
    pub file: PathBuf,
    /// The one offered first: the entry in use.
    pub chosen: bool,
}

/// The key of the entry Nightshift ships for `catalog`, in use when no profile picks another.
fn shipped_key(catalog: &str) -> &'static str {
    if catalog == catalog::PLAN_CONTRACTS {
        catalog::PLAN_CONTRACT_IN_USE
    } else {
        catalog::PLAN_ITEM_IN_USE
    }
}

/// Every entry of `catalog` a plan can start from, in the catalog's order, exactly one of them
/// chosen: the pick of the project's profile, else the shipped one, else the first. A pick the
/// catalog does not offer is said on stderr. None without a plugin copy to read the catalog from.
#[must_use]
pub fn offers(site: &Site, catalog: &str) -> Vec<Offer> {
    let Some(plugin) = crate::installed::plugin::root() else {
        return Vec::new();
    };
    let entries = catalog::index("ns", &plugin, Some(site), catalog);
    let at = |key: &str| entries.iter().position(|e| e.key == key);
    let picked = crate::rules::profile::project_pick(site, catalog, "ns");
    let chosen = picked
        .as_deref()
        .and_then(at)
        .or_else(|| at(shipped_key(catalog)))
        .unwrap_or(0);
    if let (Some(key), Some(instead)) = (picked, entries.get(chosen)) {
        if key != instead.key {
            eprintln!(
                "ns: the profile names {key}, which the {catalog} catalog does not offer, so {} is used",
                instead.key
            );
        }
    }
    entries
        .into_iter()
        .enumerate()
        .map(|(at, e)| Offer {
            key: e.key,
            title: e.title,
            file: e.file,
            chosen: at == chosen,
        })
        .collect()
}

/// The entry of `catalog` a plan takes: the one `asked` names, else the one in use.
///
/// # Errors
/// The catalog holds no entry, or none at the key asked, in words that name the keys it holds.
pub fn pick(site: &Site, catalog: &str, asked: Option<&str>) -> Result<Offer, String> {
    let all = offers(site, catalog);
    let asked = asked.map(str::trim).filter(|k| !k.is_empty());
    let found = match asked {
        Some(key) => all.iter().find(|o| o.key == key),
        None => all.iter().find(|o| o.chosen),
    };
    found.cloned().ok_or_else(|| match asked {
        Some(key) => catalog::none_named(catalog, key, all.into_iter().map(|o| o.key)),
        None => format!("the {catalog} catalog holds no entry a plan can start from"),
    })
}

/// The contract a new plan takes: the text of the plan-contracts entry `asked` names, else of the
/// one in use, and its key. With no plugin copy to read the catalog from, or a catalog that offers
/// no entry, the shipped contract this core carries, under its key.
///
/// # Errors
/// The entry asked for is not in the catalog, or its file cannot be read.
pub fn contract(site: &Site, asked: Option<&str>) -> Result<(String, String), String> {
    let shipped = || {
        (
            catalog::PLAN_CONTRACT_IN_USE.to_owned(),
            plan::contract_text(SHIPPED_CONTRACT),
        )
    };
    let offer = match pick(site, catalog::PLAN_CONTRACTS, asked) {
        Ok(offer) => offer,
        Err(_) if asked.is_none() => return Ok(shipped()),
        Err(why) => return Err(why),
    };
    let text = fs::read_to_string(&offer.file).map_err(|e| {
        format!(
            "the plan contract {} could not be read from {}: {e}",
            offer.key,
            offer.file.display()
        )
    })?;
    Ok((offer.key, plan::contract_text(&text)))
}

/// The plan folder `key`'s own rules file, whether or not it is there yet.
#[must_use]
pub fn rules_file(site: &Site, key: &str) -> Option<PathBuf> {
    crate::planning::plans::path_in(site, "plan-rules", key)
}

/// What the rules file at `file` holds; empty when there is none.
///
/// # Errors
/// The file is there but is not a JSON object, in words that name it.
pub fn read_rules(file: &Path) -> Result<Map<String, Value>, String> {
    if !file.is_named() {
        return Ok(Map::new());
    }
    if !is_plain_file(file) {
        return Err(format!("{} is not a plain file", file.display()));
    }
    let text = fs::read_to_string(file)
        .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
    match serde_json::from_str::<Value>(without_mark(&text)) {
        Ok(Value::Object(rules)) => Ok(rules),
        Ok(_) => Err(format!("{} is not a JSON object", file.display())),
        Err(e) => Err(format!("{} is not JSON: {e}", file.display())),
    }
}

/// Writes `rules` to `file`, or takes the file away when they hold nothing.
///
/// # Errors
/// The file could not be written or removed.
pub fn write_rules(file: &Path, rules: &Map<String, Value>) -> io::Result<()> {
    if rules.is_empty() {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace(
        file,
        &(nightshift_domain::json::pretty(&Value::Object(rules.clone())) + "\n"),
    )
}

/// What the plan `key`'s own rules hold; nothing in a layout that keeps none beside a plan.
///
/// # Errors
/// They cannot be read, in words that name the file.
pub fn own_rules(site: &Site, key: &str) -> Result<Map<String, Value>, String> {
    rules_file(site, key).map_or_else(|| Ok(Map::new()), |file| read_rules(&file))
}

fn plan_rules(site: &Site, key: &str) -> Result<(PathBuf, Map<String, Value>), String> {
    let file = rules_file(site, key).ok_or("this layout keeps no rules beside a plan")?;
    let rules = read_rules(&file)?;
    Ok((file, rules))
}

/// The settings the plan `key` chose for its shift, as its own rules file says them; a choice it
/// leaves out is the project's.
///
/// # Errors
/// The plan's rules file cannot be read.
pub fn settings(site: &Site, key: &str) -> Result<Choices, String> {
    plan_rules(site, key).map(|(_, rules)| Choices::from_rules(&rules))
}

/// Gives the plan `key` the settings `set` makes, and takes off the ones `off` names, so the
/// project's answer for them again. The choices a plan written earlier says in lines of its own,
/// in `text`, move into its rules with them, so none is lost when those lines leave its text.
///
/// # Errors
/// The plan's rules file cannot be read or written.
pub fn keep_settings(
    site: &Site,
    key: &str,
    text: &str,
    set: &Choices,
    off: &[Setting],
) -> Result<(), String> {
    let kept = settings(site, key)?;
    let all = set.or(kept).or(Choices::of(text));
    set_settings(site, key, &all, off)
}

/// Gives the plan `key` the settings `set` makes, and takes off the ones `off` names, so the
/// project's answer for them again.
///
/// # Errors
/// The plan's rules file cannot be read or written.
pub fn set_settings(site: &Site, key: &str, set: &Choices, off: &[Setting]) -> Result<(), String> {
    let (file, mut rules) = plan_rules(site, key)?;
    set.into_rules(&mut rules);
    for setting in off {
        setting.take_off(&mut rules);
    }
    write_rules(&file, &rules).map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// The plan item template the plan `key` took; `None` when it names none.
#[must_use]
pub fn item_template(site: &Site, key: &str) -> Option<String> {
    let (_, rules) = plan_rules(site, key).ok()?;
    template_taken(&rules)
}

/// The plan item template `rules` name; `None` when they name none.
fn template_taken(rules: &Map<String, Value>) -> Option<String> {
    rules
        .get(BLOCK)?
        .get(ITEM_TEMPLATE)?
        .as_str()
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
}

/// The file of the plan item template the plan `key` uses: the one it took, else the one in use.
#[must_use]
pub fn item_template_file(site: &Site, key: Option<&str>) -> Option<PathBuf> {
    let asked = key.and_then(|k| item_template(site, k));
    pick(site, catalog::PLAN_ITEMS, asked.as_deref())
        .ok()
        .map(|o| o.file)
}

/// The file of the plan item template the items of the shift in `folder` were written by: the one
/// its plan took, which its rules file still names, else the one in use.
///
/// # Errors
/// The shift's rules file cannot be read.
pub fn shift_item_template_file(site: &Site, folder: &Path) -> Result<Option<PathBuf>, String> {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let rules = rules_file(site, &name)
        .and_then(|file| Some(folder.join(file.file_name()?)))
        .map_or_else(|| Ok(Map::new()), |file| read_rules(&file))?;
    let taken = template_taken(&rules);
    Ok(pick(site, catalog::PLAN_ITEMS, taken.as_deref())
        .or_else(|_| pick(site, catalog::PLAN_ITEMS, None))
        .ok()
        .map(|o| o.file))
}

/// Records in the plan `key`'s own rules the catalog entries it took, and the profile it chose
/// when it chose one.
///
/// # Errors
/// The plan's rules file cannot be read or written.
pub fn record_picks(
    site: &Site,
    key: &str,
    contract: Option<&str>,
    item_template: Option<&str>,
    profile: Option<&str>,
) -> Result<(), String> {
    let (file, mut rules) = plan_rules(site, key)?;
    let block = rules
        .entry(BLOCK)
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(block) = block.as_object_mut() {
        for (field, value) in [
            (CONTRACT, contract),
            (ITEM_TEMPLATE, item_template),
            (crate::rules::profile::FIELD, profile),
        ] {
            if let Some(value) = value {
                block.insert(field.to_owned(), Value::String(value.to_owned()));
            }
        }
    }
    if rules
        .get(BLOCK)
        .is_some_and(|b| b.as_object().is_some_and(Map::is_empty))
    {
        rules.remove(BLOCK);
    }
    write_rules(&file, &rules).map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// Gives the plan `key` the profile `profile`, or with `None` takes its own away so the project's
/// answers again. The entries it already took stay: its text was made from them.
///
/// # Errors
/// The profile is not in the catalog, or the plan's rules file cannot be read or written.
pub fn choose_profile(site: &Site, key: &str, profile: Option<&str>) -> Result<(), String> {
    if let Some(profile) = profile {
        crate::rules::profile::read(site, profile)?;
    }
    let (file, mut rules) = plan_rules(site, key)?;
    match profile {
        Some(profile) => {
            let block = rules
                .entry(BLOCK)
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(block) = block.as_object_mut() {
                block.insert(
                    crate::rules::profile::FIELD.to_owned(),
                    Value::String(profile.to_owned()),
                );
            }
        }
        None => {
            if let Some(block) = rules.get_mut(BLOCK).and_then(Value::as_object_mut) {
                block.remove(crate::rules::profile::FIELD);
                if block.is_empty() {
                    rules.remove(BLOCK);
                }
            }
        }
    }
    write_rules(&file, &rules).map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// The profile the plan `key` chose for itself; `None` when it follows the project's.
#[must_use]
pub fn profile(site: &Site, key: &str) -> Option<String> {
    let (_, rules) = plan_rules(site, key).ok()?;
    crate::rules::profile::named_in(&rules)
}
