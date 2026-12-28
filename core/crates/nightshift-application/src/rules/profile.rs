//! Profiles: entries of the `profiles` catalog, each holding the sections its person picked. A project
//! chooses one at `plan.profile` in its rules file, and a plan at the same place in its own rules
//! file, which Start moves into the shift. What the plan's profile leaves out is as the project's
//! profile has it, then as the project's rules do; with none chosen, each catalog's entry at
//! `recommended` is the one in use and the rules alone answer.

use crate::system::fs;
use std::cell::Cell;
use std::path::PathBuf;

use nightshift_domain::profile::{self, Profile};
use nightshift_domain::rules::{scan, Row};
use serde_json::{json, Map, Value};

use crate::project::site::Site;
use crate::rules::catalog;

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
/// neither chooses one. What a plan's leaves out is as the project's has it.
///
/// # Errors
/// The profile chosen is not in the catalog, or a rules file or the profile cannot be read.
pub fn in_force(site: &Site, plan: Option<&str>) -> Result<Option<(String, Profile)>, String> {
    let Some(key) = chosen(site, plan)? else {
        return Ok(None);
    };
    let found = as_chosen(site, &key)?;
    Ok(Some((key, found)))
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
/// is chosen or it cannot be read, which is said on stderr.
#[must_use]
pub fn of_rules_named(site: &Site, chosen: Option<&str>, project: Option<&str>) -> Option<Profile> {
    merged(site, chosen?, project)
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
    let found = merged(site, &key, named(project).as_deref());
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

/// Whether every pattern of the profile in `text` is one the guards take.
///
/// # Errors
/// Which one is not, in words a person reads.
pub fn patterns_work(text: &str) -> Result<(), String> {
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
