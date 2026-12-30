//! Profiles: entries of the `profiles` catalog, each holding the sections its person picked. A project
//! chooses one at `plan.profile` in its rules file, and a plan at the same place in its own rules
//! file, which Start moves into the shift. A plan that names a profile keeps a copy of that entry
//! in `profile.md` beside its rules; changing or deleting the catalog entry later leaves the copy
//! as it is. What the plan's profile leaves out is as the project's profile has it, then as the
//! project's rules do; with none chosen, each catalog's entry at `recommended` is the one in use
//! and the rules alone answer. A plan made before the copy keeps only the name and still reads
//! the catalog.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::cell::Cell;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog as catalog_text;
use nightshift_domain::profile::{self, Profile};
use nightshift_domain::rules::{scan, Row};
use serde_json::{json, Map, Value};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::catalog;
use crate::system::write;

/// The catalog of profiles.
pub const PROFILES: &str = "profiles";
/// The profile Nightshift ships, which picks the shipped entry of each catalog.
pub const RECOMMENDED: &str = "recommended";
/// The rules block and field that name the profile chosen: the project's in its rules file, a
/// plan's in its own.
pub const BLOCK: &str = "plan";
pub const FIELD: &str = "profile";
/// The catalog of the checks a stack runs.
const GATES: &str = "gates";
/// The settings that say when the checks run.
const LEVEL: &str = "shift.verificationProfile";
const EVERY: &str = "shift.verificationEvery";
/// The rule a person sets to choose a project's profile.
pub const RULE: &str = "plan.profile";
/// The file a plan, a shift and the archive keep the copied profile in.
pub const FILE: &str = "profile.md";
/// The catalog text last written into the copy, so a later apply can tell a hand-made fact from a catalog change.
pub const APPLIED: &str = "profile-applied.md";

thread_local! {
    /// Set while a profile is being looked up for the rules, so the rules a catalog lookup reads
    /// on the way are read without one.
    static LOOKING_UP: Cell<bool> = const { Cell::new(false) };
}

/// The profile at `key` and the file it is read from.
///
/// # Errors
/// The catalog holds no profile at `key`, in words that name the ones it holds, or its file
/// cannot be read.
pub fn read(site: &Site, key: &str) -> Result<(PathBuf, Profile), String> {
    let Some(file) = catalog::entry_in_force(site, PROFILES, key) else {
        return Err(catalog::none_named(PROFILES, key, keys(site)));
    };
    let text = fs::read_to_string(&file).map_err(|e| {
        format!(
            "the profile {key} could not be read from {}: {e}",
            file.display()
        )
    })?;
    Ok((file, profile::read(&text)))
}

/// Where `folder` keeps the copied profile.
#[must_use]
pub fn copy_file(folder: &Path) -> PathBuf {
    folder.join(FILE)
}

/// Where `folder` keeps the catalog text last written into the copy.
#[must_use]
pub fn applied_file(folder: &Path) -> PathBuf {
    folder.join(APPLIED)
}

/// The catalog text last written into the copy, when that file is there.
///
/// # Errors
/// The file is there and cannot be read.
pub fn read_applied(folder: &Path) -> Result<Option<String>, String> {
    let file = applied_file(folder);
    if !is_plain_file(&file) {
        return Ok(None);
    }
    fs::read_to_string(&file)
        .map(Some)
        .map_err(|e| format!("{} could not be read: {e}", file.display()))
}

/// The catalog text last written into `folder`'s copy. A plan made before that file was kept
/// answers with the copy itself.
///
/// # Errors
/// As [`read_applied`] or [`read_copy`].
pub fn last_copied(folder: &Path) -> Result<Option<String>, String> {
    if let Some(text) = read_applied(folder)? {
        return Ok(Some(text));
    }
    Ok(read_copy(folder)?.map(|(text, _)| text))
}

fn write_applied(folder: &Path, text: &str) -> Result<(), String> {
    let to = applied_file(folder);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    write::replace(&to, text).map_err(|e| format!("{} was not written: {e}", to.display()))
}

fn drop_applied(folder: &Path) -> Result<(), String> {
    let file = applied_file(folder);
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{} was not removed: {e}", file.display())),
    }
}

/// The copied profile in `folder`, when the file is there.
///
/// # Errors
/// The file is there and cannot be read.
pub fn read_copy(folder: &Path) -> Result<Option<(String, Profile)>, String> {
    let file = copy_file(folder);
    if !is_plain_file(&file) {
        return Ok(None);
    }
    let text = fs::read_to_string(&file).map_err(|e| {
        format!(
            "the copied profile could not be read from {}: {e}",
            file.display()
        )
    })?;
    Ok(Some((text.clone(), profile::read(&text))))
}

/// Writes the catalog entry `key` into `folder` as the plan's copy, unmerged.
///
/// # Errors
/// The catalog holds no such profile, its file cannot be read, or the copy cannot be written.
pub fn write_copy(site: &Site, folder: &Path, key: &str) -> Result<(), String> {
    let (file, _) = read(site, key)?;
    let text = fs::read_to_string(&file).map_err(|e| {
        format!(
            "the profile {key} could not be read from {}: {e}",
            file.display()
        )
    })?;
    let to = copy_file(folder);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    write::replace(&to, &text).map_err(|e| format!("{} was not written: {e}", to.display()))?;
    write_applied(folder, &text)
}

/// Takes the copied profile out of `folder`, when it is there.
///
/// # Errors
/// The file is there and cannot be removed.
pub fn drop_copy(folder: &Path) -> Result<(), String> {
    let file = copy_file(folder);
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{} was not removed: {e}", file.display())),
    }?;
    drop_applied(folder)
}

/// The plan's own profile as its folder holds it, so a start that names none can put it back.
#[derive(Debug, Clone)]
pub struct OwnHeld {
    rules: Map<String, Value>,
    copy: Option<String>,
    applied: Option<String>,
}

/// Takes the plan's own profile off `folder`: the name in its rules and the copy beside them.
/// `None` when the folder holds neither. What the owner set on the plan itself stays.
///
/// # Errors
/// The rules or the copy cannot be read or written.
pub fn take_own_off(folder: &Path) -> Result<Option<OwnHeld>, String> {
    let rules_file = folder.join("rules.json");
    let rules = crate::planning::plan_choice::read_rules(&rules_file)?;
    let copy = read_copy(folder)?.map(|(text, _)| text);
    let applied = read_applied(folder)?;
    if named_in(&rules).is_none() && copy.is_none() {
        return Ok(None);
    }
    let held = OwnHeld {
        rules: rules.clone(),
        copy,
        applied,
    };
    let mut next = rules;
    if let Some(block) = next.get_mut(BLOCK).and_then(Value::as_object_mut) {
        block.remove(FIELD);
        if block.is_empty() {
            next.remove(BLOCK);
        }
    }
    crate::planning::plan_choice::write_rules(&rules_file, &next)
        .map_err(|e| format!("{} was not written: {e}", rules_file.display()))?;
    drop_copy(folder)?;
    Ok(Some(held))
}

/// Puts back the profile [`take_own_off`] took, when the folder is still there.
///
/// # Errors
/// The rules or the copy cannot be written.
pub fn put_own_back(folder: &Path, held: &OwnHeld) -> Result<(), String> {
    if !folder.holds_folder() {
        return Ok(());
    }
    let rules_file = folder.join("rules.json");
    crate::planning::plan_choice::write_rules(&rules_file, &held.rules)
        .map_err(|e| format!("{} was not written: {e}", rules_file.display()))?;
    if let Some(text) = &held.copy {
        write::replace(&copy_file(folder), text)
            .map_err(|e| format!("{} was not written: {e}", copy_file(folder).display()))?;
    }
    if let Some(text) = &held.applied {
        write_applied(folder, text)?;
    }
    Ok(())
}

/// Copies `profile.md` from `from` to `to` when the source has one.
///
/// # Errors
/// The copy cannot be written.
pub fn copy_between(from: &Path, to: &Path) -> Result<(), String> {
    let src = copy_file(from);
    if !is_plain_file(&src) {
        return Ok(());
    }
    let dest = copy_file(to);
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    fs::copy(&src, &dest)
        .map(|_| ())
        .map_err(|e| format!("{} was not written: {e}", dest.display()))?;
    let applied = applied_file(from);
    if is_plain_file(&applied) {
        let to_applied = applied_file(to);
        fs::copy(&applied, &to_applied)
            .map(|_| ())
            .map_err(|e| format!("{} was not written: {e}", to_applied.display()))
    } else {
        let text = fs::read_to_string(&dest)
            .map_err(|e| format!("{} could not be read: {e}", dest.display()))?;
        write_applied(to, &text)
    }
}

/// Keeps the copy in `folder` in step with the profile `key`: a fresh copy from the catalog, or
/// none when the plan follows the project's.
///
/// # Errors
/// As [`write_copy`] or [`drop_copy`].
pub fn keep_choice(site: &Site, folder: &Path, key: Option<&str>) -> Result<(), String> {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => write_copy(site, folder, key),
        None => drop_copy(folder),
    }
}

/// The folder of the shift `name`.
#[must_use]
pub fn shift_folder(site: &Site, name: &str) -> Option<PathBuf> {
    let dir = nightshift_domain::layout::shift_dir(site.state(), name)?;
    Some(site.state().root().join(dir))
}

/// The folder whose copy a site reads: the waiting plan, else the selected shift.
#[must_use]
pub fn folder_of(site: &Site) -> Option<PathBuf> {
    if let Some(waiting) = site.waiting_plan() {
        return Some(waiting.to_path_buf());
    }
    let name = site.selected_shift()?;
    shift_folder(site, &name)
}

/// The profile `folder`'s own rules name; `None` when they name none.
pub(crate) fn named_in_folder(folder: &Path) -> Option<String> {
    let rules = folder.join("rules.json");
    crate::planning::plan_choice::read_rules(&rules)
        .ok()
        .and_then(|rules| named_in(&rules))
}

/// The title of the profile `key`: the heading of `text` when given, else the catalog's, else the
/// key.
#[must_use]
pub fn title_of(site: &Site, key: &str, text: Option<&str>) -> String {
    if let Some(text) = text {
        if let Some((title, _)) = catalog_text::heading(text) {
            if !title.is_empty() {
                return title;
            }
        }
    }
    crate::installed::plugin::root()
        .and_then(|root| {
            catalog::index("ns profile", &root, Some(site), PROFILES)
                .into_iter()
                .find(|entry| entry.key == key)
        })
        .map_or_else(|| key.to_owned(), |entry| entry.title)
}

/// `own` over the project's live profile, unless they are the same key.
fn over_project(site: &Site, own: Profile, key: &str, project: Option<&str>) -> Profile {
    let Some(under) = project.filter(|under| *under != key) else {
        return own;
    };
    match read(site, under) {
        Ok((_, project)) => own.over(&project),
        Err(why) => {
            eprintln!("ns: {why}");
            own
        }
    }
}

/// The profile in force in `folder`: the copy when it is there, else the catalog entry the rules
/// name. `None` when neither the folder nor the project chooses one.
///
/// # Errors
/// The copy or the catalog entry cannot be read, or a rules file cannot be read.
pub fn held(site: &Site, folder: Option<&Path>) -> Result<Option<Held>, String> {
    let own = folder.and_then(named_in_folder);
    let key = match &own {
        Some(key) => key.clone(),
        None => match of_project(site) {
            Some(key) => key,
            None => return Ok(None),
        },
    };
    let project = of_rules(site);
    if own.is_some() {
        if let Some(folder) = folder {
            if let Some((text, profile)) = read_copy(folder)? {
                let title = title_of(site, &key, Some(&text));
                let merged = over_project(site, profile, &key, project.as_deref());
                return Ok(Some(Held {
                    key,
                    title,
                    profile: merged,
                    copied: true,
                    text,
                }));
            }
        }
    }
    let (file, profile) = read(site, &key)?;
    let text = fs::read_to_string(&file).unwrap_or_default();
    let title = title_of(site, &key, Some(&text));
    let merged = if own.is_some() {
        over_project(site, profile, &key, project.as_deref())
    } else {
        profile
    };
    Ok(Some(Held {
        key,
        title,
        profile: merged,
        copied: false,
        text,
    }))
}

/// The profile `folder` named for itself: the copy when it holds one, else the catalog entry.
/// `None` when the folder named no profile of its own.
///
/// # Errors
/// As [`held`].
pub fn held_named(site: &Site, folder: &Path) -> Result<Option<Held>, String> {
    if named_in_folder(folder).is_none() {
        return Ok(None);
    }
    held(site, Some(folder))
}

/// The profile a plan, a shift or the archive holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub key: String,
    pub title: String,
    /// The profile as it works: what it leaves out is as the project's has it.
    pub profile: Profile,
    /// True when the folder holds `profile.md`.
    pub copied: bool,
    /// The unmerged text the facts are read from.
    pub text: String,
}

impl Held {
    /// The object the plan page and the shift page read.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "key": self.key,
            "title": self.title,
            "facts": profile::facts(&self.text)
                .into_iter()
                .map(|(name, value)| json!({ "name": name, "value": value }))
                .collect::<Vec<_>>(),
            "copied": self.copied,
        })
    }
}

/// Changes facts of the copy in `folder`. A fact left out of `given` stays. Refused when the
/// folder holds no copy.
///
/// # Errors
/// There is no copy, a line is not one a profile can hold, or the file cannot be written.
pub fn set_held(folder: &Path, given: &[(String, String)]) -> Result<(), String> {
    let file = copy_file(folder);
    let Some((text, _)) = read_copy(folder)? else {
        return Err(
            "this plan keeps no copy of its profile; choose the profile again to keep one, then change it"
                .to_owned(),
        );
    };
    let (title, description) = catalog_text::heading(&text).unwrap_or_default();
    let next = catalog_text::revised(&text, profile::RULE, &title, &description, given);
    let lines = nightshift_domain::catalog::prose_lines(&next);
    if let Some(why) = profile::problems(&lines).into_iter().next() {
        return Err(why);
    }
    patterns_work(&next)?;
    if read_applied(folder)?.is_none() {
        write_applied(folder, &text)?;
    }
    write::replace(&file, &next).map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// The keys of every profile the catalog holds for `site`, in its order.
#[must_use]
pub fn keys(site: &Site) -> Vec<String> {
    crate::installed::plugin::root().map_or_else(Vec::new, |root| {
        catalog::index("ns profile", &root, Some(site), PROFILES)
            .into_iter()
            .map(|e| e.key)
            .collect()
    })
}

/// The profile a rules document chooses, when it names one.
#[must_use]
pub fn named_in(rules: &Map<String, Value>) -> Option<String> {
    rules
        .get(BLOCK)?
        .get(FIELD)?
        .as_str()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
}

/// The profile the project's rules choose, as every shift of the project reads them.
#[must_use]
pub fn of_project(site: &Site) -> Option<String> {
    let v = crate::rules::prefs::pref_read_only(site, BLOCK, FIELD);
    let v = v.trim();
    (!v.is_empty() && v != "null").then(|| v.to_owned())
}

/// The profile chosen for the plan `plan`, else for the project; `None` when neither chooses one.
///
/// # Errors
/// The plan's own rules file cannot be read.
pub fn chosen(site: &Site, plan: Option<&str>) -> Result<Option<String>, String> {
    if let Some(plan) = plan {
        if let Some(file) = crate::planning::plan_choice::rules_file(site, plan) {
            if let Some(key) = named_in(&crate::planning::plan_choice::read_rules(&file)?) {
                return Ok(Some(key));
            }
        }
    }
    Ok(of_project(site))
}

/// The profile `key` as it works in the project whose rules choose the profile `project`: what it
/// leaves out is as that one has it.
///
/// # Errors
/// As [`read`], of `key`. The project's own that cannot be read is said on stderr and adds nothing.
fn merged(site: &Site, key: &str, project: Option<&str>) -> Result<Profile, String> {
    let (_, own) = read(site, key)?;
    let Some(under) = project.filter(|under| *under != key) else {
        return Ok(own);
    };
    match read(site, under) {
        Ok((_, project)) => Ok(own.over(&project)),
        Err(why) => {
            eprintln!("ns: {why}");
            Ok(own)
        }
    }
}

/// The profile the project's own rules choose, whatever a shift of it chose for itself.
fn of_rules(site: &Site) -> Option<String> {
    named_in(&crate::rules::settings_view::project_rules(site).ok()?)
}

/// The profile `key` as a plan that chooses it works: what it leaves out is as the project's profile
/// has it.
///
/// # Errors
/// As [`read`].
pub fn as_chosen(site: &Site, key: &str) -> Result<Profile, String> {
    merged(site, key, of_rules(site).as_deref())
}

/// The profile in force for the plan `plan`, else for the project, with its key; `None` when
/// neither chooses one. What a plan's leaves out is as the project's has it. A plan or a shift
/// that holds a copy reads that copy.
///
/// # Errors
/// The profile chosen is not in the catalog and no copy is held, or a rules file or the profile
/// cannot be read.
pub fn in_force(site: &Site, plan: Option<&str>) -> Result<Option<(String, Profile)>, String> {
    let folder = match plan {
        Some(key) => crate::planning::plans::find(site, key).map(|w| w.dir),
        None => folder_of(site),
    };
    Ok(held(site, folder.as_deref())?.map(|found| (found.key, found.profile)))
}

/// The key the profile in force picks in `catalog`; `None` when no profile is chosen or it picks
/// none there.
///
/// # Errors
/// As [`in_force`].
pub fn pick(site: &Site, plan: Option<&str>, catalog: &str) -> Result<Option<String>, String> {
    Ok(in_force(site, plan)?.and_then(|(_, p)| p.pick(catalog).map(str::to_owned)))
}

/// The key the project's profile picks in `catalog`, read from the effective rules, so a shift at
/// work answers with its own plan's profile first. A profile the catalog does not hold is said on
/// stderr under `prefix`, and answers nothing.
#[must_use]
pub fn project_pick(site: &Site, catalog: &str, prefix: &str) -> Option<String> {
    match pick(site, None, catalog) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{prefix}: {why}");
            None
        }
    }
}

/// The entry the project's profile picks in `catalog`, as [`project_pick`] reads it: its key, and
/// its file, `None` for a key that catalog does not hold.
#[must_use]
pub fn project_entry(
    site: &Site,
    catalog: &str,
    prefix: &str,
) -> Option<(String, Option<PathBuf>)> {
    if let Some(found) = crate::rules::freeze::frozen_entry(site, catalog) {
        return Some(found);
    }
    let key = project_pick(site, catalog, prefix)?;
    let file = catalog::entry_in_force(site, catalog, &key);
    Some((key, file))
}

/// What a profile says of a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// The value it has, whatever the project's rules say.
    Is(String),
    /// What it adds to the project's own value.
    Adds(String),
}

/// What `profile` says of the setting `rule`; `None` when it leaves it to the project's rules.
#[must_use]
pub fn says(profile: &Profile, rule: &str) -> Option<Says> {
    if let Some(added) = profile.keeps(rule) {
        return Some(Says::Adds(added.to_owned()));
    }
    if let Some(checks) = profile.checks {
        let (level, every) = checks.rules();
        match rule {
            LEVEL => return Some(Says::Is(level.to_owned())),
            EVERY => return Some(Says::Is(every)),
            _ => {}
        }
    }
    let category = rule.strip_prefix("elevation.")?.strip_suffix(".policy")?;
    Some(Says::Is(profile.policy(category)?.to_owned()))
}

/// The profile `chosen` over the project's, `project`, both as rules name them; `None` when nothing
/// is chosen or it cannot be read, which is said on stderr. When `folder` holds a copy of `chosen`,
/// that copy is read.
#[must_use]
pub fn of_rules_named(
    site: &Site,
    chosen: Option<&str>,
    project: Option<&str>,
    folder: Option<&Path>,
) -> Option<Profile> {
    let key = chosen?;
    if let Some(folder) = folder {
        if named_in_folder(folder).as_deref() == Some(key) {
            return held(site, Some(folder))
                .map_err(|why| eprintln!("ns: {why}"))
                .ok()
                .flatten()
                .map(|found| found.profile);
        }
    }
    merged(site, key, project)
        .map_err(|why| eprintln!("ns: {why}"))
        .ok()
}

/// The project's profile and what it says of the setting `rule`.
#[must_use]
pub fn of_project_says(site: &Site, rule: &str) -> Option<(String, Says)> {
    let key = of_rules(site)?;
    let (_, profile) = read(site, &key).ok()?;
    let said = says(&profile, rule)?;
    Some((key, said))
}

/// The value the rules document whose rows are `rows` gives the setting `path`.
fn stated(rows: &[Row], path: &[&str]) -> Option<String> {
    let at = |n: usize| path.get(n).copied().unwrap_or_default();
    rows.iter()
        .find(|r| r.p1 == at(0) && r.p2 == at(1) && r.p3 == at(2))
        .map(|r| crate::rules::rules_loader::json_text(&r.value))
        .filter(|v| !v.trim().is_empty())
}

/// The rows the profile `rows` choose adds to `project`, the project's own rules; `None` when the
/// rows choose no profile, it sets no rule, or it cannot be read, which the next read of the profile
/// reports. A lookup that reads the rules on its way reads them without a profile.
#[must_use]
pub fn rule_rows(site: &Site, rows: &[Row], project: &[Row]) -> Option<Vec<Row>> {
    if LOOKING_UP.with(Cell::get) {
        return None;
    }
    let named = |rows: &[Row]| stated(rows, &[BLOCK, FIELD]).map(|k| k.trim().to_owned());
    let key = named(rows)?;
    LOOKING_UP.with(|l| l.set(true));
    let folder = folder_of(site);
    let found = match folder.as_deref() {
        Some(folder) if named_in_folder(folder).as_deref() == Some(key.as_str()) => {
            held(site, Some(folder)).and_then(|found| {
                found
                    .map(|held| held.profile)
                    .ok_or_else(|| format!("the profile {key} is not held"))
            })
        }
        _ => merged(site, &key, named(project).as_deref()),
    };
    LOOKING_UP.with(|l| l.set(false));
    rule_layer(&found.ok()?, project)
}

/// The rules rows `profile` stands for over `project`, the project's own; `None` when it sets none.
#[must_use]
pub fn rule_layer(profile: &Profile, project: &[Row]) -> Option<Vec<Row>> {
    let mut rules = Map::new();
    let policies: Map<String, Value> = profile
        .permissions
        .iter()
        .filter_map(|(category, _)| {
            let policy = profile.policy(category)?;
            Some(((*category).to_owned(), json!({ "policy": policy })))
        })
        .collect();
    if !policies.is_empty() {
        rules.insert("elevation".to_owned(), policies.into());
    }
    if let Some(checks) = profile.checks {
        let (level, every) = checks.rules();
        rules.insert(
            "shift".to_owned(),
            json!({ "verificationProfile": level, "verificationEvery": every }),
        );
    }
    for (rule, added) in &profile.kept {
        let own = stated(project, &[rule]).unwrap_or_default();
        rules.insert(
            (*rule).to_owned(),
            profile::kept_with(rule, &own, added).into(),
        );
    }
    if rules.is_empty() {
        return None;
    }
    scan(&Value::Object(rules).to_string()).ok()
}

/// Whether every line of the profile in `text` is one it can hold, and every pattern is one the
/// guards take.
///
/// # Errors
/// Which line is not, in words a person reads.
pub fn patterns_work(text: &str) -> Result<(), String> {
    let lines = nightshift_domain::catalog::prose_lines(text);
    let new_line = |line: &str| {
        profile::LINES.iter().any(|l| {
            matches!(
                l.sets,
                profile::Sets::Skills
                    | profile::Sets::Brainstorm
                    | profile::Sets::Evidence
                    | profile::Sets::Review
            ) && line.starts_with(l.opens)
        })
    };
    if lines.iter().any(|line| new_line(line)) {
        if let Some(why) = profile::problems(&lines).into_iter().find(|why| {
            [
                "Skills",
                "Brainstorming",
                "Evidence",
                "Review",
                "lists no skills",
            ]
            .iter()
            .any(|name| why.contains(name))
        }) {
            return Err(why);
        }
    }
    rule_layer(&profile::read(text), &[])
        .and_then(|rows| crate::rules::rules_loader::pattern_problem(&rows))
        .map_or(Ok(()), |why| {
            // The person wrote the profile's line, not the rule it stands for.
            let line = profile::LINES.iter().find_map(|line| {
                let rest = why.strip_prefix(line.fact)?;
                Some(format!("{}{rest}", line.opens.trim_end_matches(':')))
            });
            Err(line.unwrap_or(why))
        })
}

/// `text`, a plan of `site`, with the checks `profile` picks where the plan has none; as it is when
/// the profile picks none, or picks an entry the catalog does not hold, which is said on stderr.
#[must_use]
pub fn with_gates(site: &Site, profile: Option<&Profile>, text: &str) -> String {
    let Some(key) = profile.and_then(|p| p.pick(GATES)) else {
        return text.to_owned();
    };
    let entry = catalog::entry_in_force(site, GATES, key)
        .ok_or_else(|| catalog::none_named(GATES, key, []))
        .and_then(|file| {
            fs::read_to_string(&file)
                .map_err(|e| format!("{} could not be read: {e}", file.display()))
        });
    match entry {
        Ok(entry) => {
            nightshift_domain::gates::filled(text, key, &entry).unwrap_or_else(|| text.to_owned())
        }
        Err(why) => {
            eprintln!("ns: the plan took no checks from its profile: {why}");
            text.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use nightshift_domain::rules::{overlay, scan, Row};

    use super::rule_layer;

    fn policy(rows: &[Row], category: &str) -> Option<String> {
        rows.iter()
            .find(|r| r.p1 == "elevation" && r.p2 == category && r.p3 == "policy")
            .map(|r| crate::rules::rules_loader::json_text(&r.value))
    }

    #[test]
    fn a_profile_answers_over_the_project_and_under_the_shift() {
        let profile = nightshift_domain::profile::read(
            "# P\n\nPlan item: a\nPlan contract: a\nReceipt: a\nMorning report: a\nSudo: deny\nDaemons: project\n",
        );
        let project = scan(
            r#"{"elevation": {"sudo": {"policy": "allow", "pattern": "sudo"}, "daemons": {"policy": "deny"}}}"#,
        )
        .expect("rules");
        let layer = rule_layer(&profile, &project).expect("it sets sudo");
        let with = overlay(&layer, &project);
        assert_eq!(policy(&with, "sudo").as_deref(), Some("deny"));
        assert_eq!(
            policy(&with, "daemons").as_deref(),
            Some("deny"),
            "project leaves the rules' own"
        );
        assert!(
            with.iter().any(|r| r.p2 == "sudo" && r.p3 == "pattern"),
            "the rules' pattern stays"
        );
        let shift = scan(r#"{"elevation": {"sudo": {"policy": "allow"}}}"#).expect("rules");
        assert_eq!(
            policy(&overlay(&shift, &with), "sudo").as_deref(),
            Some("allow")
        );
    }

    #[test]
    fn a_profile_that_leaves_every_permission_to_the_project_adds_nothing() {
        let profile = nightshift_domain::profile::read("# P\n\nSudo: project\n");
        assert_eq!(rule_layer(&profile, &[]), None);
    }

    #[test]
    fn what_a_profile_keeps_from_the_agent_joins_what_the_project_keeps() {
        let profile = nightshift_domain::profile::read(
            "# P\n\nChecks run: once, at the end\nCommands it may not run: `git push`\nFolders Git never touches: `.env`\n",
        );
        let project = scan(
            r#"{"forbiddenCommands": "rm -rf", "shift": {"verificationProfile": "custom", "verificationEvery": "3 items"}}"#,
        )
        .expect("rules");
        let with = overlay(&rule_layer(&profile, &project).expect("rows"), &project);
        let said = |path: &[&str]| super::stated(&with, path);
        assert_eq!(
            said(&["forbiddenCommands"]).as_deref(),
            Some("rm -rf|git push")
        );
        assert_eq!(said(&["protectedDirs"]).as_deref(), Some(".env"));
        assert_eq!(
            said(&["shift", "verificationProfile"]).as_deref(),
            Some("balanced")
        );
        assert_eq!(said(&["shift", "verificationEvery"]), None);
    }
}
