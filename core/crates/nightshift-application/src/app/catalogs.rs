//! The catalogs page: every catalog as its tree from the three places it is read from, one entry
//! open with its text, and each change, made by `ns catalog` so the files are written by the
//! same code a person's command would run.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::project::paths::home_text;
use crate::project::site::Site;
use crate::rules::catalog::{self, for_all, hides, Problem, Readers, Scope, Source, Survey};
use crate::rules::rule_values::path_base;
use nightshift_domain::catalog as cat;

use super::contract::value;
use super::plugin::NoCopy;
use super::verbs::{self, VerbError};
use super::{plugin, records};

/// Why a catalog request was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogsError {
    /// No such catalog or entry.
    NotFound,
    /// The request is not one; the words say what is wrong with it.
    Invalid(String),
    /// No copy of the plugin can answer it.
    NoCopy(NoCopy),
    /// The command refused: the kind its verdict names, and its words.
    Refused { reason: String, detail: String },
    /// The text fails its catalog's check: each problem with its line.
    Broken(Vec<(Option<usize>, String)>),
    /// A file cannot be read or written; the message names it.
    Unreadable(String),
}

fn source_of(label: &str) -> &'static str {
    match label {
        "plugin" => value("CATALOG_SOURCES", "shipped"),
        "user" => value("CATALOG_SOURCES", "person"),
        "project" => value("CATALOG_SOURCES", "team"),
        _ => value("CATALOG_SOURCES", "folder"),
    }
}

fn sources_of(labels: &str) -> Vec<&'static str> {
    labels
        .split(", ")
        .filter(|l| !l.is_empty())
        .map(source_of)
        .collect()
}

fn hidden_for(s: &Survey, key: &str) -> Vec<&'static str> {
    [
        (&s.hidden_team, Scope::Team),
        (&s.hidden_person, Scope::Person),
    ]
    .into_iter()
    .filter(|(list, _)| hides(list, key))
    .map(|(_, scope)| scope.word())
    .collect()
}

/// Where `file` is, from the project when there is one; with none, its whole path.
fn located(project: Option<&Path>, file: &Path) -> String {
    records::relative(project.unwrap_or_else(|| Path::new("")), file)
}

fn entry_json(
    project: Option<&Path>,
    s: &Survey,
    rule: &str,
    e: &catalog::Entry,
    text: &str,
) -> Value {
    let folder = source_of(&e.source) == value("CATALOG_SOURCES", "folder");
    json!({
        "key": e.key,
        "title": e.title,
        "description": e.description,
        "when": cat::opening(text),
        "facts": cat::facts(text, rule)
            .into_iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect::<Vec<_>>(),
        "source": source_of(&e.source),
        "sourceLabel": folder.then(|| e.source.clone()),
        "forAll": s.source_of(e).is_some_and(|source| source.readers == Readers::EveryProject),
        "replaced": sources_of(&e.replaced),
        "hiddenFor": hidden_for(s, &e.key),
        "location": located(project, &e.file),
    })
}

fn problem_json(project: Option<&Path>, p: &Problem) -> Value {
    json!({
        "key": p.entry.as_ref().map(|(key, _)| key),
        "source": p.entry.as_ref().map(|(_, label)| source_of(label)),
        "location": p.file.as_ref().map(|f| located(project, f)),
        "line": p.line,
        "text": p.text,
    })
}

fn catalog_json(project: Option<&Path>, name: &str, s: &Survey) -> Value {
    let Some(row) = catalog::row(name) else {
        return Value::Null;
    };
    let rule = &row.rule;
    let held_by = |key: &str| {
        s.folders
            .iter()
            .find(|f| f.0 == key)
            .map_or_default(|f| f.1.iter().map(|l| source_of(l)).collect::<Vec<_>>())
    };
    json!({
        "name": name,
        "factNames": cat::fact_names(rule),
        "ordered": row.order == "listed",
        "ready": rule == "shift",
        "entries": s.tree.entries.iter().map(|e| {
            let text = crate::system::fs::read_to_string(&e.file).unwrap_or_default();
            entry_json(project, s, rule, e, &text)
        }).collect::<Vec<_>>(),
        "groups": s.tree.groups.iter().map(|g| json!({
            "key": g.key,
            "title": g.title,
            "description": g.description,
            "source": source_of(&g.source),
            "heldBy": held_by(&g.key),
            "hiddenFor": hidden_for(s, &g.key),
        })).collect::<Vec<_>>(),
        "problems": s.problems.iter().map(|p| problem_json(project, p)).collect::<Vec<_>>(),
    })
}

/// The plugin root the catalogs are read from, and the project's site when a project is named.
/// With none, the catalogs are the ones every project reads: shipped, and the person's own.
fn ground(project: Option<&Path>) -> Result<(PathBuf, Option<Site>), CatalogsError> {
    let installed = plugin::found().map_err(CatalogsError::NoCopy)?;
    Ok((
        installed.root,
        project
            .and_then(|p| Site::open(p, None).ok())
            .map(|site| site.of_project()),
    ))
}

/// Every catalog as its tree: for `project`, with its team's entries and its rules' folders; with
/// none, the entries every project reads.
///
/// # Errors
/// No plugin copy is installed.
pub fn all(project: Option<&Path>) -> Result<Value, CatalogsError> {
    let (root, site) = ground(project)?;
    let catalogs: Vec<Value> = catalog::names()
        .iter()
        .map(|name| catalog_json(project, name, &catalog::survey(&root, site.as_ref(), name)))
        .collect();
    Ok(json!({ "catalogs": catalogs }))
}

/// One folder the settings name: the entries it has in force, and what its files get wrong.
fn folder_json(project: Option<&Path>, s: &Survey, source: &Source) -> Value {
    let holds = |file: &Path| file.starts_with(&source.dir);
    json!({
        "folder": source.label,
        "standing": source.standing().key(),
        "entries": s.tree.entries.iter()
            .filter(|e| e.source == source.label && holds(&e.file))
            .map(|e| json!({ "key": e.key, "title": e.title, "description": e.description }))
            .collect::<Vec<_>>(),
        "problems": s.problems.iter()
            .filter(|p| p.file.as_deref().is_some_and(holds))
            .map(|p| problem_json(project, p))
            .collect::<Vec<_>>(),
    })
}

/// What a project's rules, or with none the person's settings for every project, add to the catalog
/// `name`: the folders of more entries, the first to answer first, and the file a new entry starts
/// from.
///
/// # Errors
/// No such catalog, no plugin copy is installed, or the person's settings cannot be read.
pub fn folders(project: Option<&Path>, name: &str) -> Result<Value, CatalogsError> {
    catalog::row(name).ok_or(CatalogsError::NotFound)?;
    let (root, site) = ground(project)?;
    let site = site.as_ref();
    let s = catalog::survey(&root, site, name);
    let rule = |field: &str| project.map(|_| catalog::setting_name(site, name, field));
    let (template, from) = match site {
        Some(site) => (
            catalog::setting(Some(site), name, "template").map(|(_, file)| file),
            path_base(site, &catalog::setting_name(Some(site), name, "paths")),
        ),
        None => (
            for_all::read(name)
                .map_err(CatalogsError::Unreadable)?
                .template,
            home_text().into(),
        ),
    };
    let found = catalog::template(&root, site, name).is_some_and(|file| file.holds_file());
    Ok(json!({
        "setting": rule("paths"),
        "from": from.display().to_string(),
        "folders": s.sources.iter()
            .rev()
            .filter(|source| source.report && (source.readers == Readers::EveryProject) == site.is_none())
            .map(|source| folder_json(project, &s, source))
            .collect::<Vec<_>>(),
        "template": { "setting": rule("template"), "file": template, "found": found },
    }))
}

/// Sets what the person adds to the catalog `name` in every project, as a `CatalogFoldersChange` says
/// it: `paths`, every folder, or `template`, the file or `null` for the ready-made one. Answers what
/// [`folders`] answers then.
///
/// # Errors
/// No such catalog, the request is not one, or a path that cannot be used in every project.
pub fn set_folders(name: &str, body: &Value) -> Result<Value, CatalogsError> {
    catalog::row(name).ok_or(CatalogsError::NotFound)?;
    let fields = body
        .as_object()
        .filter(|f| {
            !f.is_empty()
                && f.keys()
                    .all(|k| ["paths", "template"].contains(&k.as_str()))
        })
        .ok_or_else(|| CatalogsError::Invalid("the change names paths or a template".into()))?;
    let paths = match fields.get("paths") {
        None => None,
        Some(list) => Some(
            serde_json::from_value::<Vec<String>>(list.clone())
                .map_err(|_| CatalogsError::Invalid("paths is a list of folders".into()))?,
        ),
    };
    let template = match fields.get("template") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(file)) => Some(Some(file.trim().to_owned()).filter(|f| !f.is_empty())),
        Some(_) => return invalid("template is a file, or null for the ready-made one"),
    };
    for_all::change(name, |set| {
        if let Some(paths) = paths {
            set.paths = paths;
        }
        if let Some(template) = template {
            set.template = template;
        }
    })
    .map_err(refused)?;
    folders(None, name)
}

fn refused(detail: String) -> CatalogsError {
    CatalogsError::Refused {
        reason: value("CATALOG_REFUSALS", "refused").to_owned(),
        detail,
    }
}

/// One entry, open: the entry in force at `key` with its text, or a broken one with what its
/// text gets wrong.
///
/// # Errors
/// No such catalog or entry, no plugin, or the entry's file cannot be read.
pub fn entry(project: Option<&Path>, name: &str, key: &str) -> Result<Value, CatalogsError> {
    let row = catalog::row(name).ok_or(CatalogsError::NotFound)?;
    let (root, site) = ground(project)?;
    let s = catalog::survey(&root, site.as_ref(), name);
    let read = |file: &Path| {
        crate::system::fs::read_to_string(file)
            .map_err(|e| CatalogsError::Unreadable(format!("{}: {e}", file.display())))
    };
    if let Some(e) = s.tree.entries.iter().find(|e| e.key == key) {
        let text = read(&e.file)?;
        return Ok(json!({
            "catalog": name,
            "entry": entry_json(project, &s, &row.rule, e, &text),
            "text": text,
            "problems": [],
        }));
    }
    // A broken entry is not in the tree; it opens from the file its problems name.
    let broken: Vec<&Problem> = s
        .problems
        .iter()
        .filter(|p| p.entry.as_ref().is_some_and(|(k, _)| k == key))
        .collect();
    let first = broken.first().ok_or(CatalogsError::NotFound)?;
    let (file, label) = match (&first.file, &first.entry) {
        (Some(file), Some((_, label))) => (file.clone(), label.clone()),
        _ => return Err(CatalogsError::NotFound),
    };
    let text = read(&file)?;
    let (title, description) = cat::heading(&text).unwrap_or_default();
    let stand_in = catalog::Entry {
        key: key.to_owned(),
        title: if title.is_empty() {
            key.to_owned()
        } else {
            title
        },
        description,
        source: label,
        replaced: String::new(),
        file,
    };
    Ok(json!({
        "catalog": name,
        "entry": entry_json(project, &s, &row.rule, &stand_in, &text),
        "text": text,
        "problems": broken.iter().map(|p| problem_json(project, p)).collect::<Vec<_>>(),
    }))
}

fn invalid<T>(why: impl Into<String>) -> Result<T, CatalogsError> {
    Err(CatalogsError::Invalid(why.into()))
}

/// A field of the change as one line of text; absent is `None`.
fn line(f: &Map<String, Value>, name: &str) -> Result<Option<String>, CatalogsError> {
    match f.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.contains(['\n', '\r']) => Ok(Some(s.clone())),
        Some(_) => invalid(format!("{name} must be one line of text")),
    }
}

/// As [`line`], for a field the change cannot do without.
fn need(f: &Map<String, Value>, name: &str) -> Result<String, CatalogsError> {
    line(f, name)?.ok_or_else(|| CatalogsError::Invalid(format!("{name} is required")))
}

/// What a change is made to, as the command's arguments: the keys an order lists, else one key.
fn target(f: &Map<String, Value>, action: &str) -> Result<[String; 2], CatalogsError> {
    if action != value("CATALOG_ACTIONS", "order") {
        return Ok(["--key".to_owned(), need(f, "key")?]);
    }
    let keys = f
        .get("keys")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
        .ok_or_else(|| CatalogsError::Invalid("an order carries its keys".into()))?;
    Ok(["--keys".to_owned(), keys.join(",")])
}

/// The command's arguments for one change, and the entry text a save carries.
fn arguments(
    project: Option<&Path>,
    name: &str,
    body: &Value,
) -> Result<(Vec<String>, Option<String>), CatalogsError> {
    const FIELDS: [&str; 11] = [
        "action",
        "scope",
        "key",
        "keys",
        "to",
        "folder",
        "title",
        "description",
        "facts",
        "text",
        "plan",
    ];
    let f = body
        .as_object()
        .filter(|f| f.keys().all(|k| FIELDS.contains(&k.as_str())))
        .ok_or_else(|| CatalogsError::Invalid("the change is not one this page makes".into()))?;
    let action = need(f, "action")?;
    if !super::contract::values("CATALOG_ACTIONS").contains(&action.as_str()) {
        return invalid(format!("{action} is not a change to a catalog"));
    }
    let scope = need(f, "scope")?;
    match Scope::named(&scope) {
        None => return invalid(format!("{scope} is not a scope")),
        Some(Scope::Team) if project.is_none() => {
            return invalid("the team's catalog belongs to a project: name the project");
        }
        Some(_) => {}
    }
    let mut args: Vec<String> = ["catalog", &action, "--catalog", name, "--for", &scope]
        .map(str::to_owned)
        .into();
    args.extend(target(f, &action)?);
    if let Some(p) = project {
        args.extend(["--project".to_owned(), p.to_string_lossy().into_owned()]);
    }
    for (field, flag) in [
        ("to", "--to"),
        ("title", "--title"),
        ("description", "--description"),
        ("plan", "--plan"),
    ] {
        if let Some(v) = line(f, field)? {
            args.extend([flag.to_owned(), v]);
        }
    }
    match f.get("folder") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => args.push("--folder".to_owned()),
        Some(_) => return invalid("folder must be true or false"),
    }
    if let Some(facts) = f.get("facts") {
        let facts = facts
            .as_object()
            .ok_or_else(|| CatalogsError::Invalid("facts must name each fact's value".into()))?;
        for (fact, v) in facts {
            let v = v
                .as_str()
                .filter(|v| !v.contains(['\n', '\r']) && !fact.contains('='))
                .ok_or_else(|| {
                    CatalogsError::Invalid(format!("the fact {fact} must be one line of text"))
                })?;
            args.extend(["--set".to_owned(), format!("{fact}={v}")]);
        }
    }
    let text = match f.get("text") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return invalid("text must be text"),
    };
    if action == value("CATALOG_ACTIONS", "save") && text.is_none() {
        return invalid("a save carries the entry's text");
    }
    Ok((args, text))
}

/// A private file holding `text`, for the command to read; the caller removes it.
fn draft(text: &str) -> Result<PathBuf, CatalogsError> {
    let nanos = crate::system::clock::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let file = crate::system::env::temp_dir().join(format!(
        "nightshift-catalog-draft-{}-{nanos}.md",
        crate::system::env::process_id()
    ));
    crate::system::write::replace_private(&file, text)
        .map_err(|e| CatalogsError::Unreadable(format!("{}: {e}", file.display())))?;
    Ok(file)
}

/// What the command's output means, by its exit code.
fn outcome(ran: &verbs::Ran) -> Result<Value, CatalogsError> {
    let lines = || ran.stdout.lines();
    match ran.code {
        Some(0) => Ok(json!({
            "said": lines()
                .find(|l| l.starts_with("wrote ") || l.starts_with("removed ") || l.starts_with("moved ") || l.starts_with("hidden ") || l.starts_with("shown ") || l.starts_with("added "))
                .or_else(|| lines().rfind(|l| !l.starts_with("workspace ")))
                .unwrap_or_default(),
        })),
        Some(2) => Err(CatalogsError::Refused {
            reason: value("CATALOG_REFUSALS", "missing").to_owned(),
            detail: ran.stderr.trim().to_owned(),
        }),
        Some(3) => Err(CatalogsError::Broken(
            lines()
                .filter_map(|l| l.strip_prefix("problem\t"))
                .filter_map(|l| l.split_once('\t'))
                .map(|(n, what)| (n.parse().ok(), what.to_owned()))
                .collect(),
        )),
        code => {
            let verdict = lines()
                .find_map(|l| l.strip_prefix("refuse "))
                .and_then(|l| l.split_once(' '));
            let known = super::contract::values("CATALOG_REFUSALS");
            let (reason, detail) = match verdict {
                Some((kind, why)) if known.contains(&kind) => (kind, why.to_owned()),
                _ => (
                    value("CATALOG_REFUSALS", "refused"),
                    ran.stderr.trim().to_owned(),
                ),
            };
            eprintln!(
                "ns ui: ns catalog refused (exit {}): {}",
                code.map_or_else(|| "signal".to_owned(), |c| c.to_string()),
                ran.stderr.trim()
            );
            Err(CatalogsError::Refused {
                reason: reason.to_owned(),
                detail,
            })
        }
    }
}

/// What still uses the version before the one `body` saved. `None` when it saved no profile, or nothing
/// uses an older one.
fn uses_old(project: Option<&Path>, name: &str, body: &Value) -> Option<Value> {
    let action = body.get("action").and_then(Value::as_str);
    if name != crate::rules::profile::PROFILES || action != Some(value("CATALOG_ACTIONS", "save")) {
        return None;
    }
    let key = body.get("key").and_then(Value::as_str)?;
    let uses = crate::rules::profile_review::uses_old(key, project, project.is_none())
        .inspect_err(|why| eprintln!("ns ui: what uses the profile {key} was not read: {why}"))
        .ok()?;
    uses.any().then(|| uses.json())
}

/// Make one change to the catalog `name` through `ns catalog`.
///
/// # Errors
/// No such catalog, the request is not one, no plugin, the command refused, or the text fails
/// its check.
pub fn change(project: Option<&Path>, name: &str, body: &Value) -> Result<Value, CatalogsError> {
    catalog::row(name).ok_or(CatalogsError::NotFound)?;
    let (mut args, text) = arguments(project, name, body)?;
    // With no project the command runs from the plugin's folder, and writes only the person's own.
    let cwd = match project {
        Some(p) => p.to_path_buf(),
        None => plugin::found().map_err(CatalogsError::NoCopy)?.root,
    };
    let held = text.as_deref().map(draft).transpose()?;
    if let Some(file) = &held {
        args.extend(["--from".to_owned(), file.to_string_lossy().into_owned()]);
    }
    let ran = verbs::run(&cwd, &args, &[]);
    if let Some(file) = &held {
        if let Err(e) = crate::system::fs::remove_file(file) {
            eprintln!("ns ui: the draft {} was not removed: {e}", file.display());
        }
    }
    match ran {
        Ok(ran) => {
            let mut result = outcome(&ran)?;
            if let Some(uses) = uses_old(project, name, body) {
                result["usesOld"] = uses;
            }
            Ok(result)
        }
        Err(VerbError::NoCopy(why)) => Err(CatalogsError::NoCopy(why)),
        Err(VerbError::Refused { stderr, .. }) => Err(CatalogsError::Refused {
            reason: value("CATALOG_REFUSALS", "refused").to_owned(),
            detail: stderr,
        }),
    }
}
