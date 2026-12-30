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

use nightshift_domain::gates;
use nightshift_domain::line_ends::without_mark;
use nightshift_domain::plan;
use nightshift_domain::plan_edit::{self, NO_GATES};
use nightshift_domain::punch;
use nightshift_domain::shift_choices::{Choices, Setting};
use nightshift_domain::team::Team;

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

/// Why a plan edit was refused, in words a person reads.
fn edit_said(why: nightshift_domain::plan_edit::Refused) -> String {
    match why {
        nightshift_domain::plan_edit::Refused::Invalid(said) => said,
        nightshift_domain::plan_edit::Refused::NoItem => "the plan has no such item".to_owned(),
    }
}

/// The plan `text` with the skills and the review its profile holds, and with `asked` skills after
/// those. A skill already on the plan stays once. A `Review:` line already there stays.
///
/// # Errors
/// The plan's text cannot take the line.
pub(crate) fn with_profile(
    text: &str,
    profile: Option<&nightshift_domain::profile::Profile>,
    asked: &[nightshift_domain::assignment::Switch],
) -> Result<String, String> {
    let existing = nightshift_domain::team::Team::of(text)
        .coordinator
        .map_or_default(|c| c.skills);
    let from_profile = profile.map_or_default(|p| p.skills.clone());
    let skills = nightshift_domain::assignment::once(
        existing
            .into_iter()
            .chain(from_profile)
            .chain(asked.iter().cloned()),
    );
    let mut text = if skills.is_empty() {
        text.to_owned()
    } else {
        nightshift_domain::team::with_skills(text, &skills).map_err(edit_said)?
    };
    if let Some(reviewer) = profile
        .and_then(|p| p.review.as_ref())
        .and_then(|r| r.reviewer.as_deref())
    {
        if nightshift_domain::plan_records::plan("", &text, None)
            .roles
            .review
            .is_none()
        {
            text = nightshift_domain::plan_edit::apply(
                &text,
                &nightshift_domain::plan_edit::Edit::Roles {
                    set: vec![(
                        nightshift_domain::worker_seats::Role::Review,
                        reviewer.to_owned(),
                    )],
                },
            )
            .map_err(edit_said)?;
        }
    }
    Ok(text)
}

/// Gives the plan `key` the profile `profile`, or with `None` takes its own away so the project's
/// answers again. The entries it already took stay: its text was made from them. A profile chosen
/// puts its skills on the Coordinator's line by [`with_profile`]; skills the plan already names
/// stay, one switched off by hand stays off, and choosing another profile does not take skills off.
///
/// # Errors
/// The profile is not in the catalog, or the plan's rules file or list cannot be read or written.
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
    write_rules(&file, &rules).map_err(|e| format!("{} was not written: {e}", file.display()))?;
    let folder = file
        .parent()
        .ok_or("this layout keeps no rules beside a plan")?;
    crate::rules::profile::keep_choice(site, folder, profile)?;
    if profile.is_some() {
        take_profile_skills(site, key)?;
    }
    Ok(())
}

/// The plan `key` with the skills and the review its profile in force holds, when it has one.
///
/// # Errors
/// The plan is not there, its profile cannot be read, or its list cannot be read or written.
fn take_profile_skills(site: &Site, key: &str) -> Result<(), String> {
    let plan = crate::planning::plans::named(site, key)?;
    let profile = crate::rules::profile::in_force(site, Some(&plan.key))?;
    let Some((_, profile)) = profile else {
        return Ok(());
    };
    let list = plan.list(site);
    let _held = site
        .hold(crate::system::lock::SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    put_profile_skills(&list, &profile)
}

/// The skills and the review `profile` holds on the list `list`, as [`with_profile`] puts them. The
/// caller holds the site's lock.
///
/// # Errors
/// The list cannot be read or written.
pub(crate) fn put_profile_skills(
    list: &Path,
    profile: &nightshift_domain::profile::Profile,
) -> Result<(), String> {
    let text = crate::shift::punch_file::read(list)
        .map_err(|e| format!("{} could not be read: {e}", list.display()))?;
    let next = with_profile(&text, Some(profile), &[])?;
    if next == text {
        return Ok(());
    }
    crate::shift::punch_file::change(list, &text, &next)
        .map_err(|e| format!("{} was not written: {e}", list.display()))
}

/// The profile the plan `key` chose for itself; `None` when it follows the project's.
#[must_use]
pub fn profile(site: &Site, key: &str) -> Option<String> {
    let (_, rules) = plan_rules(site, key).ok()?;
    crate::rules::profile::named_in(&rules)
}

/// The names of the plan parts that differ from what the last copy of the profile brought:
/// `gates`, `skills` and `planContract`.
#[must_use]
pub fn parts_kept(site: &Site, key: &str, last_copied: &str) -> Vec<String> {
    let Ok(plan) = crate::planning::plans::named(site, key) else {
        return Vec::new();
    };
    let Ok(text) = crate::shift::punch_file::read(&plan.list(site)) else {
        return Vec::new();
    };
    let last = nightshift_domain::profile::read(last_copied);
    let mut kept = Vec::new();
    if !gates::same_block(&text, &brought_gates(site, &last, &text)) {
        kept.push("gates".to_owned());
    }
    let skills = Team::of(&text).coordinator.map_or_default(|c| c.skills);
    if skills != last.skills {
        kept.push("skills".to_owned());
    }
    if let Ok((_, brought)) = contract(site, last.pick(catalog::PLAN_CONTRACTS)) {
        if contract_differs(&text, &brought) {
            kept.push("planContract".to_owned());
        }
    }
    kept
}

/// Brings the profile in force's gates, skills and contract into the plan `key`, for each part
/// `kept` does not name. The same functions that wrote them when the plan was made.
///
/// # Errors
/// The plan, its profile, its list or its rules cannot be read or written.
pub fn bring_profile_parts(
    site: &Site,
    key: &str,
    last_copied: &str,
    kept: &[String],
) -> Result<(), String> {
    let last = nightshift_domain::profile::read(last_copied);
    if !kept.iter().any(|name| name == "gates") {
        bring_gates(site, key, &last)?;
    }
    if !kept.iter().any(|name| name == "skills") {
        bring_skills(site, key)?;
    }
    if !kept.iter().any(|name| name == "planContract") {
        bring_contract(site, key, &last)?;
    }
    bring_evidence_check(site, key, &last)
}

/// Brings the evidence check of the profile in force into the plan `key`, when the plan still has
/// the one `last` put there.
fn bring_evidence_check(
    site: &Site,
    key: &str,
    last: &nightshift_domain::profile::Profile,
) -> Result<(), String> {
    let (_, rules) = plan_rules(site, key)?;
    if evidence_check(&rules) != last.evidence_check() {
        return Ok(());
    }
    let now = crate::rules::profile::in_force(site, Some(key))?;
    let check = now
        .as_ref()
        .and_then(|(_, profile)| profile.evidence_check());
    if check == last.evidence_check() {
        return Ok(());
    }
    set_evidence_check(site, key, check)
}

fn brought_gates(site: &Site, profile: &nightshift_domain::profile::Profile, text: &str) -> String {
    crate::rules::profile::with_gates(site, Some(profile), &cleared_gates(text))
}

fn cleared_gates(text: &str) -> String {
    let block = punch::gates_block(text);
    if block.is_empty() {
        return text.to_owned();
    }
    let none = format!("## Gates\n\n{NO_GATES}\n");
    text.replacen(&block, &none, 1)
}

fn bring_gates(
    site: &Site,
    key: &str,
    last: &nightshift_domain::profile::Profile,
) -> Result<(), String> {
    let plan = crate::planning::plans::named(site, key)?;
    let file = plan.list(site);
    let _held = site
        .hold(crate::system::lock::SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    let text = crate::shift::punch_file::read(&file)
        .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
    if !gates::same_block(&text, &brought_gates(site, last, &text)) {
        return Ok(());
    }
    let cleared = cleared_gates(&text);
    let profile = crate::rules::profile::in_force(site, Some(&plan.key))?;
    let Some((_, profile)) = profile else {
        return Ok(());
    };
    let next = crate::rules::profile::with_gates(site, Some(&profile), &cleared);
    if next == text {
        return Ok(());
    }
    crate::shift::punch_file::change(&file, &text, &next)
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}

fn bring_skills(site: &Site, key: &str) -> Result<(), String> {
    let plan = crate::planning::plans::named(site, key)?;
    let profile = crate::rules::profile::in_force(site, Some(&plan.key))?;
    let Some((_, profile)) = profile else {
        return Ok(());
    };
    let list = plan.list(site);
    let _held = site
        .hold(crate::system::lock::SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    let text = crate::shift::punch_file::read(&list)
        .map_err(|e| format!("{} could not be read: {e}", list.display()))?;
    let current = Team::of(&text).coordinator.map_or_default(|c| c.skills);
    if current == profile.skills {
        return Ok(());
    }
    let next = nightshift_domain::team::with_skills(&text, &profile.skills).map_err(edit_said)?;
    if next == text {
        return Ok(());
    }
    crate::shift::punch_file::change(&list, &text, &next)
        .map_err(|e| format!("{} was not written: {e}", list.display()))
}

fn bring_contract(
    site: &Site,
    key: &str,
    last: &nightshift_domain::profile::Profile,
) -> Result<(), String> {
    let plan = crate::planning::plans::named(site, key)?;
    let file = plan.list(site);
    let _held = site
        .hold(crate::system::lock::SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    let text = crate::shift::punch_file::read(&file)
        .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
    let (_, brought) = contract(site, last.pick(catalog::PLAN_CONTRACTS))?;
    if contract_differs(&text, &brought) {
        return Ok(());
    }
    let profile = crate::rules::profile::in_force(site, Some(&plan.key))?;
    let asked = profile
        .as_ref()
        .and_then(|(_, p)| p.pick(catalog::PLAN_CONTRACTS));
    let (picked, next_contract) = contract(site, asked)?;
    let next = replaced_contract(&text, &next_contract);
    if next != text {
        crate::shift::punch_file::change(&file, &text, &next)
            .map_err(|e| format!("{} was not written: {e}", file.display()))?;
    }
    record_picks(site, key, Some(&picked), None, None)
}

fn contract_differs(plan: &str, brought: &str) -> bool {
    let wanted = catalog_sections(brought);
    let held = catalog_sections(plan);
    if wanted != held {
        return true;
    }
    wanted
        .iter()
        .any(|name| plan_edit::section_text(plan, name) != plan_edit::section_text(brought, name))
}

fn catalog_sections(text: &str) -> Vec<String> {
    plan_edit::section_names(text)
        .into_iter()
        .filter(|name| {
            !name.eq_ignore_ascii_case(nightshift_domain::shift_choices::HEADING)
                && !name.eq_ignore_ascii_case(plan_edit::GATES)
                && !name.eq_ignore_ascii_case("Run")
        })
        .collect()
}

fn replaced_contract(plan: &str, contract: &str) -> String {
    let title = plan.lines().next().unwrap_or_default();
    let opening = plan_edit::opening_text(plan);
    let shift = plan_edit::section_text(plan, nightshift_domain::shift_choices::HEADING);
    let gates = punch::gates_block(plan);
    let items = plan
        .find("\n## Items")
        .map_or("## Items\n", |at| &plan[at + 1..]);
    let mut head = format!("{title}\n");
    if !opening.is_empty() {
        head.push('\n');
        head.push_str(&opening);
        head.push('\n');
    }
    let mut next = plan::with_contract(&head, contract);
    if let Some(shift) = shift {
        next.push_str("\n## ");
        next.push_str(nightshift_domain::shift_choices::HEADING);
        next.push_str("\n\n");
        next.push_str(shift.trim());
        next.push('\n');
    }
    if !gates.is_empty() {
        next.push('\n');
        next.push_str(&gates);
    }
    next.push('\n');
    next.push_str(items);
    if !next.ends_with('\n') {
        next.push('\n');
    }
    next
}

/// The plan `key` with the checks its profile in force picks, when the plan has none of its own.
///
/// # Errors
/// The plan is not there, its profile cannot be read, or its list cannot be read or written.
pub fn take_profile_gates(site: &Site, key: &str) -> Result<(), String> {
    let plan = crate::planning::plans::named(site, key)?;
    let profile = crate::rules::profile::in_force(site, Some(&plan.key))?;
    let Some((_, profile)) = profile else {
        return Ok(());
    };
    let list = plan.list(site);
    let _held = site
        .hold(crate::system::lock::SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    let text = crate::shift::punch_file::read(&list)
        .map_err(|e| format!("{} could not be read: {e}", list.display()))?;
    let next = crate::rules::profile::with_gates(site, Some(&profile), &text);
    if next == text {
        return Ok(());
    }
    crate::shift::punch_file::change(&list, &text, &next)
        .map_err(|e| format!("{} was not written: {e}", list.display()))
}

/// The rule that says how a missing evidence file is checked, which a profile can hold.
pub const EVIDENCE_CHECK: &str = "receipts.evidence.check";
/// The blocks [`EVIDENCE_CHECK`] is in, and its own key.
const EVIDENCE_CHECK_AT: ([&str; 2], &str) = (["receipts", "evidence"], "check");

/// The evidence check a plan's or a shift's own `rules` say; `None` when they say none.
#[must_use]
pub fn evidence_check(rules: &Map<String, Value>) -> Option<&str> {
    let ([receipts, evidence], check) = EVIDENCE_CHECK_AT;
    rules.get(receipts)?.get(evidence)?.get(check)?.as_str()
}

/// Gives the plan `key` the evidence check `check` (`off`, `report` or `block`) when its own rules
/// do not already say. A check already there stays.
///
/// # Errors
/// The plan's rules file cannot be read or written.
pub fn record_evidence_check(site: &Site, key: &str, check: &str) -> Result<(), String> {
    let (_, rules) = plan_rules(site, key)?;
    if evidence_check(&rules).is_some() {
        return Ok(());
    }
    set_evidence_check(site, key, Some(check))
}

/// Writes `check` as the evidence check of the plan `key`, or with `None` takes it off.
fn set_evidence_check(site: &Site, key: &str, check: Option<&str>) -> Result<(), String> {
    let (file, mut rules) = plan_rules(site, key)?;
    let (blocks, name) = EVIDENCE_CHECK_AT;
    let mut at = &mut rules;
    for block in blocks {
        at = at
            .entry(block)
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| format!("{block} in {} is not a JSON object", file.display()))?;
    }
    match check {
        Some(check) => at.insert(name.to_owned(), Value::String(check.to_owned())),
        None => at.remove(name),
    };
    write_rules(&file, &rules).map_err(|e| format!("{} was not written: {e}", file.display()))
}
