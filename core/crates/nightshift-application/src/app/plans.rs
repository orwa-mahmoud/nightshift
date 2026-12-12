//! A project's waiting plans, its open decisions, the role defaults and the shipped contract
//! template, and the changes a person makes to them, which go through the plugin's own verbs.

use std::path::Path;

use serde_json::{Map, Value};

use nightshift_domain::layout::{LAYOUT_VERSION, STATE_FOLDER};
use nightshift_domain::naming::slug;
use nightshift_domain::plan_records::{self as records, Decision, Plan};

use super::records::{folder_names, has_extension, layout, text, RunError};
use super::verbs::{self, VerbError};

/// The folders a walk for decisions and receipts does not enter: other checkouts, a shift's own
/// process files, helpers' copies and the receipts repository.
const SKIPPED: [&str; 4] = ["run", "worktrees", "helpers", ".git"];
/// The answers `ns decide` takes.
const ANSWERS: [&str; 4] = ["approve", "reject", "follow-up", "ignore"];
const ROLES: [&str; 3] = ["coordinator", "helper", "reviewer"];
/// The folder name, below any run or the project inbox, that holds parked decisions.
const DECISIONS_DIR: &str = "inbox/decisions";
/// The folder name that holds a run's receipts.
const RECEIPTS_DIR: &str = "receipts";
/// An open decision's status.
const OPEN: &str = "open";

/// Why a plans operation did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlansError {
    /// No such plan or decision.
    NotFound,
    /// The request cannot be done as asked.
    Invalid,
    /// No plugin copy is installed.
    PluginMissing,
    /// The plugin's verb refused.
    Refused,
    /// The records cannot be read; the message names the file.
    Unreadable(String),
}

impl From<RunError> for PlansError {
    fn from(e: RunError) -> Self {
        match e {
            RunError::NotFound => Self::NotFound,
            RunError::Unreadable(why) => Self::Unreadable(why),
        }
    }
}

impl From<VerbError> for PlansError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::PluginMissing => Self::PluginMissing,
            VerbError::Refused { .. } => Self::Refused,
        }
    }
}

fn folder(project: &Path, key: &str) -> Result<std::path::PathBuf, PlansError> {
    let table = layout()?;
    let rel = table
        .path_at(LAYOUT_VERSION, key)
        .ok_or_else(|| PlansError::Unreadable(format!("the layout keeps no {key}")))?;
    Ok(project.join(STATE_FOLDER).join(rel))
}

/// Every waiting plan, by key, each with its record.
///
/// # Errors
/// The plan files cannot be read.
pub fn plans(project: &Path) -> Result<Vec<Plan>, PlansError> {
    let dir = folder(project, "plans")?;
    let records_dir = folder(project, "plan-records")?;
    let mut out = Vec::new();
    for name in super::records::file_names(&dir, |n| has_extension(n, "md") && !n.starts_with('.'))?
    {
        let key = Path::new(&name)
            .file_stem()
            .map_or_else(String::new, |k| k.to_string_lossy().into_owned());
        let Some(markdown) = text(&dir.join(&name))? else {
            continue;
        };
        let record = text(&records_dir.join(&name))?;
        out.push(records::plan(&key, &markdown, record));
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

/// Every parked decision, each linked to the receipt its shift filed for its item, by id.
///
/// # Errors
/// The records cannot be read.
pub fn all_decisions(project: &Path) -> Result<Vec<Decision>, PlansError> {
    let root = project.join(STATE_FOLDER);
    let mut paths = Vec::new();
    walk(&root, "", &mut paths)?;
    let mut decisions = Vec::new();
    let mut receipts = Vec::new();
    for path in paths {
        let (dir, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        if dir == DECISIONS_DIR || dir.ends_with(&format!("/{DECISIONS_DIR}")) {
            if let Some(markdown) = text(&root.join(&path))? {
                decisions.extend(records::decision(&path, &markdown));
            }
        } else if dir.ends_with(&format!("/{RECEIPTS_DIR}")) && file != "README.md" {
            if let Some(id) = records::receipt_item_id(file) {
                receipts.push((id, path.clone()));
            }
        }
    }
    for d in &mut decisions {
        d.receipt = records::linked_receipt(d, &receipts);
    }
    decisions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(decisions)
}

/// The open decisions a person answers; notices are not questions.
///
/// # Errors
/// The records cannot be read.
pub fn decisions(project: &Path) -> Result<Vec<Decision>, PlansError> {
    Ok(all_decisions(project)?
        .into_iter()
        .filter(|d| d.status == OPEN && !d.notice)
        .collect())
}

/// The role defaults in the project's rules.
///
/// # Errors
/// The rules file cannot be read.
pub fn workers(project: &Path) -> Result<[records::RoleSeat; 3], PlansError> {
    let rules = folder(project, "rules")?;
    Ok(records::role_defaults(text(&rules)?.as_deref()))
}

/// The shipped punch-list template of the installed plugin; `None` without one.
///
/// # Errors
/// The template is there but cannot be read.
pub fn template() -> Result<Option<String>, PlansError> {
    let Some(installed) = super::plugin::locate() else {
        return Ok(None);
    };
    Ok(text(
        &installed
            .root
            .join(nightshift_infra::plugin::PUNCH_LIST_TEMPLATE),
    )?)
}

fn object<'a>(body: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>, PlansError> {
    let fields = body.as_object().ok_or(PlansError::Invalid)?;
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(PlansError::Invalid);
    }
    Ok(fields)
}

/// One line of text, no line break in it.
fn line(v: &Value) -> Result<String, PlansError> {
    match v {
        Value::String(s) if !s.contains(['\n', '\r']) => Ok(s.clone()),
        _ => Err(PlansError::Invalid),
    }
}

fn is_item_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn run(project: &Path, args: &[String]) -> Result<(), PlansError> {
    verbs::run_accepted(project, args, &[], |c| c == 0)?;
    Ok(())
}

fn base(verb: &str, project: &Path) -> Vec<String> {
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
pub fn set_workers(project: &Path, body: &Value) -> Result<[records::RoleSeat; 3], PlansError> {
    let f = object(body, &["role", "host", "model", "effort"])?;
    let role = f
        .get("role")
        .and_then(Value::as_str)
        .filter(|r| ROLES.contains(r))
        .ok_or(PlansError::Invalid)?;
    let mut args = base("workers", project);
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
    workers(project)
}

/// Start a plan named `name` from the shipped template.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn create(project: &Path, body: &Value) -> Result<Plan, PlansError> {
    let f = object(body, &["name"])?;
    let name = line(f.get("name").ok_or(PlansError::Invalid)?)?
        .trim()
        .to_owned();
    if name.is_empty() {
        return Err(PlansError::Invalid);
    }
    let mut args = base("plan-new", project);
    args.extend(["--name".to_owned(), name.clone()]);
    run(project, &args)?;
    plan(project, &slug(&name)).map_err(|_| PlansError::Refused)
}

/// A seat from its JSON form: a host, a model, and an effort only with a model.
fn seat(v: &Value) -> Result<String, PlansError> {
    let f = object(v, &["host", "model", "effort"])?;
    let part = |k: &str| match f.get(k) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(PlansError::Invalid),
    };
    let host = part("host")?.ok_or(PlansError::Invalid)?;
    let (model, effort) = (part("model")?, part("effort")?);
    if effort.is_some() && model.is_none() {
        return Err(PlansError::Invalid);
    }
    let mut out = host;
    if let Some(m) = model {
        out.push_str(" model ");
        out.push_str(&m);
    }
    if let Some(e) = effort {
        out.push_str(" effort ");
        out.push_str(&e);
    }
    Ok(out)
}

/// Name who does a plan item's work: its worker, its review and its fallbacks; a null clears a line.
///
/// # Errors
/// No such plan, the request is not one, no plugin, or the verb refused.
pub fn assign(project: &Path, key: &str, item: &str, body: &Value) -> Result<Plan, PlansError> {
    let target = plans(project)?
        .into_iter()
        .find(|p| p.key == key)
        .ok_or(PlansError::Refused)?;
    if !is_item_id(item) {
        return Err(PlansError::Invalid);
    }
    let f = object(body, &["worker", "review", "fallback"])?;
    if f.is_empty() {
        return Err(PlansError::Invalid);
    }
    let mut args = base("workers", project);
    args.extend([
        "--plan".to_owned(),
        target.name,
        "--item".to_owned(),
        item.to_owned(),
    ]);
    if let Some(w) = f.get("worker") {
        args.extend([
            "--worker".to_owned(),
            if w.is_null() { String::new() } else { seat(w)? },
        ]);
    }
    if let Some(r) = f.get("review") {
        let spec = match r {
            Value::Null => String::new(),
            Value::String(s) if s == "none" => s.clone(),
            other => seat(other)?,
        };
        args.extend(["--review".to_owned(), spec]);
    }
    if let Some(fb) = f.get("fallback") {
        let spec = match fb {
            Value::Null => String::new(),
            Value::Array(seats) => seats
                .iter()
                .map(seat)
                .collect::<Result<Vec<_>, _>>()?
                .join("; "),
            _ => return Err(PlansError::Invalid),
        };
        args.extend(["--fallback".to_owned(), spec]);
    }
    run(project, &args)?;
    plan(project, key).map_err(|_| PlansError::Refused)
}

/// Answer the decision `id`.
///
/// # Errors
/// The request is not one, no plugin, or the verb refused.
pub fn answer(project: &Path, id: &str, body: &Value) -> Result<Decision, PlansError> {
    if !is_item_id(id) {
        return Err(PlansError::Invalid);
    }
    let f = object(body, &["answer", "by", "note", "plan"])?;
    let answer = line(f.get("answer").ok_or(PlansError::Invalid)?)?;
    if !ANSWERS.contains(&answer.as_str()) {
        return Err(PlansError::Invalid);
    }
    let by = f
        .get("by")
        .map(line)
        .transpose()?
        .map(|b| b.trim().to_owned());
    let note = f.get("note").map(line).transpose()?;
    let plan_name = f
        .get("plan")
        .map(line)
        .transpose()?
        .map(|p| p.trim().to_owned());
    if by.as_deref() == Some("")
        || plan_name.as_deref() == Some("")
        || (answer == "follow-up" && plan_name.is_none())
    {
        return Err(PlansError::Invalid);
    }
    let mut args = base("decide", project);
    args.extend([id.to_owned(), answer]);
    for (flag, v) in [("--by", by), ("--note", note), ("--plan", plan_name)] {
        if let Some(v) = v {
            args.extend([flag.to_owned(), v]);
        }
    }
    run(project, &args)?;
    all_decisions(project)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or(PlansError::Refused)
}
