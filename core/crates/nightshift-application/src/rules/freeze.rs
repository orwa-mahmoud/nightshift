//! The settings a shift copied when it started. Guards and the settings view read this copy; a
//! later change to the profile, the project or the settings for all projects does not replace it,
//! except a new ban, which is written here the first time it is seen.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::json;
use nightshift_domain::rule_schema;
use nightshift_domain::rules::{overlay, scan};
use nightshift_domain::settings_freeze::{
    self, bans_of, document_of, tighten, BansFromProject, Freeze, FrozenSetting, Pick, ProjectBans,
    BUILT_IN, KEPT, PROFILE, PROJECT,
};
use serde_json::{Map, Value};

use crate::filing::filed_shift;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::decisions::ParkNotice;
use crate::rules::catalog;
use crate::rules::profile;
use crate::rules::rule_change::{self, Scope};
use crate::rules::rules_loader::{self, Strictness};
use crate::rules::settings_view::{self, Choosing, Place, Source};
use crate::shift::shifts;
use crate::system::lock::LONG_WAIT;
use crate::system::write;

/// The layout key of the freeze file.
pub const KEY: &str = "settings-in-force";
const RECEIPT: &str = "settings-in-force-receipt";
const REPORT: &str = "settings-in-force-report";
const RECEIPTS: &str = "receipts";
const MORNING: &str = "morning-reports";

/// The freeze of the shift of `site`, when it holds one. A new project ban is written in the
/// first time it is seen.
#[must_use]
pub fn read(site: &Site) -> Option<Freeze> {
    let stored = stored(site)?;
    Some(tighten_now(site, stored, true))
}

/// The freeze in the folder of a shift that is done, when it holds one.
#[must_use]
pub fn read_in(site: &Site, dir: &Path) -> Option<Freeze> {
    read_file(&filed_shift::in_folder(site.table(), dir, KEY)?)
}

/// Whether the shift of `site` holds a freeze.
#[must_use]
pub fn held(site: &Site) -> bool {
    path(site).is_some_and(|file| is_plain_file(&file))
}

/// Copy every setting in force into the shift. Written once, on the first start, after the
/// policy snapshot is there. A start that goes on with a shift keeps the freeze it already has, with
/// the member settings this start names laid over it, and writes none for a shift that started before
/// this version.
///
/// # Errors
/// The rules, the profile or the freeze file cannot be read or written.
pub fn write_at_start(site: &Site) -> Result<(), String> {
    if held(site) {
        return take_member(site);
    }
    let Some(name) = site.selected_shift() else {
        return Ok(());
    };
    if shifts::goes_on(site, &name) {
        return Ok(());
    }
    let freeze = capture(site)?;
    write_freeze(site, &freeze)?;
    write_picks(site, &freeze)
}

/// Keep the member settings the shift selects now with the settings it holds.
fn take_member(site: &Site) -> Result<(), String> {
    let _held = hold(site)?;
    let Some(stored) = stored_unlocked(site) else {
        return Err("the settings this shift started with cannot be read".to_owned());
    };
    let next = with_member(site, stored.clone())?;
    if next == stored {
        return Ok(());
    }
    write_freeze_held(site, &next)?;
    write_picks(site, &next)
}

/// `freeze` with the member settings the shift selects now in place of those it held.
fn with_member(site: &Site, freeze: Freeze) -> Result<Freeze, String> {
    let member = rules_loader::member_name(site);
    if member == freeze.member {
        return Ok(freeze);
    }
    let before = freeze.clone();
    let mut next = freeze;
    next.member = member;
    next.member_rules = member_rules(site)?;
    lay_member(&mut next);
    let project = &next.project_rules;
    let key = next.profile_key.clone();
    for setting in next
        .settings
        .iter_mut()
        .filter(|s| s.source != settings_freeze::OWN)
    {
        if let Some(value) = value_in(&next.member_rules, &setting.name) {
            answers(setting, value, PROJECT, None);
        } else if value_in(&before.member_rules, &setting.name).is_some() {
            let beneath = value_in(&next.beneath_member, &setting.name);
            let of_profile = beneath != value_in(project, &setting.name);
            match beneath {
                Some(value) if of_profile => answers(setting, value, PROFILE, key.clone()),
                Some(value) => answers(setting, value, PROJECT, None),
                None => built_in(setting),
            }
        }
    }
    keep_bans(&before, &mut next);
    Ok(next)
}

/// What the member settings the shift selects state; empty when it selects none.
fn member_rules(site: &Site) -> Result<Map<String, Value>, String> {
    rules_loader::selected_member(site)?
        .map(|file| rule_change::document(&file))
        .transpose()
        .map(Option::unwrap_or_default)
}

/// Lay the rules of `freeze` again: the project's, `profile` over them, then the member settings.
fn lay_rules(freeze: &mut Freeze, profile: Option<&nightshift_domain::profile::Profile>) {
    let project = rows_of_doc(&freeze.project_rules);
    freeze.beneath_member = profile
        .and_then(|profile| profile::rule_layer(profile, &project))
        .map_or_else(
            || freeze.project_rules.clone(),
            |layer| document_of(&overlay(&layer, &project)),
        );
    lay_member(freeze);
}

/// Lay the member settings of `freeze` over the rules beneath them.
fn lay_member(freeze: &mut Freeze) {
    freeze.rules = document_of(&overlay(
        &rows_of_doc(&freeze.member_rules),
        &rows_of_doc(&freeze.beneath_member),
    ));
}

/// Say `value` for `setting`, and whose it is.
fn answers(setting: &mut FrozenSetting, value: Value, source: &str, from: Option<String>) {
    setting.value = value;
    source.clone_into(&mut setting.source);
    setting.from = from;
}

/// Say for `setting` what Nightshift ships with.
fn built_in(setting: &mut FrozenSetting) {
    if let Some(value) = setting.built_in.clone() {
        answers(setting, value, BUILT_IN, None);
    }
}

/// Lay the shift's profile copy as it now stands over the freeze, keep the shift's own rules and
/// the tightened bans, write under the lock, and answer the names of the settings that changed.
///
/// # Errors
/// The freeze, the profile copy or the lock cannot be taken, or the freeze cannot be written.
pub fn take_profile(site: &Site) -> Result<Vec<String>, String> {
    let _held = hold(site)?;
    let Some(mut freeze) = stored_unlocked(site) else {
        return Err(
            "this shift holds no copy of the settings it started with; apply the profile to a plan that waits, or change the shift's own settings"
                .to_owned(),
        );
    };
    let before = freeze.clone();
    let folder = profile::folder_of(site);
    let held_profile = profile::held(site, folder.as_deref())?;
    if let Some(found) = &held_profile {
        freeze.profile_key = Some(found.key.clone());
        freeze.profile_title = Some(found.title.clone());
        freeze.profile_copy = Some(found.text.clone());
        lay_rules(&mut freeze, Some(&found.profile));
        freeze.picks = picks_now(site, Some(&found.profile));
        refresh_profile_settings(&mut freeze, &found.profile, &found.key);
    } else {
        freeze.profile_key = None;
        freeze.profile_title = None;
        freeze.profile_copy = None;
        lay_rules(&mut freeze, None);
        freeze.picks.clear();
        clear_profile_settings(&mut freeze);
    }
    keep_bans(&before, &mut freeze);
    let changed = changed_names(&before, &freeze);
    write_freeze_held(site, &freeze)?;
    write_picks(site, &freeze)?;
    Ok(changed)
}

/// The rules rows of a frozen shift: the freeze, the shift's own file over it, then any new
/// project ban. `None` when the shift holds no freeze.
///
/// # Errors
/// The freeze or the shift's own rules cannot be read.
pub fn in_force_rows(
    site: &Site,
    strictness: Strictness,
    keep: bool,
) -> Result<Option<Vec<nightshift_domain::rules::Row>>, String> {
    if !held(site) {
        return Ok(None);
    }
    let freeze = if keep {
        read(site)
    } else {
        stored(site).map(|freeze| tighten_now(site, freeze, false))
    };
    let Some(freeze) = freeze else {
        return Err("the settings this shift started with cannot be read".to_owned());
    };
    let mut rows = scan(&rules_text(&freeze.rules))
        .map_err(|e| format!("the settings this shift started with cannot be read: {e}"))?;
    if let Some(own) = rules_loader::shift_file_path(site).filter(|file| is_plain_file(file)) {
        let own_rows =
            rules_loader::ingest(&own).map_err(|reason| format!("{}: {reason}", own.display()))?;
        if strictness == Strictness::Strict {
            if let Some(problem) = rules_loader::pattern_problem(&own_rows) {
                return Err(format!("{}: {problem}", own.display()));
            }
        }
        rows = overlay(&own_rows, &rows);
    }
    Ok(Some(tighten_overlaid(site, &freeze, rows)))
}

/// The overlaid rows with every new project ban added. A permission the shift's own file states
/// stays as that file has it.
fn tighten_overlaid(
    site: &Site,
    freeze: &Freeze,
    rows: Vec<nightshift_domain::rules::Row>,
) -> Vec<nightshift_domain::rules::Row> {
    let Some(project) = live_project_bans(site) else {
        return rows;
    };
    let mut held = freeze.clone();
    held.rules = document_of(&rows);
    if let Some(own) = rules_loader::shift_file_path(site).filter(|file| is_plain_file(file)) {
        if let Ok(doc) = rule_change::document(&own) {
            held.bans_from_project.elevation.retain(|category| {
                let name = format!("elevation.{category}.policy");
                rule_change::schema()
                    .ok()
                    .and_then(|schema| {
                        rule_schema::find(&schema, &name).and_then(|rule| rule.of(&doc))
                    })
                    .is_none()
            });
        }
    }
    let next = tighten(&held, &project);
    scan(&rules_text(&next.rules)).unwrap_or(rows)
}

/// The catalog entry the frozen shift follows for `catalog`: its key and the file that holds the
/// text frozen at start. `None` when the shift holds no freeze or the profile picked none there.
#[must_use]
pub fn frozen_entry(site: &Site, catalog: &str) -> Option<(String, Option<PathBuf>)> {
    let freeze = stored(site)?;
    let pick = freeze.pick(catalog)?;
    let key = if catalog == RECEIPTS { RECEIPT } else { REPORT };
    let file = site.path(key).filter(|path| is_plain_file(path));
    Some((pick.key.clone(), file))
}

/// Whether a project change of `name` to `value` is a ban that tightens what a frozen shift holds.
#[must_use]
pub fn tightens(site: &Site, name: &str, value: Option<&Value>) -> bool {
    let Some(freeze) = stored(site) else {
        return false;
    };
    if KEPT.contains(&name) {
        let now = value.and_then(Value::as_str).unwrap_or_default();
        let held = freeze
            .rules
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default();
        return nightshift_domain::profile::kept_with(name, held, now) != held;
    }
    let Some(category) = name
        .strip_prefix("elevation.")
        .and_then(|rest| rest.strip_suffix(".policy"))
    else {
        return false;
    };
    if !freeze
        .bans_from_project
        .elevation
        .iter()
        .any(|held| held == category)
    {
        return false;
    }
    value.and_then(Value::as_str) == Some(settings_freeze::DENY)
        && freeze.setting(name).and_then(|s| s.value.as_str()) != Some(settings_freeze::DENY)
}

/// Whether `scope` of a project change should bring a frozen shift's policy in step: only a
/// tightening ban does.
#[must_use]
pub fn follows_project(site: &Site, name: &str, value: Option<&Value>) -> bool {
    !held(site) || tightens(site, name, value)
}

fn capture(site: &Site) -> Result<Freeze, String> {
    // Refuses what the strict read refuses, before anything is kept.
    if site.path("rules").is_some_and(|file| file.holds_file()) {
        rules_loader::load_without_own(site, Strictness::Strict, &ParkNotice)?;
    }
    let project_rules = document_of(&rules_loader::project_rows(site)?);
    let name = site
        .selected_shift()
        .ok_or_else(|| "no shift is named to freeze its settings".to_owned())?;
    let view = settings_view::view(site, &Place::Shift(name), Choosing::default())?;
    let folder = profile::folder_of(site);
    let held_profile = profile::held(site, folder.as_deref()).ok().flatten();
    let settings = view
        .rows
        .iter()
        .map(|row| FrozenSetting {
            name: row.leaf.name.clone(),
            value: if row.source == Source::Own {
                row.project
                    .clone()
                    .or_else(|| row.built_in.clone())
                    .unwrap_or(Value::Null)
            } else {
                row.value.clone().unwrap_or(Value::Null)
            },
            source: if row.source == Source::Own {
                follows_source(row)
            } else {
                row.source.key().to_owned()
            },
            from: (row.source == Source::Profile
                || (row.source == Source::Own && row.from.is_some()))
            .then(|| row.from.clone())
            .flatten()
            .or_else(|| {
                (row.source == Source::Profile)
                    .then(|| held_profile.as_ref().map(|p| p.key.clone()))
                    .flatten()
            }),
            built_in: row.built_in.clone(),
        })
        .collect::<Vec<_>>();
    let bans = bans_at_start(&view.rows, &project_rules);
    let picks = picks_now(site, held_profile.as_ref().map(|p| &p.profile));
    let mut freeze = Freeze {
        profile_key: held_profile.as_ref().map(|p| p.key.clone()),
        profile_title: held_profile.as_ref().map(|p| p.title.clone()),
        profile_copy: held_profile.as_ref().map(|p| p.text.clone()),
        rules: Map::new(),
        project_rules,
        beneath_member: Map::new(),
        member: rules_loader::member_name(site),
        member_rules: member_rules(site)?,
        settings,
        bans_from_project: bans,
        picks,
    };
    lay_rules(&mut freeze, held_profile.as_ref().map(|p| &p.profile));
    Ok(freeze)
}

fn follows_source(row: &settings_view::Row) -> String {
    if row.from.is_some() {
        PROFILE.to_owned()
    } else if row.project.is_some() {
        PROJECT.to_owned()
    } else {
        BUILT_IN.to_owned()
    }
}

fn bans_at_start(rows: &[settings_view::Row], project: &Map<String, Value>) -> BansFromProject {
    let project_bans = bans_of(project);
    let elevation = rows
        .iter()
        .filter(|row| {
            row.leaf.name.starts_with("elevation.")
                && row.leaf.name.ends_with(".policy")
                && (row.source == Source::Project || row.source == Source::BuiltIn)
        })
        .filter_map(|row| {
            row.leaf
                .name
                .strip_prefix("elevation.")
                .and_then(|rest| rest.strip_suffix(".policy"))
                .map(str::to_owned)
        })
        .collect();
    BansFromProject {
        forbidden_commands: project_bans.forbidden_commands,
        never_commit_patterns: project_bans.never_commit_patterns,
        protected_dirs: project_bans.protected_dirs,
        elevation,
    }
}

fn picks_now(
    site: &Site,
    profile: Option<&nightshift_domain::profile::Profile>,
) -> Vec<(String, Pick)> {
    let mut picks = Vec::new();
    for catalog_name in [RECEIPTS, MORNING] {
        let Some(key) = profile.and_then(|p| p.pick(catalog_name)) else {
            continue;
        };
        let text = catalog::entry_in_force(site, catalog_name, key)
            .and_then(|file| fs::read_to_string(file).ok())
            .unwrap_or_default();
        picks.push((
            catalog_name.to_owned(),
            Pick {
                key: key.to_owned(),
                text,
            },
        ));
    }
    picks
}

fn refresh_profile_settings(
    freeze: &mut Freeze,
    profile: &nightshift_domain::profile::Profile,
    key: &str,
) {
    let project = freeze.project_rules.clone();
    for setting in following(freeze) {
        match profile::says(profile, &setting.name) {
            Some(profile::Says::Is(word)) => {
                answers(setting, Value::String(word), PROFILE, Some(key.to_owned()));
            }
            Some(profile::Says::Adds(added)) => {
                let own = project
                    .get(&setting.name)
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let next = nightshift_domain::profile::kept_with(&setting.name, own, &added);
                answers(setting, Value::String(next), PROFILE, Some(key.to_owned()));
            }
            None => fall_back(setting, &project),
        }
    }
}

fn clear_profile_settings(freeze: &mut Freeze) {
    let project = freeze.project_rules.clone();
    for setting in following(freeze) {
        fall_back(setting, &project);
    }
}

/// The settings that follow the profile and the project: those neither the shift itself nor the
/// member settings state.
fn following(freeze: &mut Freeze) -> impl Iterator<Item = &mut FrozenSetting> {
    let member = freeze.member_rules.clone();
    freeze
        .settings
        .iter_mut()
        .filter(move |s| s.source != settings_freeze::OWN && value_in(&member, &s.name).is_none())
}

fn fall_back(setting: &mut FrozenSetting, project: &Map<String, Value>) {
    match value_in(project, &setting.name) {
        Some(value) => answers(setting, value, PROJECT, None),
        None => built_in(setting),
    }
}

fn value_in(doc: &Map<String, Value>, name: &str) -> Option<Value> {
    let schema = rule_change::schema().ok()?;
    rule_schema::find(&schema, name)?.of(doc)
}

fn keep_bans(before: &Freeze, freeze: &mut Freeze) {
    let held = bans_of(&before.rules);
    let tightened = tighten(freeze, &held);
    freeze.rules = tightened.rules;
    freeze.settings = tightened.settings;
    freeze.bans_from_project = before.bans_from_project.clone();
}

fn changed_names(before: &Freeze, after: &Freeze) -> Vec<String> {
    after
        .settings
        .iter()
        .filter(|setting| {
            before
                .setting(&setting.name)
                .is_none_or(|was| was.value != setting.value)
        })
        .map(|setting| setting.name.clone())
        .collect()
}

fn tighten_now(site: &Site, stored: Freeze, write: bool) -> Freeze {
    let Some(project) = live_project_bans(site) else {
        return stored;
    };
    let next = tighten(&stored, &project);
    if next == stored {
        return stored;
    }
    if write {
        if let Ok(_held) = hold(site) {
            if let Some(again) = stored_unlocked(site) {
                let next = tighten(&again, &project);
                if next != again {
                    if let Err(why) = write_freeze_held(site, &next) {
                        eprintln!("ns: the new ban holds, and was not kept with the shift's settings: {why}");
                    }
                }
                return next;
            }
        }
    }
    next
}

fn live_project_bans(site: &Site) -> Option<ProjectBans> {
    let file = site.path("rules").filter(|f| f.holds_file())?;
    match rule_change::document(&file) {
        Ok(rules) => {
            rules_loader::reads_again(site, &file);
            Some(bans_of(&rules))
        }
        Err(why) => {
            rules_loader::bans_unread(site, &file, &why);
            None
        }
    }
}

/// The freeze as it stands, with the member settings a start names now.
fn stored(site: &Site) -> Option<Freeze> {
    let stored = stored_unlocked(site)?;
    Some(with_member(site, stored.clone()).unwrap_or_else(|why| {
        eprintln!("ns: the shift keeps the settings it holds: {why}");
        stored
    }))
}

fn stored_unlocked(site: &Site) -> Option<Freeze> {
    path(site).and_then(|file| read_file(&file))
}

fn read_file(file: &Path) -> Option<Freeze> {
    if !is_plain_file(file) {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    settings_freeze::from_text(&text).ok()
}

/// Where the shift keeps its freeze: an agent works by that of the shift it works for.
fn path(site: &Site) -> Option<PathBuf> {
    match site.parent_shift() {
        Some(parent) => site.for_shift(&parent).path(KEY),
        None => site.path(KEY),
    }
}

fn write_freeze(site: &Site, freeze: &Freeze) -> Result<(), String> {
    let _held = hold(site)?;
    write_freeze_held(site, freeze)
}

fn write_freeze_held(site: &Site, freeze: &Freeze) -> Result<(), String> {
    let file = path(site).ok_or_else(|| "this layout keeps no settings in force".to_owned())?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    let text = json::pretty(&settings_freeze::to_value(freeze)) + "\n";
    write::replace(&file, &text).map_err(|e| format!("{} was not written: {e}", file.display()))
}

fn write_picks(site: &Site, freeze: &Freeze) -> Result<(), String> {
    write_pick(site, RECEIPT, freeze.pick(RECEIPTS))?;
    write_pick(site, REPORT, freeze.pick(MORNING))
}

fn write_pick(site: &Site, key: &str, pick: Option<&Pick>) -> Result<(), String> {
    let Some(file) = site.path(key) else {
        return Ok(());
    };
    match pick {
        Some(pick) if !pick.text.is_empty() => {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)
                    .map_err(|e| format!("{} was not made: {e}", dir.display()))?;
            }
            write::replace(&file, &pick.text)
                .map_err(|e| format!("{} was not written: {e}", file.display()))
        }
        _ => {
            if is_plain_file(&file) {
                write::drop_path(&file)
                    .map_err(|e| format!("{} was not removed: {e}", file.display()))?;
            }
            Ok(())
        }
    }
}

fn hold(site: &Site) -> Result<crate::system::lock::PidLock, String> {
    site.hold(LONG_WAIT).ok_or_else(|| {
        "another Nightshift command holds this project's lock; wait a moment, then run this again"
            .to_owned()
    })
}

fn rules_text(rules: &Map<String, Value>) -> String {
    Value::Object(rules.clone()).to_string()
}

fn rows_of_doc(rules: &Map<String, Value>) -> Vec<nightshift_domain::rules::Row> {
    scan(&rules_text(rules)).unwrap_or_default()
}

/// The rule `name` as a frozen shift's own file or the freeze states it.
#[must_use]
pub fn stated(site: &Site, name: &str) -> Option<Value> {
    let freeze = read(site)?;
    if let Some(own) = rules_loader::shift_file_path(site).filter(|file| is_plain_file(file)) {
        if let Ok(doc) = rule_change::document(&own) {
            if let Ok(schema) = rule_change::schema() {
                if let Some(rule) = rule_schema::find(&schema, name) {
                    if let Some(value) = rule.of(&doc) {
                        return Some(value);
                    }
                }
            }
        }
    }
    let schema = rule_change::schema().ok()?;
    let rule = rule_schema::find(&schema, name)?;
    rule.of(&freeze.rules)
}

/// A project-scope change of `name` that a frozen shift does not take, for the note `set-rule`
/// prints.
#[must_use]
pub fn keeps_copy_note(site: &Site, name: &str, value: Option<&Value>) -> Option<String> {
    if !held(site) || tightens(site, name, value) {
        return None;
    }
    Some(format!(
        "the armed shift {} keeps the settings it started with; change them there with --scope shift",
        site.selected_shift().unwrap_or_default()
    ))
}

/// Used so a project-scope follow can skip a frozen shift.
#[must_use]
pub fn skip_follow(site: &Site, scope: Scope, name: &str, value: Option<&Value>) -> bool {
    scope == Scope::Project && held(site) && !tightens(site, name, value)
}
