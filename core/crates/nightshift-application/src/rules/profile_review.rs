//! What a changed profile would do to the plans and shifts already made from it, and applying it
//! where the owner ticks. A waiting plan, a running shift and a paused shift each keep their copy
//! until then. A shift that has ended is never changed. Every target starts unticked.

use crate::system::fs;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout;
use nightshift_domain::profile as profile_text;
use nightshift_domain::punch::shift_name_or;
use nightshift_domain::rule_effect;
use nightshift_domain::rule_schema;
use nightshift_domain::settings_freeze::{self, hand_made};
use serde_json::{json, Value};

use crate::planning::{plan_choice, plans};
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::freeze;
use crate::rules::profile;
use crate::rules::rule_change;
use crate::rules::settings_view;
use crate::shift::punch_file;
use crate::shift::shift_history;
use crate::shift::shift_log;
use crate::shift::shifts;

/// How many plans and shifts still hold the copy from before the catalog entry changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsesOld {
    pub plans: usize,
    pub running_shifts: usize,
    pub paused_shifts: usize,
}

impl UsesOld {
    /// Whether anything still holds the old copy.
    #[must_use]
    pub fn any(&self) -> bool {
        self.plans + self.running_shifts + self.paused_shifts > 0
    }

    /// The one line printed after a profile is saved, when anything still holds the old copy.
    #[must_use]
    pub fn line(&self) -> Option<String> {
        if !self.any() {
            return None;
        }
        let mut parts = Vec::new();
        if self.plans > 0 {
            parts.push(count_word(self.plans, "plan", "plans"));
        }
        if self.running_shifts > 0 {
            parts.push(count_word(
                self.running_shifts,
                "running shift",
                "running shifts",
            ));
        }
        if self.paused_shifts > 0 {
            parts.push(count_word(
                self.paused_shifts,
                "paused shift",
                "paused shifts",
            ));
        }
        let uses = if self.plans + self.running_shifts + self.paused_shifts == 1 {
            "uses"
        } else {
            "use"
        };
        Some(format!("{} {uses} the old version", join_and(&parts)))
    }

    /// The counts as the app reads them.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "plans": self.plans,
            "runningShifts": self.running_shifts,
            "pausedShifts": self.paused_shifts,
        })
    }
}

/// One change Review shows: the name, the value now, and the value after apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRow {
    pub name: String,
    pub now: String,
    pub after: String,
}

/// Whether the target is a waiting plan, a running shift or a paused shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plan,
    Running,
    Paused,
}

impl Kind {
    /// The word the contract uses.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Running => "running",
            Self::Paused => "paused",
        }
    }

    /// The kind `word` names. `shift` matches a running or a paused shift.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "plan" => Some(Self::Plan),
            "running" | "shift" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            _ => None,
        }
    }
}

impl ChangeRow {
    /// The change as a person reads it: `Checks run: never → once, at the end`.
    fn said(&self) -> String {
        format!("{}: {} → {}", self.name, self.now, self.after)
    }
}

/// One plan or shift Review lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub project_id: String,
    pub project: PathBuf,
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub changes: Vec<ChangeRow>,
    pub kept: Vec<String>,
}

/// What Review shows for one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub profile: String,
    pub targets: Vec<Target>,
}

impl Review {
    /// The review as the app and `--json` read it. Every target is unticked.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "profile": self.profile,
            "targets": self.targets.iter().map(Target::json).collect::<Vec<_>>(),
        })
    }
}

impl Target {
    fn json(&self) -> Value {
        json!({
            "projectId": self.project_id,
            "kind": self.kind.word(),
            "id": self.id,
            "title": self.title,
            "changes": self.changes.iter().map(|c| json!({
                "name": c.name,
                "now": c.now,
                "after": c.after,
            })).collect::<Vec<_>>(),
            "kept": self.kept,
            "ticked": false,
        })
    }
}

/// One target the owner ticked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    pub project: Option<PathBuf>,
    pub kind: Kind,
    pub id: String,
}

/// The projects a review reads: every listed project when `person`, else `project` alone.
///
/// # Errors
/// The project list or a project cannot be read.
pub fn sites(project: Option<&Path>, person: bool) -> Result<Vec<Site>, String> {
    if person {
        let mut out = Vec::new();
        for path in crate::project::projects::paths()? {
            let Ok(workspace) = workspace_root(Path::new(&path)) else {
                continue;
            };
            if let Ok(site) = Site::open(&workspace, None) {
                out.push(site);
            }
        }
        return Ok(out);
    }
    let project = project.ok_or_else(|| "name the project with --project".to_owned())?;
    let workspace = workspace_root(project).map_err(|e| e.to_string())?;
    Ok(vec![
        Site::open(&workspace, None).map_err(|e| e.to_string())?
    ])
}

/// How many plans and shifts still hold the copy from before `key` changed.
///
/// # Errors
/// A project or a copy cannot be read.
pub fn uses_old(key: &str, project: Option<&Path>, person: bool) -> Result<UsesOld, String> {
    let mut out = UsesOld::default();
    for site in sites(project, person)? {
        // A profile that is gone, or cannot be read, has nothing newer to bring.
        let Ok(catalog) = catalog_text(&site, key) else {
            continue;
        };
        for target in targets_of(&site, key, &catalog)? {
            if !holds_old(&site, &target, &catalog) {
                continue;
            }
            match target.kind {
                Kind::Plan => out.plans += 1,
                Kind::Running => out.running_shifts += 1,
                Kind::Paused => out.paused_shifts += 1,
            }
        }
    }
    Ok(out)
}

/// The line to print after a profile is saved, when anything still holds the old copy.
#[must_use]
pub fn uses_old_line(key: &str, project: Option<&Path>, person: bool) -> Option<String> {
    uses_old(key, project, person).ok().and_then(|u| u.line())
}

/// What applying `key` would change in each plan and shift made from it.
///
/// # Errors
/// A project or a copy cannot be read.
pub fn review(key: &str, project: Option<&Path>, person: bool) -> Result<Review, String> {
    let mut targets = Vec::new();
    for site in sites(project, person)? {
        // A profile that is gone, or cannot be read, has nothing newer to bring.
        let Ok(catalog) = catalog_text(&site, key) else {
            continue;
        };
        targets.extend(
            targets_of(&site, key, &catalog)?
                .into_iter()
                .filter(|target| !target.changes.is_empty()),
        );
    }
    Ok(Review {
        profile: key.to_owned(),
        targets,
    })
}

/// Apply `key` to each ticked target. A shift that has ended is refused. What a person changed by
/// hand stays. A running or paused shift with a freeze takes the copy through [`freeze::take_profile`].
///
/// # Errors
/// A target is not one Review lists, a shift has ended, or a file cannot be written.
pub fn apply(
    key: &str,
    ticks: &[Tick],
    project: Option<&Path>,
    person: bool,
) -> Result<Review, String> {
    if ticks.is_empty() {
        return Err("tick a plan or a shift to apply the profile to".to_owned());
    }
    let shown = review(key, project, person)?;
    for tick in ticks {
        let found = shown
            .targets
            .iter()
            .find(|t| matches_tick(t, tick))
            .ok_or_else(|| {
                format!(
                    "{} {} is not a plan or a shift made from the profile {key}",
                    tick.kind.word(),
                    tick.id
                )
            })?;
        apply_one(key, found)?;
    }
    review(key, project, person)
}

/// Whether a ticked target is a running shift, which needs the owner's request.
///
/// # Errors
/// As [`review`].
pub fn running_ticks(
    key: &str,
    ticks: &[Tick],
    project: Option<&Path>,
    person: bool,
) -> Result<Vec<Target>, String> {
    let shown = review(key, project, person)?;
    Ok(shown
        .targets
        .into_iter()
        .filter(|t| t.kind == Kind::Running && ticks.iter().any(|tick| matches_tick(t, tick)))
        .collect())
}

/// Whether the catalog profile has changed since the waiting plan in `folder` last took it.
/// A fact changed by hand does not count: the catalog text last written into the copy is the one
/// compared.
#[must_use]
pub fn profile_changed(site: &Site, folder: &Path) -> bool {
    let Ok(Some(held)) = profile::held_named(site, folder) else {
        return false;
    };
    if !held.copied {
        return false;
    }
    let last = profile::last_copied(folder)
        .ok()
        .flatten()
        .unwrap_or_else(|| held.text.clone());
    // A profile that is gone, or cannot be read, has nothing newer to bring.
    catalog_text(site, &held.key).is_ok_and(|text| last != text)
}

/// The review as a person reads it.
#[must_use]
pub fn spoken(review: &Review) -> String {
    if review.targets.is_empty() {
        return format!(
            "no waiting plan, running shift or paused shift was made from the profile {}\n",
            review.profile
        );
    }
    let mut out = String::new();
    for target in &review.targets {
        let _ = writeln!(
            out,
            "{} {} ({})",
            target.kind.word(),
            target.id,
            target.title
        );
        for change in &target.changes {
            let _ = writeln!(out, "  {}", change.said());
        }
        if !target.kept.is_empty() {
            let _ = writeln!(out, "  kept: {}", target.kept.join(", "));
        }
    }
    out
}

fn apply_one(key: &str, target: &Target) -> Result<(), String> {
    let site = Site::open(&target.project, None).map_err(|e| e.to_string())?;
    match target.kind {
        Kind::Plan => apply_plan(&site, key, &target.id),
        Kind::Running | Kind::Paused => apply_shift(&site, key, target),
    }
}

fn apply_plan(site: &Site, key: &str, plan: &str) -> Result<(), String> {
    let waiting = plans::named(site, plan)?;
    let last = last_copied(&waiting.dir);
    let kept_facts = kept_facts_of(&waiting.dir);
    let kept_parts = plan_choice::parts_kept(site, &waiting.key, &last);
    write_kept_copy(site, &waiting.dir, key, &kept_facts)?;
    if plan_choice::profile(site, &waiting.key).as_deref() != Some(key) {
        plan_choice::choose_profile(site, &waiting.key, Some(key))?;
        write_kept_copy(site, &waiting.dir, key, &kept_facts)?;
    }
    plan_choice::bring_profile_parts(site, &waiting.key, &last, &kept_parts)?;
    Ok(())
}

fn apply_shift(site: &Site, key: &str, target: &Target) -> Result<(), String> {
    let name = target.id.as_str();
    let shift = site.for_shift(name);
    if shift_history::finished(&shift) {
        return Err(format!(
            "the shift {name} has ended; a profile is applied to a waiting plan, a running shift or a paused shift"
        ));
    }
    if !shift.is_live() && !shift_history::paused(&shift) {
        return Err(format!(
            "the shift {name} is neither running nor paused; a profile is applied to a waiting plan, a running shift or a paused shift"
        ));
    }
    let folder = profile::shift_folder(&shift, name)
        .ok_or_else(|| format!("this layout keeps no folder for the shift {name}"))?;
    let kept_facts = kept_facts_of(&folder);
    write_kept_copy(&shift, &folder, key, &kept_facts)?;
    if freeze::held(&shift) {
        freeze::take_profile(&shift)?;
    }
    let changes: Vec<String> = target.changes.iter().map(ChangeRow::said).collect();
    shift_log::note(
        &shift,
        &format!(
            "profile {key} applied at the owner's request: {}",
            changes.join("; ")
        ),
    );
    Ok(())
}

fn write_kept_copy(
    site: &Site,
    folder: &Path,
    key: &str,
    kept: &[(String, String)],
) -> Result<(), String> {
    profile::write_copy(site, folder, key)?;
    if kept.is_empty() {
        return Ok(());
    }
    profile::set_held(folder, kept)
}

/// Facts the copy holds that differ from the catalog text last written into it.
fn kept_facts_of(folder: &Path) -> Vec<(String, String)> {
    let Ok(Some((text, _))) = profile::read_copy(folder) else {
        return Vec::new();
    };
    let current = fact_pairs(&text);
    let held = fact_pairs(&last_copied(folder));
    let names = hand_made(&held, &current);
    current
        .into_iter()
        .filter(|(name, _)| names.iter().any(|kept| kept == name))
        .collect()
}

fn last_copied(folder: &Path) -> String {
    profile::last_copied(folder)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn targets_of(site: &Site, key: &str, catalog: &str) -> Result<Vec<Target>, String> {
    let mut out = Vec::new();
    let project_id = nightshift_domain::project::id(&site.workspace().display().to_string());
    let project = site.workspace().to_path_buf();
    for waiting in plans::waiting(site) {
        if !follows_plan(site, &waiting.dir, key) {
            continue;
        }
        out.push(plan_target(site, &waiting, catalog, &project_id, &project)?);
    }
    for name in shift_names(site) {
        let shift = site.for_shift(&name);
        if shift_history::finished(&shift) {
            continue;
        }
        let kind = if shift.is_live() {
            Kind::Running
        } else if shift_history::paused(&shift) {
            Kind::Paused
        } else {
            continue;
        };
        if !follows_shift(&shift, &name, key) {
            continue;
        }
        out.push(shift_target(
            &shift,
            &name,
            kind,
            catalog,
            &project_id,
            &project,
        )?);
    }
    Ok(out)
}

fn plan_target(
    site: &Site,
    waiting: &plans::Waiting,
    catalog: &str,
    project_id: &str,
    project: &Path,
) -> Result<Target, String> {
    let held = profile::held_named(site, &waiting.dir)?;
    let now_text = held.as_ref().map_or(catalog, |h| h.text.as_str());
    let kept_facts = kept_facts_of(&waiting.dir);
    let mut kept = own_names(&waiting.dir);
    kept.extend(plan_choice::parts_kept(
        site,
        &waiting.key,
        &last_copied(&waiting.dir),
    ));
    kept.extend(kept_facts.iter().map(|(name, _)| name.clone()));
    kept.sort();
    kept.dedup();
    Ok(Target {
        project_id: project_id.to_owned(),
        project: project.to_path_buf(),
        kind: Kind::Plan,
        id: waiting.key.clone(),
        title: waiting.title(site),
        changes: fact_changes(now_text, catalog, &kept_facts),
        kept,
    })
}

fn shift_target(
    site: &Site,
    name: &str,
    kind: Kind,
    catalog: &str,
    project_id: &str,
    project: &Path,
) -> Result<Target, String> {
    let folder = profile::shift_folder(site, name)
        .ok_or_else(|| format!("this layout keeps no folder for the shift {name}"))?;
    let held = profile::held_named(site, &folder)?;
    let frozen = freeze::read(site);
    let now_text = held
        .as_ref()
        .map(|h| h.text.clone())
        .or_else(|| frozen.as_ref().and_then(|f| f.profile_copy.clone()))
        .unwrap_or_else(|| catalog.to_owned());
    let kept_facts = kept_facts_of(&folder);
    let mut kept = own_names(&folder);
    if let Some(freeze) = &frozen {
        for setting in &freeze.settings {
            if setting.source == settings_freeze::OWN && !kept.iter().any(|n| n == &setting.name) {
                kept.push(setting.name.clone());
            }
        }
    }
    kept.extend(kept_facts.iter().map(|(name, _)| name.clone()));
    kept.sort();
    kept.dedup();
    Ok(Target {
        project_id: project_id.to_owned(),
        project: project.to_path_buf(),
        kind,
        id: name.to_owned(),
        title: shift_title(site, name),
        changes: fact_changes(&now_text, catalog, &kept_facts),
        kept,
    })
}

fn shift_title(site: &Site, name: &str) -> String {
    site.path("punch-list")
        .and_then(|path| punch_file::read(&path).ok())
        .map_or_else(|| name.to_owned(), |text| shift_name_or(&text, name))
}

fn fact_changes(now: &str, after: &str, kept: &[(String, String)]) -> Vec<ChangeRow> {
    let now_facts = fact_pairs(now);
    let after_facts = fact_pairs(after);
    let mut names: Vec<String> = now_facts
        .iter()
        .chain(after_facts.iter())
        .map(|(name, _)| name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|name| !kept.iter().any(|(kept_name, _)| kept_name == name))
        .filter_map(|name| {
            let was = value_of(&now_facts, &name);
            let next = value_of(&after_facts, &name);
            (was != next).then_some(ChangeRow {
                name,
                now: was,
                after: next,
            })
        })
        .collect()
}

/// The settings a person gave the plan or shift in `folder`; not one its profile wrote there.
fn own_names(folder: &Path) -> Vec<String> {
    let Ok(rules) = crate::rules::own_rules::read_rules(&folder.join("rules.json")) else {
        return Vec::new();
    };
    let Ok(schema) = rule_change::schema() else {
        return Vec::new();
    };
    let last = profile_text::read(&last_copied(folder));
    let brought = plan_choice::evidence_check(&rules) == last.evidence_check();
    rule_schema::leaves(schema, &settings_view::RECORDS)
        .into_iter()
        .filter(|leaf| leaf.name != profile::RULE)
        .filter(|leaf| leaf.name != plan_choice::EVIDENCE_CHECK || !brought)
        .filter(|leaf| {
            let set = rule_schema::find(schema, &leaf.name).and_then(|rule| rule.of(&rules));
            // A start writes these itself: nobody chose them.
            set.is_some() && set != rule_effect::of_a_plan(&leaf.name)
        })
        .map(|leaf| leaf.name)
        .collect()
}

fn follows_plan(site: &Site, folder: &Path, key: &str) -> bool {
    if profile::held_named(site, folder)
        .ok()
        .flatten()
        .is_some_and(|held| held.key == key)
    {
        return true;
    }
    crate::rules::own_rules::read_rules(&folder.join("rules.json"))
        .ok()
        .and_then(|rules| profile::named_in(&rules))
        .as_deref()
        == Some(key)
}

fn follows_shift(site: &Site, name: &str, key: &str) -> bool {
    if freeze::read(site)
        .and_then(|freeze| freeze.profile_key)
        .as_deref()
        == Some(key)
    {
        return true;
    }
    let Some(folder) = profile::shift_folder(site, name) else {
        return false;
    };
    follows_plan(site, &folder, key)
}

fn holds_old(site: &Site, target: &Target, catalog: &str) -> bool {
    let folder = match target.kind {
        Kind::Plan => plans::find(site, &target.id).map(|w| w.dir),
        Kind::Running | Kind::Paused => profile::shift_folder(site, &target.id),
    };
    let Some(folder) = folder else {
        return false;
    };
    match profile::read_copy(&folder) {
        Ok(Some((text, _))) if text == catalog => false,
        Ok(None) => false,
        Err(_) => true,
        Ok(Some(_)) => match profile::last_copied(&folder) {
            Ok(Some(last)) => last != catalog,
            Ok(None) => false,
            Err(_) => true,
        },
    }
}

fn matches_tick(target: &Target, tick: &Tick) -> bool {
    if target.id != tick.id {
        return false;
    }
    let kind_ok = target.kind == tick.kind
        || (matches!(tick.kind, Kind::Running | Kind::Paused)
            && matches!(target.kind, Kind::Running | Kind::Paused));
    if !kind_ok {
        return false;
    }
    tick.project.as_ref().is_none_or(|project| {
        project == &target.project
            || nightshift_domain::project::id(&project.display().to_string()) == target.project_id
    })
}

fn catalog_text(site: &Site, key: &str) -> Result<String, String> {
    let (file, _) = profile::read(site, key)?;
    fs::read_to_string(&file).map_err(|e| {
        format!(
            "the profile {key} could not be read from {}: {e}",
            file.display()
        )
    })
}

fn fact_pairs(text: &str) -> Vec<(String, String)> {
    profile_text::facts(text)
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn value_of(facts: &[(String, String)], name: &str) -> String {
    facts
        .iter()
        .find(|(held, _)| held == name)
        .map_or_default(|(_, value)| value.clone())
}

fn shift_names(site: &Site) -> Vec<String> {
    if site.keeps_shifts() {
        let mut names = layout::shifts(site.state());
        names.sort();
        names
    } else {
        shifts::names(site)
    }
}

fn count_word(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn join_and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        _ => {
            let (last, rest) = parts.split_last().expect("parts");
            format!("{} and {last}", rest.join(", "))
        }
    }
}
