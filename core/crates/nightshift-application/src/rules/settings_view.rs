//! The settings of the rules file, as one screen shows them for the project, for a waiting plan or
//! for one shift: each one that has an effect there, its value there, whose value it is, the
//! project's and the built-in one, the choices it counts together with, and a change to it. A plan
//! and a shift start from the project's settings; a value of their own is kept in their own rules
//! file and holds for them alone. A plan's own file becomes its shift's when the plan starts. A shift
//! that is done shows the values it worked by, and none changes.

mod permissions;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::profile::{kept_with, Profile};
use nightshift_domain::rule_effect::{self, At, Need};
use nightshift_domain::rule_schema::{self, Kind, Leaf, Rule};
use nightshift_domain::rules;
use serde_json::{json, Map, Value};

use crate::checkout::work_target;
use crate::crew::cast;
use crate::crew::tool_selection;
use crate::filing::filed_shift;
use crate::planning::plan_choice;
use crate::planning::plans;
use crate::project::site::Site;
use crate::record::attestation;
use crate::rules::prefs;
use crate::rules::profile;
use crate::rules::profile::Says;
use crate::rules::rule_change::{self, Changed, Scope};
use crate::rules::rule_values::{built_in, path_base, shipped};
use crate::rules::rules_loader;

pub use permissions::{permissions, By, Choosing, Permission, Permissions};

/// What the rules file records of the entries a plan took from the catalogs: records the app
/// writes, not settings a person chooses.
pub(crate) const RECORDS: [&str; 2] = ["plan.contract", "plan.itemTemplate"];

/// The setting that names the actions to sign; the known ones are offered, and any other is taken.
const SIGNED: &str = "signing.require";

/// The length a shift starts with: its plan's own, never the project's.
const LENGTH: &str = "shift.hours";

/// Where the settings are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Project,
    /// A waiting plan, by its key.
    Plan(String),
    /// A shift that works or can go on, by its name.
    Shift(String),
    /// A shift that is done or filed, by its folder.
    Over(PathBuf),
}

impl Place {
    /// Which settings have an effect there. A shift that is done had its plan's.
    fn at(&self) -> At {
        match self {
            Self::Project => At::Project,
            Self::Plan(_) | Self::Over(_) => At::Plan,
            Self::Shift(_) => At::Shift,
        }
    }
}

/// Whose value a setting has at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The plan's or the shift's own.
    Own,
    /// What the profile in force says.
    Profile,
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
            Self::Profile => "profile",
            Self::Project => "project",
            Self::BuiltIn => "built-in",
        }
    }
}

/// One setting at a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub leaf: Leaf,
    /// The folder its paths start from, in full; `None` for what holds no path.
    pub path_from: Option<PathBuf>,
    /// The value in force there; `None` when nothing says it and nothing is built in.
    pub value: Option<Value>,
    pub source: Source,
    /// The profile key, when `source` is [`Source::Profile`].
    pub from: Option<String>,
    /// What a plan or a shift with no value of its own follows, and for the project what its rules
    /// say, before the built-in answers.
    pub project: Option<Value>,
    /// The value Nightshift ships with, also one that is only written into the project's rules.
    pub built_in: Option<Value>,
    /// What the project's profile adds to the project's own value, which a shift follows with it.
    pub adds: Option<String>,
    /// It can be changed at this place.
    pub changeable: bool,
    /// The choices it counts together with, each a setting of the same view.
    pub needs: Vec<Need>,
    /// It counts as the settings stand.
    pub counts: bool,
}

impl Row {
    /// A plan's or a shift's own value that is not what the project would give it.
    #[must_use]
    pub fn differs(&self) -> bool {
        self.source == Source::Own
            && self.value != self.project.clone().or_else(|| self.built_in.clone())
    }
}

/// The settings of a place.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// Each one that has an effect there, in the schema's order.
    pub rows: Vec<Row>,
    /// The names of those people change most, in the order to show them.
    pub first: Vec<&'static str>,
    /// The shift is done, so none can change.
    pub ended: bool,
}

/// The plan's own rules file.
fn plan_file(site: &Site, key: &str) -> Result<PathBuf, String> {
    let plan = plans::named(site, key)?;
    plan_choice::rules_file(site, &plan.key)
        .ok_or_else(|| "this project's layout keeps no rules beside a plan".to_owned())
}

/// The project's rules: what its own file holds.
pub(crate) fn project_rules(site: &Site) -> Result<Map<String, Value>, String> {
    match site.path("rules").filter(|f| f.holds_file()) {
        Some(file) => rule_change::document(&file),
        None => Ok(Map::new()),
    }
}

/// The rules a place's settings are read from.
#[derive(Default)]
struct Held {
    /// The place's own.
    own: Map<String, Value>,
    /// Those that answer after them and before the project's.
    between: Vec<Map<String, Value>>,
    /// The project's.
    project: Map<String, Value>,
    /// The policy the shift works by, with the settings it froze.
    policy: Map<String, Value>,
    /// What the project's rules say is not known any more, so what nothing else says is left out.
    partly: bool,
    /// The settings the shift copied when it started, when it holds them.
    freeze: Option<nightshift_domain::settings_freeze::Freeze>,
}

/// The policy at `file`; empty when there is none that reads.
fn policy(file: Option<PathBuf>) -> Map<String, Value> {
    let text = file.and_then(|f| fs::read_to_string(f).ok());
    match ShiftPolicy::read(text.as_deref()) {
        ShiftPolicy::Ok(read) => read.document,
        _ => Map::new(),
    }
}

/// The rules the shift in the folder `dir` worked by, as its folder kept them.
fn worked_by(site: &Site, dir: &Path) -> Result<Held, String> {
    let read = |file: PathBuf| rule_change::document(&file);
    let kept = rules_loader::kept(site, dir);
    let freeze = crate::rules::freeze::read_in(site, dir);
    Ok(Held {
        own: kept.own.map(read).transpose()?.unwrap_or_default(),
        between: if freeze.is_some() {
            Vec::new()
        } else {
            kept.member.map(read).transpose()?.into_iter().collect()
        },
        partly: freeze.is_none() && kept.project.is_none(),
        project: freeze
            .as_ref()
            .map(|held| held.rules.clone())
            .or_else(|| kept.project.map(read).transpose().ok().flatten())
            .unwrap_or_default(),
        policy: policy(filed_shift::in_folder(site.table(), dir, "shift-policy")),
        freeze,
    })
}

/// Reads the layers of a shift that holds no copy of its settings into `held`; `own` is its own file.
fn read_layers(site: &Site, own: Option<&Path>, held: &mut Held) -> Result<(), String> {
    let shared = site.path("rules");
    for file in rules_loader::layers(site)? {
        if Some(file.as_path()) == own {
            held.own = rule_change::document(&file)?;
        } else if Some(&file) != shared.as_ref() {
            held.between.push(rule_change::document(&file)?);
        }
    }
    Ok(())
}

/// The rules `place` is read from; `site` is the one [`site_of`] gives for it.
fn held(site: &Site, place: &Place) -> Result<Held, String> {
    if let Place::Over(dir) = place {
        return worked_by(site, dir);
    }
    let mut held = Held {
        project: project_rules(site)?,
        ..Held::default()
    };
    if let Place::Plan(key) = place {
        held.own = crate::rules::own_rules::read_rules(&plan_file(site, key)?)?;
    }
    if matches!(place, Place::Shift(_)) {
        let own = rules_loader::shift_file_path(site);
        if let Some(file) = own.as_ref().filter(|file| file.holds_file()) {
            held.own = rule_change::document(file)?;
        }
        if let Some(freeze) = crate::rules::freeze::read(site) {
            held.project.clone_from(&freeze.rules);
            held.freeze = Some(freeze);
        } else {
            read_layers(site, own.as_deref(), &mut held)?;
        }
        held.policy = policy(site.path("shift-policy"));
    }
    Ok(held)
}

/// The site a place's settings are read and written through.
fn site_of(site: &Site, place: &Place) -> Site {
    match place {
        Place::Shift(name) => rule_change::of_shift(&site.for_shift(name)),
        _ => site.clone(),
    }
}

/// The folder whose copied profile `place` reads; `None` for the project.
fn folder_of(site: &Site, place: &Place) -> Option<PathBuf> {
    match place {
        Place::Project => None,
        Place::Plan(key) => plans::find(site, key).map(|plan| plan.dir),
        Place::Shift(name) => profile::shift_folder(site, name),
        Place::Over(dir) => Some(dir.clone()),
    }
}

/// A value with whose it is.
type Said = (Value, Source);

impl Held {
    /// The profile in force; what a plan's leaves out is as the project's has it. A frozen shift
    /// reads the copy it started with, not the catalog.
    fn profile(&self, site: &Site, schema: &Value, folder: Option<&Path>) -> Option<Profile> {
        if let Some(freeze) = &self.freeze {
            return freeze
                .profile_copy
                .as_deref()
                .map(nightshift_domain::profile::read);
        }
        let mut docs = vec![&self.own];
        docs.extend(&self.between);
        docs.push(&self.project);
        let rule = rule_schema::find(schema, profile::RULE)?;
        let named = |docs: &[&Map<String, Value>]| {
            let key = rule.among(docs)?.as_str()?.trim().to_owned();
            (!key.is_empty()).then_some(key)
        };
        let project = named(&[&self.project]);
        profile::of_rules_named(site, named(&docs).as_deref(), project.as_deref(), folder)
    }

    /// What answers for `rule` when the place says nothing of it: `says` is what the profile in
    /// force says, which answers before the project's rules.
    fn follows(&self, rule: &Rule, says: Option<&Says>) -> Option<Said> {
        let mut docs: Vec<&Map<String, Value>> = self.between.iter().collect();
        if let Some(says) = says {
            let word = match says {
                Says::Is(word) => word.clone(),
                Says::Adds(added) => {
                    let own = rule.among(&[&self.project]);
                    let own = own.as_ref().and_then(Value::as_str).unwrap_or_default();
                    kept_with(&rule.name(), own, added)
                }
            };
            return Some(
                rule.among(&docs)
                    .map_or((word.into(), Source::Profile), |v| (v, Source::Project)),
            );
        }
        docs.push(&self.project);
        rule.among(&docs).map(|v| (v, Source::Project))
    }

    /// The place's own value of `rule`, a part of a seat it leaves out being the one that answers
    /// after it.
    fn owns(&self, rule: &Rule) -> Option<Said> {
        rule.of(&self.own)?;
        let mut docs = vec![&self.own];
        docs.extend(&self.between);
        docs.push(&self.project);
        rule.among(&docs).map(|v| (v, Source::Own))
    }

    /// What the shift's policy holds of `leaf`: a setting it froze answers before the rules, and for a
    /// shift whose project's rules are not known any more, what it kept in step with them does.
    fn frozen(&self, leaf: &Leaf, rule: &Rule) -> Option<Value> {
        let (block, key) = leaf.name.split_once('.')?;
        prefs::frozen(&self.policy, block, key)
            .cloned()
            .or_else(|| rule.of(&self.policy).filter(|_| self.partly))
            .filter(|value| leaf.nullable || !value.is_null())
    }
}

/// The setting `leaf` with the choices only a project or the core knows.
fn known_choices(site: &Site, mut leaf: Leaf) -> Leaf {
    if leaf.name == profile::RULE {
        leaf.kind = Kind::Choice;
        leaf.choices = profile::keys(site);
    }
    if leaf.name == SIGNED {
        leaf.kind = Kind::Picks;
        leaf.open = true;
        leaf.choices = attestation::known_actions();
    }
    if matches!(leaf.kind, Kind::Seat | Kind::Seats) {
        let role = leaf.name.split('.').nth(1).unwrap_or_default();
        leaf.choices = cast::added_for(site, role);
    }
    leaf
}

/// The setting `leaf` as `place` has it; `None` for one of a shift that is done whose value is not
/// known any more. `says` is what the profile in force says of it.
fn row(
    place: &Place,
    held: &Held,
    leaf: Leaf,
    rule: &Rule,
    says: Option<&Says>,
    profile_key: Option<&str>,
) -> Option<Row> {
    // What the project keeps itself stays its own to change, beside what its profile adds.
    let adds = match says {
        Some(Says::Adds(added)) if *place == Place::Project => Some(added.clone()),
        _ => None,
    };
    let says = says.filter(|_| adds.is_none());
    // A shift started from a plan takes some values from the plan alone.
    let of_its_plan = match place {
        Place::Plan(_) => rule_effect::of_a_plan(&leaf.name),
        Place::Over(_) if leaf.name == LENGTH => rule_effect::of_a_plan(&leaf.name),
        _ => None,
    };
    let alone = of_its_plan.is_some();
    let built_in = of_its_plan
        .or_else(|| built_in(rule))
        .filter(|v| !v.is_null());
    let follows = held.follows(rule, says).filter(|_| !alone);
    let owned = held.owns(rule);
    let frozen = held.frozen(&leaf, rule).filter(|_| !alone);
    if held.partly && !alone && owned.is_none() && frozen.is_none() && follows.is_none() {
        return None;
    }
    let (value, source) = owned
        .or_else(|| follows.clone())
        .map_or((built_in.clone(), Source::BuiltIn), |(v, s)| (Some(v), s));
    let (value, source) = match frozen {
        Some(kept) if source == Source::Own => (Some(kept), source),
        Some(kept) if value.as_ref() != Some(&kept) => (Some(kept), Source::Project),
        _ => (value, source),
    };
    let (value, source) = match held
        .freeze
        .as_ref()
        .and_then(|freeze| freeze.setting(&leaf.name))
    {
        Some(kept) if source != Source::Own => (Some(kept.value.clone()), source_of(&kept.source)),
        Some(kept) if source == Source::Own => (value.or_else(|| Some(kept.value.clone())), source),
        _ => (value, source),
    };
    let from = match source {
        Source::Profile => held
            .freeze
            .as_ref()
            .and_then(|freeze| {
                freeze
                    .setting(&leaf.name)
                    .and_then(|s| s.from.clone())
                    .or_else(|| freeze.profile_key.clone())
            })
            .or_else(|| profile_key.map(str::to_owned)),
        _ => None,
    };
    let project = if *place == Place::Project {
        rule.among(&[&held.project])
    } else {
        follows.map(|(v, _)| v)
    };
    let changeable = match place {
        Place::Over(_) => false,
        Place::Project => source != Source::Profile,
        _ => true,
    };
    Some(Row {
        leaf,
        path_from: None,
        value,
        source,
        from,
        project,
        built_in: built_in.or_else(|| shipped(rule)),
        adds,
        changeable,
        needs: Vec::new(),
        counts: true,
    })
}

fn source_of(word: &str) -> Source {
    match word {
        "own" => Source::Own,
        "profile" => Source::Profile,
        "project" => Source::Project,
        _ => Source::BuiltIn,
    }
}

/// The settings that have an effect at `place`, with their values there, and with what is
/// `choosing` in force.
///
/// # Errors
/// The schema or a rules file cannot be read, the plan is not there, or the profile about to be
/// chosen is not in the catalog.
pub fn view(site: &Site, place: &Place, choosing: Choosing) -> Result<View, String> {
    let site = site_of(site, place);
    let schema = rule_change::schema()?;
    let mut held = held(&site, place)?;
    if let Some(key) = choosing.profile {
        profile::read(&site, key)?;
        held.own
            .insert(profile::BLOCK.into(), json!({ profile::FIELD: key }));
    }
    let preview = choosing.profile.is_some();
    let folder = folder_of(&site, place);
    let chosen = if preview {
        held.profile(&site, schema, None)
    } else {
        held.profile(&site, schema, folder.as_deref())
    };
    let profile_key = held
        .freeze
        .as_ref()
        .and_then(|freeze| freeze.profile_key.clone())
        .or_else(|| {
            choosing
                .profile
                .map(str::to_owned)
                .or_else(|| profile::named_in(&held.own))
                .or_else(|| profile::named_in(&held.project))
        });
    let every: Vec<Row> = rule_schema::leaves(schema, &RECORDS)
        .into_iter()
        .filter_map(|leaf| {
            let rule = rule_schema::find(schema, &leaf.name)?;
            let says = chosen.as_ref().and_then(|p| profile::says(p, &leaf.name));
            row(
                place,
                &held,
                known_choices(&site, leaf),
                &rule,
                says.as_ref(),
                profile_key.as_deref(),
            )
        })
        .collect();
    let value = |name: &str| {
        let found = every.iter().find(|r| r.leaf.name == name)?;
        found.value.clone()
    };
    let no_git = work_target::outside_git(&site);
    let offered = |name: &str| {
        rule_effect::counts_at(name, place.at())
            && !(no_git && rule_effect::needs_git(name))
            && every.iter().any(|r| r.leaf.name == name)
    };
    let rows = every
        .iter()
        .filter(|r| offered(&r.leaf.name))
        .map(|r| {
            let mut needs = rule_effect::needs(&r.leaf.name);
            needs.retain(|need| offered(&need.name));
            let holds_path = r.leaf.path.is_some();
            Row {
                path_from: holds_path.then(|| path_base(&site, &r.leaf.name)),
                needs,
                counts: rule_effect::counts(&r.leaf.name, &value),
                from: r.from.clone().or_else(|| {
                    (r.source == Source::Profile)
                        .then(|| {
                            held.freeze
                                .as_ref()
                                .and_then(|freeze| freeze.profile_key.clone())
                        })
                        .flatten()
                }),
                ..r.clone()
            }
        })
        .collect();
    Ok(View {
        rows,
        first: rule_effect::first(place.at())
            .iter()
            .copied()
            .filter(|name| offered(name))
            .collect(),
        ended: matches!(place, Place::Over(_)),
    })
}

/// The words `ns set-rule` takes for `value`: a string as it is, anything else as JSON.
fn words(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// [`set`], with the value as JSON, null included where the setting takes it.
///
/// # Errors
/// As [`set`].
pub fn change(
    site: &Site,
    place: &Place,
    name: &str,
    value: Option<&Value>,
    said: &str,
) -> Result<(), String> {
    set(site, place, name, value.map(words).as_deref(), said).map(|_| ())
}

/// Set the setting `name` at `place` to `text`, as `ns set-rule` takes it, or with `None` take the
/// place's own value off, so the project's answers for a plan or a shift, and the built-in one for
/// the project. `said` is how the person asked, for the log of each running shift the change reaches.
///
/// # Errors
/// The setting is no setting or has no effect there, the value is not one it takes, it would leave a
/// worker's tool list without a tool the worker cannot run without, or the rules cannot be written; in
/// words a person reads.
pub fn set(
    site: &Site,
    place: &Place,
    name: &str,
    text: Option<&str>,
    said: &str,
) -> Result<Changed, String> {
    if RECORDS.contains(&name) {
        return Err(format!(
            "{name} records what the plan took; it is not a setting"
        ));
    }
    match place {
        Place::Project => {
            let decided = text.and_then(|_| profile::of_project_says(site, name));
            if let Some((profile, Says::Is(word))) = decided {
                return Err(format!(
                    "the project's profile {profile} says {word} for {name}; change it in the profile, or choose another profile"
                ));
            }
            rule_change::change(site, name, text, Scope::Project, said)
        }
        Place::Shift(shift) => {
            let site = site.for_shift(shift);
            rule_change::change(&site, name, text, Scope::Shift, said)
        }
        Place::Plan(key) => plan_change(site, key, name, text),
        Place::Over(_) => Err(
            "this shift is done, and its settings are the ones it worked by; set them for the project, or for a plan that waits"
                .to_owned(),
        ),
    }
}

/// A plan's own value of `name` set to `text`, or taken off with `None`.
fn plan_change(site: &Site, key: &str, name: &str, text: Option<&str>) -> Result<Changed, String> {
    let schema = rule_change::schema()?;
    let (rule, value) = rule_change::wanted(site, schema, name, text, At::Plan)?;
    let file = plan_file(site, key)?;
    let _held = rule_change::hold(site)?;
    let before = crate::rules::own_rules::read_rules(&file)?;
    let mut rules = before.clone();
    rule.put(&mut rules, value.as_ref())?;
    let same = rules == before;
    if !same {
        let own = rules_loader::Rules {
            rows: plan_rows(rules.clone())?,
        };
        if !tool_selection::stated_alike(&before, &rules) {
            // Rules that do not load count as stating nothing, as they do for the project and a shift.
            let was = plan_rows(before.clone()).unwrap_or_default();
            rule_change::refuse_short_tool_lists(
                &plan_rules(site, &was)?,
                &plan_rules(site, &own.rows)?,
                &own,
            )?;
        }
        crate::rules::own_rules::write_rules(&file, &rules)
            .map_err(|e| format!("{} was not written: {e}", file.display()))?;
    }
    if !same && name == profile::RULE {
        let chosen = value
            .as_ref()
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|k| !k.is_empty());
        let plan = plans::named(site, key)?;
        plan_choice::choose_profile(site, &plan.key, chosen)?;
    }
    // What answers when the plan says nothing: the project's rules, but for what a plan alone says.
    let project = match rule_effect::of_a_plan(name) {
        Some(_) => Map::new(),
        None => project_rules(site)?,
    };
    let unlisted = rule_change::unlisted_model(schema, &rule, value.as_ref(), &|host| {
        Ok(host.among(&[&rules, &project]))
    })?;
    Ok(Changed {
        rule: rule.name(),
        old: rule.among(&[&before, &project]),
        new: rule.among(&[&rules, &project]),
        same,
        notes: value
            .as_ref()
            .and_then(|_| rule_change::without_git(site, name))
            .into_iter()
            .chain(unlisted)
            .collect(),
    })
}

/// The rows of a plan's rules file that holds `doc`.
fn plan_rows(doc: Map<String, Value>) -> Result<Vec<rules::Row>, String> {
    rules::scan(&rule_change::text_of(doc)).map_err(|e| format!("the rules would not load: {e}"))
}

/// The rules in force for a plan whose own rules file would hold the rows `own`: they answer before
/// the project's.
fn plan_rules(site: &Site, own: &[rules::Row]) -> Result<rules_loader::Rules, String> {
    let project = match site.path("rules").filter(|f| f.holds_file()) {
        Some(file) => rule_change::rows_of(&file)?,
        None => Vec::new(),
    };
    Ok(rules_loader::Rules {
        rows: rules::overlay(own, &project),
    })
}
