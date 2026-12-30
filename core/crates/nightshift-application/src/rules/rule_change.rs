//! One rule changed at the owner's request, for one shift or for the whole project, armed shifts
//! included.
//!
//! A shift keeps a rule of its own in the rules file of its folder, which answers before the
//! shared one for that shift and its agents alone. Every guard reads the rules at each call, so a
//! change holds from the next call on. What an armed shift froze into its policy is brought in
//! step in the same change; when that fails, the rules file goes back to what it was.
//!
//! A change that would leave a worker's tool list without a tool it cannot run without, in an armed
//! shift the change reaches too, is refused before anything is written, in words the settings screen
//! says too.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nightshift_domain::layout;
use nightshift_domain::line_ends::without_mark;
use nightshift_domain::owner_request::BUILT_IN;
use nightshift_domain::rule_effect::{self, At};
use nightshift_domain::rule_schema::{self, Rule};
use nightshift_domain::rules::{overlay, scan, Row};
use serde_json::{Map, Value};

use crate::checkout::work_target;
use crate::crew::offered_models::{self, Standing};
use crate::crew::tool_selection::{self, Shortfall};
use crate::planning::plan_choice;
use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::rules::catalog;
use crate::rules::policy_write;
use crate::rules::profile::{self, Says};
use crate::rules::rule_values::{self, built_in};
use crate::rules::rules_loader::{self, load, Rules, Strictness};
use crate::shift::shift_log;
use crate::system::lock::{PidLock, LONG_WAIT};
use crate::system::write;

/// The schema the plugin ships for the rules file.
const SCHEMA: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules.schema.json");
/// Where every rule is listed with what it does.
const ALL_RULES: &str = "all of them are listed in the app, in the project's settings, and in https://github.com/orwa-mahmoud/nightshift/blob/main/docs/knobs.md";
/// The rules a session's own variable answers before the rules file does.
const SESSION_OVERRIDES: [(&str, &str); 5] = [
    ("forbiddenCommands", "NIGHTSHIFT_FORBIDDEN_COMMANDS"),
    ("protectedDirs", "NIGHTSHIFT_PROTECTED_DIRS"),
    ("expectedEmail", "NIGHTSHIFT_EXPECTED_EMAIL"),
    ("neverCommitPatterns", "NIGHTSHIFT_NEVER_COMMIT_PATTERNS"),
    ("toolDeny", "NIGHTSHIFT_TOOL_RULES"),
];

/// Where a change holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The shift of the site and its agents, until it is filed.
    Shift,
    /// The project: every shift that has no value of its own, now and later.
    Project,
}

impl Scope {
    /// The place whose settings a change of this scope is one of.
    fn at(self) -> At {
        match self {
            Self::Shift => At::Shift,
            Self::Project => At::Project,
        }
    }
}

/// A change that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub rule: String,
    /// The values before and after as JSON; `None` where no file states one.
    pub old: Option<Value>,
    pub new: Option<Value>,
    /// The rule already had this value.
    pub same: bool,
    /// What still keeps the change from holding somewhere, one sentence each.
    pub notes: Vec<String>,
}

/// A value as a message and the log name it.
#[must_use]
pub fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| BUILT_IN.to_owned(), Value::to_string)
}

/// The shift an agent of one of its items works for, or the site itself.
#[must_use]
pub fn of_shift(site: &Site) -> Site {
    site.parent_shift()
        .map_or_else(|| site.clone(), |shift| site.for_shift(&shift))
}

/// Every armed shift of the project.
#[must_use]
pub fn live_shifts(site: &Site) -> Vec<Site> {
    if !site.keeps_shifts() {
        return Some(site.clone())
            .filter(Site::is_live)
            .into_iter()
            .collect();
    }
    layout::shifts(site.state())
        .iter()
        .map(|name| site.for_shift(name))
        .filter(|s| s.parent_shift().is_none() && s.is_live())
        .collect()
}

/// What the rules file at `file` holds.
///
/// # Errors
/// It cannot be read, or is no JSON object.
pub fn document(file: &Path) -> Result<Map<String, Value>, String> {
    let text =
        fs::read_to_string(file).map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
    serde_json::from_str(without_mark(&text))
        .map_err(|e| format!("{} cannot be read: {e}", file.display()))
}

/// What the rules in force for `site` state for `rule`, from the narrowest file that states it.
fn stated(site: &Site, rule: &Rule) -> Result<Option<Value>, String> {
    stated_beside(site, rule, None)
}

/// As [`stated`], with the rules file `without` left out.
fn stated_beside(
    site: &Site,
    rule: &Rule,
    without: Option<&Path>,
) -> Result<Option<Value>, String> {
    if without.is_none() {
        if let Some(value) = crate::rules::freeze::stated(site, &rule.name()) {
            return Ok(Some(value));
        }
    }
    let docs = rules_loader::layers(site)?
        .iter()
        .filter(|file| without != Some(file.as_path()))
        .map(|file| document(file))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rule.among(&docs.iter().collect::<Vec<_>>()))
}

/// Which rules file states a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatedBy {
    /// The shift's own.
    Shift,
    /// The project's.
    Project,
    /// None does, so the built-in value answers.
    Nobody,
}

/// Who states the rule `name` for the site's shift.
///
/// # Errors
/// It is no rule, or a rules file cannot be read.
pub fn stated_by(site: &Site, name: &str) -> Result<StatedBy, String> {
    let own = rules_loader::shift_file_path(site);
    Ok(match stating(site, name)? {
        Some(file) if own.as_ref() == Some(&file) => StatedBy::Shift,
        Some(_) => StatedBy::Project,
        None => StatedBy::Nobody,
    })
}

/// The narrowest rules file that states the rule `name` for the site's shift; `None` when none
/// does.
///
/// # Errors
/// It is no rule, or a rules file cannot be read.
pub fn stating(site: &Site, name: &str) -> Result<Option<PathBuf>, String> {
    let schema = schema()?;
    let rule = named(schema, name)?;
    for file in rules_loader::layers(site)? {
        if rule.of(&document(&file)?).is_some() {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

/// The rules file a change of `scope` is written to.
fn target(site: &Site, scope: Scope) -> Result<PathBuf, String> {
    match scope {
        Scope::Shift => rules_loader::shift_file_path(site).ok_or_else(|| {
            "no shift is named to keep a rule of its own; name one, or change the rule for the project".to_owned()
        }),
        Scope::Project => site
            .path("rules")
            .filter(|f| f.holds_file())
            .ok_or_else(|| "this project has no rules file; run Setup first".to_owned()),
    }
}

/// The word a refusal calls `short`'s tools by once it has named them.
fn it_or_them(short: &Shortfall) -> &'static str {
    if short.missing.len() == 1 {
        "it"
    } else {
        "them"
    }
}

/// What a change that leaves `short`'s tools off its list is refused with, by `ns set-rule` and the
/// settings screen alike.
fn refusal(short: &Shortfall) -> String {
    format!(
        "{} leaves out {}, which a worker on the {} host cannot run without; add {} to the list",
        short.key(),
        short.missing.join(", "),
        short.host,
        it_or_them(short)
    )
}

/// What a change of the project's rules that leaves `short`'s tools off the list the armed shift of
/// `shift` works by is refused with.
fn refusal_for_shift(shift: &Site, short: &Shortfall) -> String {
    format!(
        "in the armed shift {}, {} would leave out {}, which a worker on the {} host cannot run without; first give that shift a list of its own that holds {}, or turn its selection off",
        shift.selected_shift().unwrap_or_default(),
        short.key(),
        short.missing.join(", "),
        short.host,
        it_or_them(short)
    )
}

/// Refuses a change of the rules in force from `before` to `after` that leaves a tool list it
/// decides without a tool a worker on its host cannot run without; `own` is what the file it writes
/// then holds.
///
/// # Errors
/// The first such list, and what to add to it.
pub fn refuse_short_tool_lists(before: &Rules, after: &Rules, own: &Rules) -> Result<(), String> {
    match tool_selection::shortened(before, after, own).first() {
        Some(short) => Err(refusal(short)),
        None => Ok(()),
    }
}

/// The rows of the rules file `file`.
///
/// # Errors
/// It does not read; its name, and why.
pub(crate) fn rows_of(file: &Path) -> Result<Vec<Row>, String> {
    rules_loader::ingest(file).map_err(|why| format!("{} cannot be read: {why}", file.display()))
}

/// The rules in force at the place of the rules file `file` for `site`, with `own` as that file's
/// rows: they answer before the files that answer after it.
fn in_force_at(site: &Site, file: &Path, own: Vec<Row>) -> Result<Rules, String> {
    let layers = rules_loader::layers(site)?;
    // A shift's own file that is not written yet answers first, before every file there is.
    let broader = layers.iter().position(|f| f == file).map_or(0, |at| at + 1);
    let mut rows = own;
    for layer in &layers[broader..] {
        rows = overlay(&rows, &rows_of(layer)?);
    }
    Ok(Rules { rows })
}

/// The rules in force for the shift of `shift` were the rules file `file` to hold `rows`.
fn in_force_with(shift: &Site, file: &Path, rows: &[Row]) -> Result<Rules, String> {
    let mut answering = Vec::new();
    for layer in rules_loader::layers(shift)? {
        answering = if layer == file {
            overlay(&answering, rows)
        } else {
            overlay(&answering, &rows_of(&layer)?)
        };
    }
    Ok(Rules { rows: answering })
}

/// Refuses a change of the rules file `file`, from `before` to `next`, when it leaves a tool list in
/// force at that file's place, or in one of the shifts in `reached`, without a tool a worker on its
/// host cannot run without. The rules files are read only when the change is one of the tool
/// selection.
fn tools_kept(
    site: &Site,
    file: &Path,
    before: &Map<String, Value>,
    next: &Map<String, Value>,
    reached: &[Site],
) -> Result<(), String> {
    if tool_selection::stated_alike(before, next) {
        return Ok(());
    }
    // A file that does not load counts as stating nothing: a change can put it right, and is checked
    // as a change of a file that states no selection.
    let was = rows_of(file).unwrap_or_default();
    let now = Rules {
        rows: scan(&text_of(next.clone())).map_err(|e| format!("the rules would not load: {e}"))?,
    };
    refuse_short_tool_lists(
        &in_force_at(site, file, was.clone())?,
        &in_force_at(site, file, now.rows.clone())?,
        &now,
    )?;
    for shift in reached {
        if crate::rules::freeze::held(shift) && site.path("rules").as_deref() == Some(file) {
            continue;
        }
        let before = in_force_with(shift, file, &was)?;
        let after = in_force_with(shift, file, &now.rows)?;
        if let Some(short) = tool_selection::shortened(&before, &after, &now).first() {
            return Err(refusal_for_shift(shift, short));
        }
    }
    Ok(())
}

/// The text of a rules file that holds `doc`.
pub(crate) fn text_of(doc: Map<String, Value>) -> String {
    nightshift_domain::json::pretty(&Value::Object(doc)) + "\n"
}

/// The rules schema the plugin ships, read once for the whole process.
///
/// # Errors
/// It cannot be read.
pub fn schema() -> Result<&'static Value, String> {
    static READ: LazyLock<Result<Value, String>> = LazyLock::new(|| {
        serde_json::from_str(SCHEMA).map_err(|e| format!("the rules schema cannot be read: {e}"))
    });
    READ.as_ref().map_err(Clone::clone)
}

/// The rule called `name`.
///
/// # Errors
/// There is none; the ones that come closest, and where all of them are listed.
fn named<'a>(schema: &'a Value, name: &str) -> Result<Rule<'a>, String> {
    rule_schema::find(schema, name)
        .ok_or_else(|| format!("{}; {ALL_RULES}", rule_schema::no_rule(schema, name)))
}

/// What the rules files of `site` hold that its shift cannot use: a name that is no rule, and a value
/// its rule does not take or the code that reads it cannot work with, one line each. A line of the
/// member settings or of the shift's own rules opens with the file.
///
/// # Errors
/// The schema or a file cannot be read.
pub fn unusable(site: &Site) -> Result<Vec<String>, String> {
    let schema = schema()?;
    let shared = site.path("rules");
    let mut lines = Vec::new();
    for file in rules_loader::layers(site)? {
        let found = unusable_in(site, schema, &document(&file)?);
        lines.extend(found.into_iter().map(|line| {
            if shared.as_ref() == Some(&file) {
                line
            } else {
                format!("{}: {line}", file.display())
            }
        }));
    }
    Ok(lines)
}

fn unusable_in(site: &Site, schema: &Value, doc: &Map<String, Value>) -> Vec<String> {
    let mut lines = Vec::new();
    unknown(schema, doc, "", &mut lines);
    for leaf in rule_schema::leaves(schema, &[]) {
        let Some(rule) = rule_schema::find(schema, &leaf.name) else {
            continue;
        };
        if let Some(value) = rule.of(doc) {
            let checked = rule
                .held(&value)
                .and_then(|()| rule_values::usable(site, &rule, &value));
            lines.extend(checked.err());
        }
    }
    lines
}

/// Each name in `block`, the one `at` leads to, that is no rule, those of its own blocks included.
fn unknown(schema: &Value, block: &Map<String, Value>, at: &str, lines: &mut Vec<String>) {
    // A name such as `$schema` is for the editor the file is written in.
    for (key, value) in block.iter().filter(|(key, _)| !key.starts_with('$')) {
        let name = format!("{at}{key}");
        if rule_schema::find(schema, &name).is_none() {
            lines.push(rule_schema::no_rule(schema, &name));
        } else if let Value::Object(inner) = value {
            unknown(schema, inner, &format!("{name}."), lines);
        }
    }
}

/// Whether `value` can be given to `rule` at `at`, and each part of a block to the rule it is for.
fn taken(site: &Site, schema: &Value, rule: &Rule, value: &Value, at: At) -> Result<(), String> {
    let name = rule.name();
    if let Some(why) = rule_effect::elsewhere(&name, at) {
        return Err(why);
    }
    rule_values::usable(site, rule, value)?;
    for (key, inner) in value.as_object().into_iter().flatten() {
        if let Some(part) = rule_schema::find(schema, &format!("{name}.{key}")) {
            taken(site, schema, &part, inner, at)?;
        }
    }
    Ok(())
}

/// The rule `name` and the value `text` gives it, checked for the settings of `at`. A value that would
/// have no effect there is refused with where it belongs; taking one out is not. With no `text` the
/// value goes out of the file, but the project's rules keep what Nightshift cannot work without: that
/// goes back to what Setup writes.
///
/// # Errors
/// It is no rule, has no effect there, or does not take the value.
pub fn wanted<'a>(
    site: &Site,
    schema: &'a Value,
    name: &str,
    text: Option<&str>,
    at: At,
) -> Result<(Rule<'a>, Option<Value>), String> {
    let rule = named(schema, name)?;
    let Some(text) = text else {
        let kept = (at == At::Project)
            .then(|| rule_values::shipped(&rule))
            .flatten();
        return Ok((rule, kept));
    };
    // Where a rule belongs is said before anything is said of its value.
    if let Some(why) = rule_effect::elsewhere(name, at) {
        return Err(why);
    }
    let new = rule.read(text)?;
    taken(site, schema, &rule, &new, at)?;
    Ok((rule, Some(new)))
}

/// What a change of a rule would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub old: Option<Value>,
    /// The value that would hold where the change reaches: without one of its own a shift follows
    /// the project, and what no file states is built in. `None` when no name is known for that.
    pub then: Option<Value>,
    /// The rule already has this value where the change would put it.
    pub same: bool,
    /// The value in force would stay what it is, in every armed shift the change reaches.
    pub holds: bool,
}

/// What [`change`] would do, without doing it.
///
/// # Errors
/// Why it cannot be done.
pub fn preview(
    site: &Site,
    name: &str,
    value: Option<&str>,
    scope: Scope,
) -> Result<Preview, String> {
    let site = &of_shift(site);
    let schema = schema()?;
    let (rule, new) = wanted(site, schema, name, value, scope.at())?;
    let file = target(site, scope)?;
    let doc = if file.holds_file() {
        document(&file)?
    } else {
        Map::new()
    };
    let mut next = doc.clone();
    rule.put(&mut next, new.as_ref())?;
    let same = next == doc;
    let reached = reached(site, scope);
    tools_kept(site, &file, &doc, &next, &reached)?;
    let old = match scope {
        Scope::Shift => stated(site, &rule)?,
        Scope::Project => rule.among(&[&doc]),
    };
    let then = match (new, scope) {
        (None, Scope::Shift) => stated_beside(site, &rule, Some(&file))?,
        (new, _) => new,
    }
    .or_else(|| built_in(&rule));
    let mut holds = then.is_some() && then == old.clone().or_else(|| built_in(&rule));
    for shift in &reached {
        if crate::rules::freeze::skip_follow(shift, scope, &rule.name(), then.as_ref()) {
            continue;
        }
        holds = holds && policy_write::follows(shift, &rule)?;
    }
    Ok(Preview {
        old,
        then,
        same,
        holds,
    })
}

/// The armed shifts, or the one named, that a change of `scope` holds for.
fn reached(site: &Site, scope: Scope) -> Vec<Site> {
    match scope {
        Scope::Shift => vec![site.clone()],
        Scope::Project => live_shifts(site),
    }
}

/// Put `text` at `file`, or with `None` remove it.
fn put_back(file: &Path, text: Option<&str>) -> std::io::Result<()> {
    match text {
        Some(text) => write::replace(file, text),
        None => write::drop_path(file),
    }
}

/// Hold the project's lock while its rules are read and written.
///
/// # Errors
/// Another command holds it.
pub(crate) fn hold(site: &Site) -> Result<PidLock, String> {
    site.hold(LONG_WAIT)
        .ok_or_else(|| {
            "another Nightshift command holds this project's lock; wait a moment, then run this again".to_owned()
        })
}

/// What the log of a shift that copied its settings says after a change of the project's.
const KEEPS_ITS_OWN: &str =
    "; this shift keeps the settings it started with and every ban added since";

/// What `file` holds; `None` when it is not there.
fn text_before(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} cannot be read: {e}", file.display())),
    }
}

/// Put `text` at `file`, whose folder is made when it is missing.
fn save(file: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    write::replace(file, text).map_err(|e| format!("{} could not be written: {e}", file.display()))
}

/// Set the rule `name` to `value`, or with `None` take its value out of the file so the next one
/// answers. `said` is how the owner asked, for the log of each armed shift the change reaches.
///
/// # Errors
/// Why nothing was changed.
pub fn change(
    site: &Site,
    name: &str,
    value: Option<&str>,
    scope: Scope,
    said: &str,
) -> Result<Changed, String> {
    let site = &of_shift(site);
    let schema = schema()?;
    let (rule, new) = wanted(site, schema, name, value, scope.at())?;
    let file = target(site, scope)?;
    let _held = hold(site)?;
    // A shift that copied its settings answers with its copy, which says nothing of the project's rules.
    let copied = scope == Scope::Project && crate::rules::freeze::held(site);
    let old = stated(site, &rule)?;
    let before = text_before(&file)?;
    let held = match &before {
        Some(_) => document(&file)?,
        None => Map::new(),
    };
    let was = rule.among(&[&held]);
    let mut doc = held.clone();
    rule.put(&mut doc, new.as_ref())?;
    let same = doc == held;
    let set = rule.among(&[&doc]);
    let next = text_of(doc.clone());
    nightshift_domain::rules::scan(&next).map_err(|e| format!("the rules would not load: {e}"))?;
    let reached = reached(site, scope);
    tools_kept(site, &file, &held, &doc, &reached)?;
    if !same {
        save(&file, &next)?;
    }
    if !same && rule.name() == profile::RULE && scope == Scope::Shift {
        profile_chosen(site, &file, new.as_ref())?;
    }
    if let Err(why) = follow(&reached, &rule, scope, new.as_ref()) {
        return Err(undo(
            &file,
            before.as_deref(),
            &reached,
            &rule,
            scope,
            new.as_ref(),
            &why,
        ));
    }
    let now = stated(site, &rule)?;
    let mut notes = notes(site, &rule, set.as_ref(), scope, &reached);
    notes.extend(unlisted_model(schema, &rule, new.as_ref(), &|host| {
        stated(site, host)
    })?);
    if !same {
        let from = if scope == Scope::Shift { &old } else { &was };
        let line = format!(
            "rule changed at the owner's request: {} {} → {} for {}; {said}",
            rule.name(),
            shown(from.as_ref()),
            shown(new.as_ref()),
            match scope {
                Scope::Shift => "this shift",
                Scope::Project => "the project",
            },
        );
        log_change(&reached, &rule, scope, set.as_ref(), &line);
    }
    let (old, new) = if copied { (was, set) } else { (old, now) };
    Ok(Changed {
        notes,
        rule: rule.name(),
        old,
        new,
        same,
    })
}

/// Write `line`, what was changed, in the log of each shift in `reached`, and whether the shift keeps
/// its own copy of the rule, which the project now sets to `set`.
fn log_change(reached: &[Site], rule: &Rule, scope: Scope, set: Option<&Value>, line: &str) {
    for shift in reached {
        let keeps = scope == Scope::Project
            && crate::rules::freeze::keeps_copy_note(shift, &rule.name(), set).is_some();
        let kept = if keeps { KEEPS_ITS_OWN } else { "" };
        shift_log::note(shift, &format!("{line}{kept}"));
    }
}

/// Keeps the copy of the profile chosen for the shift beside its rules `file`.
fn profile_chosen(site: &Site, file: &Path, new: Option<&Value>) -> Result<(), String> {
    let Some(folder) = file.parent() else {
        return Ok(());
    };
    let chosen = new
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty());
    profile::keep_choice(site, folder, chosen)?;
    // A shift not started yet takes the profile's skills as a waiting plan does.
    if chosen.is_some() && !site.is_live() {
        if let (Some(list), Some((_, held))) =
            (site.path("punch-list"), profile::in_force(site, None)?)
        {
            plan_choice::put_profile_skills(&list, &held)?;
        }
    }
    Ok(())
}

/// Bring the policy of every shift in `reached` in step with the rules, once they read strictly.
/// A frozen shift is followed only for a tightening ban.
fn follow(reached: &[Site], rule: &Rule, scope: Scope, new: Option<&Value>) -> Result<(), String> {
    for shift in reached {
        if crate::rules::freeze::skip_follow(shift, scope, &rule.name(), new) {
            continue;
        }
        load(shift, Strictness::Strict, &ParkNotice)?;
        policy_write::follow_rule(shift, rule)?;
    }
    Ok(())
}

/// Put the rules file back after `why`, and say what came of it.
fn undo(
    file: &Path,
    before: Option<&str>,
    reached: &[Site],
    rule: &Rule,
    scope: Scope,
    new: Option<&Value>,
    why: &str,
) -> String {
    if let Err(e) = put_back(file, before) {
        return format!(
            "{why}; the change stands in {}, which could not be put back: {e}. Run the same command again to finish it",
            file.display()
        );
    }
    match follow(reached, rule, scope, new) {
        Ok(()) => format!("{why}; nothing was changed"),
        // The policy that failed still holds what it did before the change.
        Err(_) => format!("{why}; {} is as it was", file.display()),
    }
}

/// That the agent of a role did not list the model `rule` gives it when it was last asked: the
/// model is kept, and the agent decides whether it runs. `held` is what a rule holds where the change
/// is made, for a model set apart from its agent.
///
/// # Errors
/// What the change stands beside cannot be read.
pub(crate) fn unlisted_model(
    schema: &Value,
    rule: &Rule,
    new: Option<&Value>,
    held: &dyn Fn(&Rule) -> Result<Option<Value>, String>,
) -> Result<Option<String>, String> {
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map_or_default(str::to_owned);
    let parts: Vec<&str> = rule.path.iter().map(String::as_str).collect();
    let (host, model) = match (parts.as_slice(), new) {
        (["agents", _], Some(seat)) if rule.is_seat() => {
            (text(seat.get("host")), text(seat.get("model")))
        }
        (["agents", seat, "model"], model) => {
            let Some(host) = rule_schema::find(schema, &format!("agents.{seat}.host")) else {
                return Ok(None);
            };
            (text(held(&host)?.as_ref()), text(model))
        }
        _ => return Ok(None),
    };
    if host.is_empty() || model.is_empty() {
        return Ok(None);
    }
    Ok(match offered_models::standing(&host, &model, "") {
        Ok(Standing::Unlisted(why)) | Err(why) => Some(why),
        Ok(Standing::Listed | Standing::NoEffort(_)) => None,
    })
}

/// That the setting `name` has no effect because the project's work is not in Git; `None` when it has.
pub(crate) fn without_git(site: &Site, name: &str) -> Option<String> {
    (rule_effect::needs_git(name) && work_target::outside_git(site)).then(|| {
        format!(
            "{name} is for work in a Git repository, and this project's work is not in one, so it has no effect"
        )
    })
}

/// What still answers before the value just written: a shift's own rule or the profile's permission
/// under a project's, and a variable this session sets. Of a setting for work in Git, also that the
/// project's work is not there; of a catalog's folders, which of them cannot be read.
fn notes(
    site: &Site,
    rule: &Rule,
    set: Option<&Value>,
    scope: Scope,
    reached: &[Site],
) -> Vec<String> {
    let name = rule.name();
    let mut out: Vec<String> = set
        .and_then(|_| without_git(site, &name))
        .into_iter()
        .collect();
    if scope == Scope::Project {
        match profile::of_project_says(site, &name) {
            Some((profile, Says::Is(word))) => out.push(format!(
                "the project's profile {profile} says {word} for {name} and answers before the project's rules; change it in the profile, or choose another with plan.profile"
            )),
            Some((profile, Says::Adds(added))) => out.push(format!(
                "the project's profile {profile} adds {added} to {name}; a shift follows both"
            )),
            None => {}
        }
        for shift in reached {
            if let Some(note) = crate::rules::freeze::keeps_copy_note(shift, &rule.name(), set) {
                out.push(note);
                continue;
            }
            let holds = stated(shift, rule).ok().flatten();
            if holds.as_ref() != set {
                out.push(format!(
                    "the armed shift {} keeps a value of its own, {}; change it there with --scope shift",
                    shift.selected_shift().unwrap_or_default(),
                    shown(holds.as_ref())
                ));
            }
        }
    }
    let parts: Vec<&str> = rule.path.iter().map(String::as_str).collect();
    if let ["catalogs", catalog, "paths"] = parts.as_slice() {
        out.extend(catalog::closed_folders(site, catalog));
    }
    let first = parts.first().copied();
    for (_, variable) in SESSION_OVERRIDES.iter().filter(|(r, _)| first == Some(*r)) {
        if crate::system::env::var_os(variable).is_some_and(|v| !v.is_empty()) {
            out.push(format!("{variable} is set in this session and answers before the rules file; a session started without it follows the rule"));
        }
    }
    out
}
