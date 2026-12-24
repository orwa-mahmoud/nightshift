//! A project's waiting plans, its open decisions, the role defaults and the shipped contract
//! template, and the changes a person makes to them, which go through the plugin's own verbs.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value};

use nightshift_domain::assignment_places::{self, Place};
use nightshift_domain::fits;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::old_list::shift_folder;
use nightshift_domain::plan_records::{self as records, Decision, Plan};
use nightshift_domain::punch::{is_item_id, items, Item};
use nightshift_domain::worker_seats::Role;
use nightshift_infra::cast;
use nightshift_infra::clock;
use nightshift_infra::filed_shift;
use nightshift_infra::owner_request;
use nightshift_infra::record_index::{self, Index, Query, Stamp};
use nightshift_infra::rule_change::{self, Scope, StatedBy};
use nightshift_infra::settings_view;
use nightshift_infra::site::Site;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::work_target;
use nightshift_infra::workspace::{records_folder, workspace_root};
use nightshift_infra::worktree_cleanup;

use super::plan_edits;
use super::plugin::NoCopy;
use super::records::{
    archive_folder, folder_names, has_extension, in_folder, layout, text, RecordError,
};
use super::verbs::{self, VerbError};

/// The folders a walk for decisions and receipts does not enter: other checkouts, a shift's own
/// process files, its agents' folders and the receipts repository.
const SKIPPED: [&str; 4] = [
    nightshift_domain::layout::RUNTIME_FOLDER,
    "worktrees",
    nightshift_domain::layout::AGENTS_FOLDER,
    ".git",
];
/// The answers `ns decide` takes for a decision.
pub(super) const ANSWERS: [&str; 6] = ["approve", "reject", "answer", FOLLOW_UP, "later", "ignore"];
/// The answer that names a plan for the decision's item.
pub(super) const FOLLOW_UP: &str = "follow-up";
/// What `ns decide` takes for a notice alone.
const DISMISS: &str = "dismiss";
/// The exit status `ns decide` gives an answer that lost to an earlier one.
const DECIDE_ANSWERED: i32 = 3;
const ROLES: [&str; 3] = ["coordinator", "builder", "reviewer"];
/// The folder name, below any shift or the project inbox, that holds parked decisions.
pub(super) const DECISIONS_DIR: &str = "inbox/decisions";
/// The folder name that holds a shift's receipts.
const RECEIPTS_DIR: &str = "receipts";

/// Why a plans operation did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlansError {
    /// No such plan or decision.
    NotFound,
    /// The request cannot be done as asked.
    Invalid,
    /// No copy of the plugin can do it.
    NoCopy(NoCopy),
    /// The plugin's verb refused, with its reason when it gave one a person can read.
    Refused(Option<String>),
    /// The decision already has an answer from someone else; it is carried, as it now stands.
    Answered(Box<Decision>),
    /// The part of the plan changed since it was read; it is carried, as it now reads.
    Changed(String),
    /// The plan could not be written, and stands as it did: why, for the log.
    NotSaved(String),
    /// The records cannot be read; the message names the file.
    Unreadable(String),
}

impl From<RecordError> for PlansError {
    fn from(e: RecordError) -> Self {
        match e {
            RecordError::NotFound => Self::NotFound,
            RecordError::Unreadable(why) => Self::Unreadable(why),
        }
    }
}

impl From<VerbError> for PlansError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::NoCopy(why) => Self::NoCopy(why),
            VerbError::Refused { stderr, .. } => Self::Refused(verbs::reason(&stderr)),
        }
    }
}

fn folder(project: &Path, key: &str) -> Result<std::path::PathBuf, PlansError> {
    let table = layout()?;
    let rel = table
        .path_at(LAYOUT_VERSION, key)
        .ok_or_else(|| PlansError::Unreadable(format!("the layout keeps no {key}")))?;
    Ok(records_folder(project).join(rel))
}

pub(super) fn site(project: &Path) -> Result<nightshift_infra::site::Site, PlansError> {
    nightshift_infra::site::Site::open(project, None)
        .map_err(|e| PlansError::Unreadable(format!("the layout table: {e:?}")))
}

/// The plan document of the waiting plan `key`.
///
/// # Errors
/// No such plan, or the layout keeps no plan folders.
fn list_file(project: &Path, key: &str) -> Result<std::path::PathBuf, PlansError> {
    let site = site(project)?;
    if nightshift_infra::plans::root(&site).is_none() {
        return Err(PlansError::Unreadable(
            "the layout keeps no plan folders".to_owned(),
        ));
    }
    nightshift_infra::plans::list_of(&site, key).ok_or(PlansError::NotFound)
}

/// Where the plan `key` is kept, relative to the project.
///
/// # Errors
/// No such plan, or the layout keeps no plans.
pub fn plan_path(project: &Path, key: &str) -> Result<String, PlansError> {
    Ok(super::records::relative(project, &list_file(project, key)?))
}

/// Every waiting plan, by key, each with its record.
///
/// # Errors
/// The plan files cannot be read.
pub fn plans(project: &Path) -> Result<Vec<Plan>, PlansError> {
    let site = site(project)?;
    let mut out = Vec::new();
    for w in nightshift_infra::plans::waiting(&site) {
        let Some(markdown) = text(&w.list(&site))? else {
            continue;
        };
        let own = nightshift_infra::plans::path_in(&site, "plan-history", &w.key);
        let record = match own {
            Some(file) => text(&file)?,
            None => None,
        };
        let record = match (
            record,
            nightshift_infra::plan_record::staged_file(&site, &w.key),
        ) {
            (Some(r), _) => Some(r),
            (None, Some(staged)) => text(&staged)?,
            (None, None) => None,
        };
        out.push(Plan {
            created: w.created(&site).and_then(clock::utc_moment_at),
            ..records::plan(&w.key, &markdown, record)
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}

/// The plan `key`.
///
/// # Errors
/// No such plan, or the plan files cannot be read.
pub fn plan(project: &Path, key: &str) -> Result<Plan, PlansError> {
    plans(project)?
        .into_iter()
        .find(|p| p.key == key)
        .ok_or(PlansError::NotFound)
}

/// Every decision file and receipt under the records folder, as `(relative path, is decision)`.
fn walk(root: &Path, rel: &str, found: &mut Vec<String>) -> Result<(), PlansError> {
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    for sub in folder_names(&dir)?
        .into_iter()
        .filter(|n| !SKIPPED.contains(&n.as_str()))
    {
        walk(
            root,
            &if rel.is_empty() {
                sub.clone()
            } else {
                format!("{rel}/{sub}")
            },
            found,
        )?;
    }
    for name in super::records::file_names(&dir, |n| has_extension(n, "md"))? {
        found.push(if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        });
    }
    Ok(())
}

/// Each decision linked to its shift's records, live or filed: the receipt they keep for its item,
/// and that item's title.
fn link_shifts(
    project: &Path,
    decisions: &mut [Decision],
    receipts: &[(String, String)],
) -> Result<(), PlansError> {
    let table = layout()?;
    let root = records_folder(project);
    let mut filed = Vec::new();
    for shift in super::records::filed_shifts(&table, project)? {
        let folder = super::records::relative(&root, &shift.dir);
        filed.push((shift.live_name(&table)?, folder));
    }
    // A shift parks many decisions, so its list is read once.
    let mut lists: HashMap<String, Vec<Item>> = HashMap::new();
    for d in decisions {
        d.receipt = records::linked_receipt(d, receipts, &filed);
        if !is_item_id(&d.item) {
            continue;
        }
        for folder in records::shift_folders(d, &filed) {
            let items = match lists.entry(folder) {
                Entry::Occupied(read) => read.into_mut(),
                Entry::Vacant(new) => {
                    let list = in_folder(&table, &root.join(new.key()), "punch-list")?;
                    // A list that cannot be read leaves its decisions without their item's title.
                    let read = text(&list).unwrap_or_else(|e| {
                        eprintln!("ns ui: the items of {}: {e:?}", list.display());
                        None
                    });
                    new.insert(read.map_or_default(|list| items(&list)))
                }
            };
            if let Some(item) = items.iter().find(|i| i.id == d.item) {
                d.item_title = Some(item.label.clone());
                break;
            }
        }
    }
    Ok(())
}

/// Where a project keeps its decisions, and the receipts they link to; every path is relative to
/// the records folder.
struct Places {
    site: Site,
    /// The folder filed shifts are in.
    archive: String,
    /// The file of each decision, and the parking lot of each filed shift.
    decisions: Vec<String>,
    /// Each receipt after the id of its item.
    receipts: Vec<(String, String)>,
}

impl Places {
    fn of(project: &Path) -> Result<Self, PlansError> {
        let site = site(project)?;
        let archive = archive_folder(site.table(), project)?;
        let mut paths = Vec::new();
        walk(site.state().root(), "", &mut paths)?;
        let (mut decisions, mut receipts) = (Vec::new(), Vec::new());
        for path in paths {
            let (dir, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
            let is_file = dir == DECISIONS_DIR || dir.ends_with(&format!("/{DECISIONS_DIR}"));
            if is_file || shift_folder(&path, &archive).is_some() {
                decisions.push(path);
            } else if dir.ends_with(&format!("/{RECEIPTS_DIR}")) && file != "README.md" {
                if let Some(id) = records::receipt_item_id(file) {
                    receipts.push((id, path));
                }
            }
        }
        Ok(Self {
            site,
            archive,
            decisions,
            receipts,
        })
    }

    /// The decisions at `path`: the one its file is, or each one the parking lot of a filed shift
    /// still holds as an entry.
    fn read(&self, path: &str) -> Result<Vec<Decision>, RecordError> {
        let root = self.site.state().root();
        let file = root.join(path);
        let found = match shift_folder(path, &self.archive) {
            Some(shift) => filed_shift::listed(&self.site, &root.join(shift), &file)?,
            None => text(&file)?.into_iter().collect(),
        };
        Ok(found
            .iter()
            .filter_map(|markdown| records::decision(path, markdown))
            .collect())
    }

    /// Each file that holds decisions as the record index is told about it; one that went since
    /// the folders were listed is left out.
    fn stamps(&self) -> Vec<Stamp> {
        let root = self.site.state().root();
        self.decisions
            .iter()
            .filter_map(|path| {
                let meta = std::fs::metadata(root.join(path)).ok()?;
                let modified_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
                Some(Stamp {
                    path: path.clone(),
                    modified_ns,
                    size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                })
            })
            .collect()
    }
}

/// Every parked decision, each linked to its shift's records, by id.
///
/// # Errors
/// The records cannot be read.
pub fn all_decisions(project: &Path) -> Result<Vec<Decision>, PlansError> {
    let places = Places::of(project)?;
    let mut decisions = Vec::new();
    for path in &places.decisions {
        decisions.extend(places.read(path)?);
    }
    link_shifts(project, &mut decisions, &places.receipts)?;
    decisions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(decisions)
}

/// The decisions of the project that `query` asks for, in its order: every state, live and filed,
/// notices marked as notices, each linked to its shift's records. They are found through the
/// project's record index, brought in step with the files first, so only a record that changed is
/// read again.
///
/// # Errors
/// The records or the index cannot be read.
pub fn decisions(project: &Path, query: &Query) -> Result<Vec<Decision>, PlansError> {
    let places = Places::of(project)?;
    let stamps = places.stamps();
    let unreadable = |why: String| {
        eprintln!("ns ui: the decisions of {}: {why}", project.display());
        PlansError::Unreadable(why)
    };
    let file = record_index::path(project).ok_or_else(|| {
        unreadable("no per-user data folder for the record index: set HOME".to_owned())
    })?;
    let read = |path: &str| -> Result<Vec<Decision>, String> {
        places
            .read(path)
            .map_err(|e| format!("{path} could not be read: {e:?}"))
    };
    let held = record_index::hold(&file).map_err(&unreadable)?;
    let found = Index::open(&file)
        .and_then(|mut index| index.refresh(&stamps, read).map(|_| index))
        .and_then(|index| index.decisions(query));
    let mut decisions = match found {
        Ok(d) => d,
        // An index that cannot be used is disposable: it is built again from the records, once.
        Err(first) => {
            eprintln!(
                "ns ui: the record index at {} is rebuilt: {first}",
                file.display()
            );
            record_index::remove(&file).map_err(&unreadable)?;
            Index::open(&file)
                .and_then(|mut index| index.refresh(&stamps, read).map(|_| index))
                .and_then(|index| index.decisions(query))
                .map_err(&unreadable)?
        }
    };
    drop(held);
    link_shifts(project, &mut decisions, &places.receipts)?;
    Ok(decisions)
}

/// Who works for a project where a plan names nobody.
pub struct AgentDefaults {
    /// The Coordinator, the Builder and the Reviewer its rules name.
    pub seats: [records::RoleSeat; 3],
    /// The agents the project added, which can be a Builder and a Reviewer.
    pub added: Vec<String>,
}

/// The role defaults in the project's rules.
///
/// # Errors
/// The rules file cannot be read.
pub fn agent_defaults(project: &Path) -> Result<AgentDefaults, PlansError> {
    let rules = folder(project, "rules")?;
    let builder = cast::rules_role(Place::Builder);
    Ok(AgentDefaults {
        seats: records::role_defaults(text(&rules)?.as_deref()),
        added: Site::open(project, None).map_or_default(|site| cast::added_for(&site, builder)),
    })
}

/// The profiles a new plan can choose, each with the plan contract and plan item template it picks,
/// the project's marked as in use (the recommended one when the project chooses none).
fn profile_offers(site: &Site) -> Vec<Value> {
    use nightshift_infra::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    use nightshift_infra::profile;
    let Some(root) = nightshift_infra::plugin::root() else {
        return Vec::new();
    };
    let in_use = profile::of_project(site).unwrap_or_else(|| profile::RECOMMENDED.to_owned());
    nightshift_infra::catalog::index("ns ui", &root, Some(site), profile::PROFILES)
        .into_iter()
        .map(|entry| {
            let picked = std::fs::read_to_string(&entry.file).map_or_else(
                |e| {
                    eprintln!(
                        "ns ui: the profile {} could not be read from {}: {e}",
                        entry.key,
                        entry.file.display()
                    );
                    nightshift_domain::profile::Profile::default()
                },
                |text| nightshift_domain::profile::read(&text),
            );
            serde_json::json!({
                "key": entry.key,
                "title": entry.title,
                "inUse": entry.key == in_use,
                "contract": picked.pick(PLAN_CONTRACTS),
                "itemTemplate": picked.pick(PLAN_ITEMS),
            })
        })
        .collect()
}

/// What a new plan can start from: each plan contract, as the plan takes it, and each plan item
/// template, by key and title, the one in use marked.
///
/// # Errors
/// The layout table cannot be read, or an entry's file cannot.
pub fn templates(project: &Path) -> Result<Value, PlansError> {
    use nightshift_infra::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    let site = site(project)?;
    let listed = |catalog: &str, as_planned: bool| -> Result<Vec<Value>, PlansError> {
        nightshift_infra::plan_choice::offers(&site, catalog)
            .into_iter()
            .map(|offer| {
                let entry = text(&offer.file)?.unwrap_or_default();
                let shown = if as_planned {
                    nightshift_domain::plan::contract_text(&entry)
                } else {
                    entry
                };
                Ok(serde_json::json!({
                    "key": offer.key,
                    "title": offer.title,
                    "text": shown,
                    "inUse": offer.chosen,
                }))
            })
            .collect()
    };
    Ok(serde_json::json!({
        "contracts": listed(PLAN_CONTRACTS, true)?,
        "items": listed(PLAN_ITEMS, false)?,
        "profiles": profile_offers(&site),
    }))
}

pub(super) fn object<'a>(
    body: &'a Value,
    allowed: &[&str],
) -> Result<&'a Map<String, Value>, PlansError> {
    let fields = body.as_object().ok_or(PlansError::Invalid)?;
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(PlansError::Invalid);
    }
    Ok(fields)
}

/// One line of text, no line break in it.
pub(super) fn line(v: &Value) -> Result<String, PlansError> {
    match v {
        Value::String(s) if !s.contains(['\n', '\r']) => Ok(s.clone()),
        _ => Err(PlansError::Invalid),
    }
}

fn run(project: &Path, args: &[String]) -> Result<(), PlansError> {
    verbs::run_accepted(project, args, &[], |c| c == 0)?;
    Ok(())
}

pub(super) fn base(verb: &str, project: &Path) -> Vec<String> {
    vec![
        verb.to_owned(),
        "--project".to_owned(),
        project.to_string_lossy().into_owned(),
    ]
}

/// Set a role's default host, model or effort.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn set_agent_defaults(project: &Path, body: &Value) -> Result<AgentDefaults, PlansError> {
    let f = object(body, &["role", "host", "model", "effort"])?;
    let role = f
        .get("role")
        .and_then(Value::as_str)
        .filter(|r| ROLES.contains(r))
        .ok_or(PlansError::Invalid)?;
    let mut args = base("agents", project);
    args.extend(["--role".to_owned(), role.to_owned()]);
    let mut named = false;
    for key in ["host", "model", "effort"] {
        if let Some(v) = f.get(key) {
            args.extend([format!("--{key}"), line(v)?]);
            named = true;
        }
    }
    if !named {
        return Err(PlansError::Invalid);
    }
    run(project, &args)?;
    agent_defaults(project)
}

/// Whether the project's catalog holds the entry at `key` that a new plan names in `field`; the
/// refusal says which keys it does hold.
fn in_catalog(site: &nightshift_infra::site::Site, field: &str, key: &str) -> Result<(), String> {
    use nightshift_infra::{catalog, plan_choice, profile};
    let of = |catalog: &str| plan_choice::pick(site, catalog, Some(key)).map(|_| ());
    match field {
        "contract" => of(catalog::PLAN_CONTRACTS),
        "itemTemplate" => of(catalog::PLAN_ITEMS),
        _ => profile::read(site, key).map(|_| ()),
    }
}

/// Start a plan named `name` from the template, on the plan contract and plan item template the
/// request names by their keys, each left out the one in use.
///
/// # Errors
/// The request is not one, a waiting plan has that name, no plugin, or the verb refused.
pub fn create(project: &Path, body: &Value) -> Result<Plan, PlansError> {
    let f = object(body, &["name", "contract", "itemTemplate", "profile"])?;
    let name = line(f.get("name").ok_or(PlansError::Invalid)?)?
        .trim()
        .to_owned();
    if name.is_empty() {
        return Err(PlansError::Invalid);
    }
    let site = site(project)?;
    if nightshift_infra::plans::titled(&site, &name).is_some() {
        return Err(PlansError::Refused(Some(format!(
            "a plan called {name} is waiting already; open that one, or give the new one another name"
        ))));
    }
    let mut args = base("plan-new", project);
    args.extend(["--name".to_owned(), name.clone()]);
    for (field, flag) in [
        ("contract", "--contract"),
        ("itemTemplate", "--item-template"),
        ("profile", "--profile"),
    ] {
        match f.get(field) {
            None | Some(Value::Null) => {}
            Some(v) => {
                let key = line(v)?;
                in_catalog(&site, field, &key).map_err(|why| PlansError::Refused(Some(why)))?;
                args.extend([flag.to_owned(), key]);
            }
        }
    }
    run(project, &args)?;
    plan(project, &key_of(&site, &name)?).map_err(|_| PlansError::Refused(None))
}

/// The key of the waiting plan just written under the title `name`.
fn key_of(site: &nightshift_infra::site::Site, name: &str) -> Result<String, PlansError> {
    nightshift_infra::plans::taking(site, name)
        .map(|w| w.key)
        .ok_or(PlansError::Refused(None))
}

/// What the verbs call the plan a person named `name` for something to go into. A new plan whose
/// name is another plan's folder is started first: by that name a verb would take the other one.
pub(super) fn destination(project: &Path, name: &str) -> Result<String, PlansError> {
    use nightshift_infra::plans::{taking, titled};
    let site = site(project)?;
    if titled(&site, name).is_some() || taking(&site, name).is_none() {
        return Ok(name.to_owned());
    }
    let mut args = base("plan-new", project);
    args.extend(["--name".to_owned(), name.to_owned()]);
    run(project, &args)?;
    key_of(&site, name)
}

/// What was done with a whole plan, or with where one of its items is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Managed {
    /// The plan is under this key now, or a second one is.
    Under(String),
    /// It is gone, and these drafts hold its open items.
    Deleted(Vec<String>),
    /// The item is in the plan with this key.
    Item(String),
}

/// Rename, duplicate or delete the waiting plan `key`, or move or copy one of its items into
/// another plan, by `ns plan` and `ns plan-item`.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn manage(project: &Path, key: &str, body: &Value) -> Result<Managed, PlansError> {
    let f = object(body, &["op", "name", "keepItems", "item", "to", "copy"])?;
    let word = |name: &str| {
        f.get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|w| !w.is_empty() && !w.contains(['\n', '\r']))
            .map(str::to_owned)
            .ok_or(PlansError::Invalid)
    };
    let flag = |name: &str| f.get(name).and_then(Value::as_bool).unwrap_or(false);
    let said = |args: &[String]| verbs::run_accepted(project, args, &[], |c| c == 0);
    let op = word("op")?;
    match op.as_str() {
        "rename" | "duplicate" => {
            let name = word("name")?;
            let mut args = base("plan", project);
            args.extend([op, key.to_owned(), "--to".to_owned(), name.clone()]);
            said(&args)?;
            Ok(Managed::Under(key_of(&site(project)?, &name)?))
        }
        "delete" => {
            let mut args = base("plan", project);
            args.extend([op, key.to_owned()]);
            if flag("keepItems") {
                args.push("--drafts".to_owned());
            }
            let kept = said(&args)?
                .lines()
                .filter_map(|l| l.strip_prefix("draft ")?.split(' ').next())
                .map(str::to_owned)
                .collect();
            Ok(Managed::Deleted(kept))
        }
        "item" => {
            let item = plan_edits::item(f, &assign_ids(project, key)?)?;
            let to = destination(project, &word("to")?)?;
            let mut args = base("plan-item", project);
            args.extend([item, "--from".to_owned(), key.to_owned()]);
            args.extend(["--to".to_owned(), to.clone()]);
            if flag("copy") {
                args.push("--copy".to_owned());
            }
            said(&args)?;
            Ok(Managed::Item(key_of(&site(project)?, &to)?))
        }
        _ => Err(PlansError::Invalid),
    }
}

/// What one line says of its agent, from its JSON form, in the words the line holds.
pub(super) fn assignment(v: &Value) -> Result<String, PlansError> {
    object(
        v,
        &["host", "model", "effort", "character", "skills", "unread"],
    )?;
    assignment_places::written_words(v).map_err(|_| PlansError::Invalid)
}

/// The words of each role line that the fields `builder`, `review` and `fallback` of `f` set;
/// empty for a line a null takes off.
pub(super) fn role_lines(f: &Map<String, Value>) -> Result<Vec<(Role, String)>, PlansError> {
    let mut out = Vec::new();
    if let Some(b) = f.get("builder") {
        let words = if b.is_null() {
            String::new()
        } else {
            assignment(b)?
        };
        out.push((Role::Builder, words));
    }
    if let Some(r) = f.get("review") {
        let words = match r {
            Value::Null => String::new(),
            Value::String(s) if s == "none" => s.clone(),
            other => assignment(other)?,
        };
        out.push((Role::Review, words));
    }
    if let Some(fb) = f.get("fallback") {
        let words = match fb {
            Value::Null => String::new(),
            Value::Array(entries) => entries
                .iter()
                .map(assignment)
                .collect::<Result<Vec<_>, _>>()?
                .join("; "),
            _ => return Err(PlansError::Invalid),
        };
        out.push((Role::Fallback, words));
    }
    Ok(out)
}

/// Name who does a plan item's work: its Builder, its review and its fallbacks; a null clears a line.
///
/// # Errors
/// No such plan, the request is not one, no plugin, or the verb refused.
pub fn assign(project: &Path, key: &str, item: &str, body: &Value) -> Result<Plan, PlansError> {
    if plans(project)?.iter().all(|p| p.key != key) {
        return Err(PlansError::Refused(None));
    }
    if !is_item_id(item) {
        return Err(PlansError::Invalid);
    }
    let f = object(body, &["builder", "review", "fallback"])?;
    if f.is_empty() {
        return Err(PlansError::Invalid);
    }
    let mut args = base("agents", project);
    args.extend([
        "--plan".to_owned(),
        key.to_owned(),
        "--item".to_owned(),
        item.to_owned(),
    ]);
    for (role, words) in role_lines(f)? {
        args.extend([format!("--{}", role.word()), words]);
    }
    run(project, &args)?;
    plan(project, key).map_err(|_| PlansError::Refused(None))
}

/// How many times the site lock is tried before the write is refused.
const LOCK_TRIES: u32 = 20;

/// The repositories a person chose for a project that holds several, by name; none for any other.
#[must_use]
pub fn repositories(project: &Path) -> Vec<String> {
    let Ok(site) = site(project) else {
        return Vec::new();
    };
    if work_target::work_mode(&site) != Some(WorkMode::Workspace) {
        return Vec::new();
    }
    match nightshift_infra::repositories::selected(&site) {
        Ok(all) => all.into_iter().map(|r| r.name).collect(),
        Err(why) => {
            eprintln!(
                "ns ui: the repositories of {} could not be read: {}",
                project.display(),
                why.join("; ")
            );
            Vec::new()
        }
    }
}

/// Give every item of the plan `key` that has none its id, with the plugin's own id assignment:
/// a fresh id no list, archive or receipt of the project uses, written under the site lock.
/// Items that carry an id keep it, and every other line stays as it was.
///
/// # Errors
/// No such plan, the lock is busy, no free id was found, or the plan cannot be written.
pub fn assign_ids(project: &Path, key: &str) -> Result<Plan, PlansError> {
    let file = list_file(project, key)?;
    if plan(project, key).is_err() {
        return Err(PlansError::NotFound);
    }
    let site = site(project)?;
    let _held = site
        .path("lock")
        .and_then(|l| nightshift_infra::lock::PidLock::acquire(&l, LOCK_TRIES))
        .ok_or(PlansError::Refused(None))?;
    // Read again under the lock: the list may have changed while the lock was awaited.
    let Some(markdown) = text(&file)? else {
        return Err(PlansError::NotFound);
    };
    let need = nightshift_domain::punch::items_without_id(&markdown);
    if need > 0 {
        let mut taken: Vec<String> = nightshift_domain::punch::item_ids(&markdown);
        let mut fresh = Vec::with_capacity(need);
        for _ in 0..need {
            let id = nightshift_infra::ids::fresh(&site, &taken).ok_or_else(|| {
                eprintln!(
                    "ns ui: no free item id was found for the plan {}",
                    file.display()
                );
                PlansError::Refused(None)
            })?;
            taken.push(id.clone());
            fresh.push(id);
        }
        let next = nightshift_domain::punch::assign_ids(&markdown, &fresh);
        nightshift_infra::write::replace(&file, &next)
            .map_err(|e| PlansError::NotSaved(format!("{}: {e}", file.display())))?;
    }
    plan(project, key)
}

/// What Start offers before it runs: the checkout's branch and the others it could work on, the
/// member settings the project keeps, and the coordinator default that names the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOptions {
    /// The branch the project's checkout is on; none outside a Git repository, on no branch, or in
    /// a project of several repositories.
    pub branch: Option<String>,
    /// The branches a start of the plan can work on.
    pub branches: Vec<String>,
    /// The names `ns start-shift --settings` takes.
    pub settings: Vec<String>,
    pub coordinator: records::RoleSeat,
    /// The project's plan room is open, and a shift never starts while it is.
    pub plan_room_open: bool,
}

/// The choices Start shows for the plan `key` of the project.
///
/// # Errors
/// The settings folder or the rules cannot be read.
pub fn start_options(project: &Path, key: &str) -> Result<StartOptions, PlansError> {
    let site = site(project)?;
    let list = text(&list_file(project, key)?)?.unwrap_or_default();
    let mut settings: Vec<String> =
        super::records::file_names(&folder(project, "settings")?, |n| {
            has_extension(n, "json") && !n.starts_with('.')
        })?
        .into_iter()
        .filter_map(|n| {
            Path::new(&n)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    settings.sort();
    let [coordinator, _, _] = agent_defaults(project)?.seats;
    let (branch, branches) = crate::verbs::start_preflight::branches(&site, &list);
    Ok(StartOptions {
        branch,
        branches,
        settings,
        coordinator,
        plan_room_open: nightshift_infra::plan_room::is_open(&site),
    })
}

/// Refuse an `id` no decision or notice can have, in words that name the open ones.
fn check_open_id(project: &Path, id: &str, notices: bool) -> Result<(), PlansError> {
    if is_item_id(id) {
        return Ok(());
    }
    let open: Vec<String> = all_decisions(project)?
        .iter()
        .filter(|d| d.notice == notices && !d.archived && d.state.is_open())
        .map(|d| fits::titled(&d.id, &d.title))
        .collect();
    let kind = if notices {
        fits::NOTICE
    } else {
        fits::DECISION
    };
    Err(PlansError::Refused(Some(kind.refusal(id, open))))
}

/// Answer the decision `id`.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn answer(project: &Path, id: &str, body: &Value) -> Result<Decision, PlansError> {
    let f = object(body, &["answer", "by", "note", "plan", "submission"])?;
    let answer = line(f.get("answer").ok_or(PlansError::Invalid)?)?;
    if answer != DISMISS && !ANSWERS.contains(&answer.as_str()) {
        return Err(PlansError::Invalid);
    }
    check_open_id(project, id, answer == DISMISS)?;
    let by = f
        .get("by")
        .map(line)
        .transpose()?
        .map(|b| b.trim().to_owned());
    // The person may write it on several lines; the verb keeps them as one.
    let note = f
        .get("note")
        .map(|n| n.as_str().map(str::to_owned).ok_or(PlansError::Invalid))
        .transpose()?;
    let plan_name = f
        .get("plan")
        .map(line)
        .transpose()?
        .map(|p| p.trim().to_owned());
    // The id a window gives one press of its button, so the same press sent twice counts once.
    let submission = f.get("submission").map(line).transpose()?;
    if by.as_deref() == Some("")
        || plan_name.as_deref() == Some("")
        || (answer == FOLLOW_UP && plan_name.is_none())
        || (answer == "answer" && note.as_deref().is_none_or(|n| n.trim().is_empty()))
        || submission.as_deref().is_some_and(|s| {
            s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(PlansError::Invalid);
    }
    let plan_name = plan_name
        .map(|name| destination(project, &name))
        .transpose()?;
    let mut args = base("decide", project);
    args.extend([id.to_owned(), answer]);
    for (flag, v) in [
        ("--by", by),
        ("--note", note),
        ("--plan", plan_name),
        ("--submission", submission),
    ] {
        if let Some(v) = v {
            args.extend([flag.to_owned(), v]);
        }
    }
    let lost = match verbs::run_accepted(project, &args, &[], |c| c == 0) {
        Ok(_) => false,
        Err(VerbError::Refused {
            code: Some(DECIDE_ANSWERED),
            ..
        }) => true,
        Err(e) => return Err(e.into()),
    };
    let decision = all_decisions(project)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(PlansError::Refused(None))?;
    if lost {
        return Err(PlansError::Answered(Box::new(decision)));
    }
    Ok(decision)
}

/// Set the priority or the tags of the decision `id`, answered or not; an empty value takes them
/// off.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn label(project: &Path, id: &str, body: &Value) -> Result<Decision, PlansError> {
    let f = object(body, &["priority", "tags"])?;
    if f.is_empty() {
        return Err(PlansError::Invalid);
    }
    check_open_id(project, id, false)?;
    let mut args = base("decide", project);
    args.extend([id.to_owned(), "label".to_owned()]);
    if let Some(priority) = f.get("priority") {
        args.extend(["--priority".to_owned(), line(priority)?]);
    }
    if let Some(tags) = f.get("tags") {
        args.extend(["--tags".to_owned(), super::drafts::words(tags)?]);
    }
    run(project, &args)?;
    all_decisions(project)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(PlansError::Refused(None))
}

/// One of the three settings that say how the owner is asked, and the file that states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskSetting {
    pub key: String,
    pub value: String,
    /// `shift`, `rules` or `built-in`.
    pub source: String,
}

/// The `ask-owner` flags for the changes `body` asks for: `mode`, `waitMinutes`, `onTimeout`
/// and each key of `unset`.
fn ask_owner_changes(body: &Value) -> Result<Vec<String>, PlansError> {
    let f = object(body, &["mode", "waitMinutes", "onTimeout", "unset"])?;
    let mut flags = Vec::new();
    for (key, flag) in [("mode", "--mode"), ("onTimeout", "--on-timeout")] {
        if let Some(v) = f.get(key) {
            flags.extend([flag.to_owned(), line(v)?]);
        }
    }
    if let Some(v) = f.get("waitMinutes") {
        let minutes = v.as_u64().filter(|m| *m > 0).ok_or(PlansError::Invalid)?;
        flags.extend(["--wait".to_owned(), minutes.to_string()]);
    }
    if let Some(v) = f.get("unset") {
        for key in v.as_array().ok_or(PlansError::Invalid)? {
            flags.extend(["--unset".to_owned(), line(key)?]);
        }
    }
    Ok(flags)
}

/// Record the person's click for each change `args` ask `ns ask-owner` for that reaches an armed
/// shift.
///
/// # Errors
/// They cannot be read, or the click could not be recorded.
pub fn note_clicks(project: &Path, args: &[String]) -> Result<(), PlansError> {
    let calls = crate::verbs::ask_owner_changes(args).map_err(|_| PlansError::Invalid)?;
    for call in calls {
        let asked = crate::verbs::owner_change(&call, project).map_err(|_| PlansError::Invalid)?;
        let Some(asked) = asked.filter(|a| !a.settled) else {
            continue;
        };
        let site = Site::open(project, None).map_err(|e| PlansError::Unreadable(e.to_string()))?;
        owner_request::clicked(&site, &asked.change, IN_THE_APP)
            .map_err(|e| PlansError::Unreadable(e.to_string()))?;
    }
    Ok(())
}

/// How the owner is asked about a parked decision, for the project or for the shift named, after
/// the changes `body` asks for, when it asks for any: `mode`, `waitMinutes`, `onTimeout`, and
/// `unset`, the keys to hand back to the next source.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn ask_owner(
    project: &Path,
    live_name: Option<&str>,
    body: Option<&Value>,
) -> Result<Vec<AskSetting>, PlansError> {
    let mut args = base("ask-owner", project);
    if let Some(shift) = live_name {
        args.extend(["--shift".to_owned(), shift.to_owned()]);
    }
    if let Some(body) = body {
        args.extend(ask_owner_changes(body)?);
        note_clicks(project, &args[1..])?;
    }
    let out = verbs::run_accepted(project, &args, &[], |c| c == 0).map_err(|e| match e {
        // The verb's own usage refusal is the request's fault, not the records'.
        VerbError::Refused { code: Some(1), .. } if body.is_some() => PlansError::Invalid,
        other => other.into(),
    })?;
    let settings: Vec<AskSetting> = out
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, ' ');
            Some(AskSetting {
                key: parts.next()?.to_owned(),
                value: parts.next()?.to_owned(),
                source: parts.next()?.to_owned(),
            })
        })
        .collect();
    if settings.is_empty() {
        return Err(PlansError::Refused(None));
    }
    Ok(settings)
}

/// What a shift's log says of a setting changed on a screen.
pub(crate) const IN_THE_APP: &str = "changed in the app";

/// Whether merged Builder worktrees are removed by themselves, and who says so, for the project or
/// the run named, after the change `body` asks for, when it asks for one: `autoRemoveMerged`, true
/// or false, or null to hand it back to the next source.
///
/// # Errors
/// The request is not one, or the rules cannot be read or written.
pub fn worktrees(
    project: &Path,
    run_name: Option<&str>,
    body: Option<&Value>,
) -> Result<(bool, StatedBy), PlansError> {
    let refused = |why: String| PlansError::Refused(Some(why));
    let workspace = workspace_root(project).map_err(|_| PlansError::NotFound)?;
    let site = Site::open(&workspace, run_name.map(str::to_owned))
        .map_err(|e| PlansError::Unreadable(e.to_string()))?;
    let rule = worktree_cleanup::rule();
    let scope = if run_name.is_some() {
        Scope::Shift
    } else {
        Scope::Project
    };
    if let Some(body) = body {
        let value = match object(body, &["autoRemoveMerged"])?.get("autoRemoveMerged") {
            Some(Value::Bool(on)) => Some(on.to_string()),
            Some(Value::Null) => None,
            _ => return Err(PlansError::Invalid),
        };
        rule_change::change(&site, &rule, value.as_deref(), scope, IN_THE_APP).map_err(refused)?;
    }
    if scope == Scope::Project {
        // The project's own file answers, whatever run happens to be selected.
        let held = rule_change::preview(&site, &rule, None, scope).map_err(refused)?;
        return Ok(match held.old.as_ref().and_then(Value::as_bool) {
            Some(on) => (on, StatedBy::Project),
            None => (true, StatedBy::Nobody),
        });
    }
    let by = rule_change::stated_by(&site, &rule).map_err(PlansError::Unreadable)?;
    let on = worktree_cleanup::enabled(&site).map_err(PlansError::Unreadable)?;
    Ok((on, by))
}

/// The settings of the project, of one waiting plan or of one shift, after the change `body` asks
/// for, when it asks for one: `name`, the setting's full name, and either `value`, its new value,
/// or `reset` true, which takes the place's own value off so the next one answers.
///
/// # Errors
/// The request is not one, the plan is not there, the change was refused, or the rules cannot be
/// read.
pub fn settings(
    project: &Path,
    place: &settings_view::Place,
    body: Option<&Value>,
) -> Result<settings_view::View, PlansError> {
    let workspace = workspace_root(project).map_err(|_| PlansError::NotFound)?;
    let site = Site::open(&workspace, None).map_err(|e| PlansError::Unreadable(e.to_string()))?;
    if let settings_view::Place::Plan(key) = place {
        if nightshift_infra::plans::find(&site, key).is_none() {
            return Err(PlansError::NotFound);
        }
    }
    if let Some(body) = body {
        let f = object(body, &["name", "value", "reset"])?;
        let name = f
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            .ok_or(PlansError::Invalid)?;
        let value = match (f.get("reset"), f.get("value")) {
            (Some(Value::Bool(true)), None) => None,
            (None | Some(Value::Bool(false)), Some(value)) => Some(value),
            _ => return Err(PlansError::Invalid),
        };
        settings_view::change(&site, place, name.trim(), value, IN_THE_APP)
            .map_err(|why| PlansError::Refused(Some(why)))?;
    }
    settings_view::view(&site, place).map_err(PlansError::Unreadable)
}
