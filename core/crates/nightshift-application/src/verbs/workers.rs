//! `ns workers`: who does the work, on a project and on one item.
//!
//! With no role and no item it prints the three project defaults; `--role` with `--host`,
//! `--model` or `--effort` sets one default in the rules file, refused while a shift is armed;
//! `--item` with `--plan` or `--run` prints that item's Worker, Review and Fallback lines, and
//! with `--worker`, `--review` or `--fallback` sets them. Exit 0 done, 1 usage or not written,
//! 2 refused.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shift_dir, shift_name_ok, shifts};
use nightshift_domain::worker_seats::{self, Role};
use nightshift_infra::hosts::{known, worker_name_ok};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use serde_json::{Map, Value};

const ROLES: [&str; 3] = ["coordinator", "helper", "reviewer"];

/// The key under the rules' `agents` block that holds the defaults of `role`, a role this verb
/// takes: the Builder's for `helper`.
fn settings_key(role: &str) -> &str {
    if role == "helper" {
        nightshift_domain::run_records::BUILDER
    } else {
        role
    }
}
const LOCK_TRIES: u32 = 20;
const USAGE: &str = include_str!("../../usage/workers.txt");

/// A refusal: its exit status, what failed, and what to do.
struct Die(u8, String, Option<&'static str>);

fn die(code: u8, message: impl Into<String>) -> Die {
    Die(code, message.into(), None)
}

#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    role: String,
    host: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    plan: String,
    run: String,
    item: String,
    seats: Vec<(Role, String)>,
}

impl Args {
    fn item_flags(&self) -> bool {
        !self.plan.is_empty() || !self.run.is_empty() || !self.seats.is_empty()
    }
}

fn parse(args: &[String]) -> Result<Args, Die> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(flag, "-h" | "--help") {
            print!("{USAGE}");
            return Err(Die(1, String::new(), None));
        }
        let valued = [
            "--project",
            "--role",
            "--host",
            "--model",
            "--effort",
            "--plan",
            "--run",
            "--item",
            "--worker",
            "--review",
            "--fallback",
        ];
        if !valued.contains(&flag) {
            return Err(die(1, format!("unknown argument: {flag}")));
        }
        let value = args
            .get(i + 1)
            .cloned()
            .ok_or_else(|| die(1, format!("{flag} needs a value")))?;
        match flag {
            "--project" => a.project = Some(PathBuf::from(value)),
            "--role" => a.role = value,
            "--host" => a.host = Some(value),
            "--model" => a.model = Some(value),
            "--effort" => a.effort = Some(value),
            "--plan" => a.plan = value,
            "--run" => a.run = value,
            "--item" => a.item = value,
            "--worker" => a.seats.push((Role::Worker, value)),
            "--review" => a.seats.push((Role::Review, value)),
            _ => a.seats.push((Role::Fallback, value)),
        }
        i += 2;
    }
    Ok(a)
}

/// `ns workers [--project DIR] ...`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|a| dispatch(&a)) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(Die(code, message, hint)) => {
            if !message.is_empty() {
                eprintln!("workers: {message}");
            }
            if let Some(hint) = hint {
                eprintln!("workers: {hint}");
            }
            code
        }
    }
}

fn dispatch(a: &Args) -> Result<String, Die> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project)
        .map_err(|_| die(1, format!("no workspace at {}", project.display())))?;
    let ns = workspace.join(nightshift_domain::layout::STATE_FOLDER);
    if !ns.is_dir() || ns.is_symlink() {
        return Err(die(
            1,
            format!(
                "no .nightshift/ at {} — run Setup first",
                workspace.display()
            ),
        ));
    }
    if !a.role.is_empty() && !a.item.is_empty() {
        return Err(die(1, "pass a role or an item, not both"));
    }
    if !a.role.is_empty() && a.item_flags() {
        return Err(die(1, "a role and an item take different flags"));
    }
    if a.item.is_empty() && a.item_flags() {
        return Err(die(1, "pass --item with --plan or --run"));
    }
    let site = Site::open(&workspace, super::named_shift())
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    if !a.role.is_empty() {
        return set_role(&site, a);
    }
    if !a.item.is_empty() {
        return item(&site, a);
    }
    print_roles(&site)
}

fn rules_file(site: &Site) -> Result<PathBuf, Die> {
    let rules = site
        .path("rules")
        .ok_or_else(|| die(1, "this layout names no rules file"))?;
    if !is_plain_file(&rules) {
        return Err(die(1, "no rules.json — run Setup first"));
    }
    Ok(rules)
}

fn read_rules(rules: &Path) -> Result<Map<String, Value>, Die> {
    let text = fs::read_to_string(rules).map_err(|_| die(1, "could not read rules.json"))?;
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(doc)) => Ok(doc),
        _ => Err(die(1, "could not read rules.json")),
    }
}

fn field<'a>(role: Option<&'a Value>, key: &str) -> &'a str {
    role.and_then(|r| r.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn print_roles(site: &Site) -> Result<String, Die> {
    let doc = read_rules(&rules_file(site)?)?;
    let workers = doc.get(nightshift_domain::rules::AGENTS_BLOCK);
    let mut out = String::new();
    for name in ROLES {
        let role = workers.and_then(|w| w.get(settings_key(name)));
        let (host, model, effort) = (
            field(role, "host"),
            field(role, "model"),
            field(role, "effort"),
        );
        writeln!(out, "role {name} host {host} model {model} effort {effort}")
            .expect("a String takes any text");
    }
    Ok(out)
}

fn site_lock(site: &Site) -> Result<PidLock, Die> {
    site.path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or(Die(
            1,
            "the lock is busy".into(),
            Some("wait, then run ns workers again"),
        ))
}

fn set_role(site: &Site, a: &Args) -> Result<String, Die> {
    if !ROLES.contains(&a.role.as_str()) {
        return Err(die(1, "--role is coordinator, helper or reviewer"));
    }
    if a.host.is_none() && a.model.is_none() && a.effort.is_none() {
        return Err(die(1, "name a host, model or effort"));
    }
    let rules = rules_file(site)?;
    let _held = site_lock(site)?;
    // A shift on any run keeps its workers; a named run does not narrow that.
    if Site::open(site.workspace(), None).is_ok_and(|s| s.is_live()) {
        return Err(Die(
            2,
            "a shift is on; who does the work stays as it is until the shift stops".into(),
            Some("stop the shift with ns stop-shift, then set the default again"),
        ));
    }
    let mut doc = read_rules(&rules)?;
    let role = role_entry(&mut doc, &a.role)?;
    set_choices(role, a)?;
    let text = |key: &str| {
        role.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let (host, model, effort) = (text("host"), text("model"), text("effort"));
    if !effort.is_empty() && model.is_empty() {
        return Err(Die(
            2,
            "an effort needs a model".into(),
            Some("set a model, or clear the effort"),
        ));
    }
    let next = nightshift_domain::json::pretty(&Value::Object(doc)) + "\n";
    if let Err(e) = nightshift_domain::rules::scan(&next) {
        return Err(die(1, format!("rules.json would not load: {e}")));
    }
    nightshift_infra::write::replace(&rules, &next)
        .map_err(|_| die(1, "could not write rules.json"))?;
    Ok(format!(
        "ok role {} host {host} model {model} effort {effort}\n",
        a.role
    ))
}

/// The rules' entry for `role` under `agents`, made empty when it is not there yet.
fn role_entry<'a>(
    doc: &'a mut Map<String, Value>,
    role: &str,
) -> Result<&'a mut Map<String, Value>, Die> {
    let workers = doc
        .entry(nightshift_domain::rules::AGENTS_BLOCK)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| die(1, "could not read rules.json"))?;
    let entry = workers
        .entry(settings_key(role).to_owned())
        .or_insert(Value::Null);
    if entry.is_null() {
        *entry = serde_json::json!({"effort": "", "fallback": [], "host": "", "model": ""});
    }
    entry
        .as_object_mut()
        .ok_or_else(|| die(1, "could not update rules.json"))
}

/// Sets the host, model and effort `a` names on the role; an empty one clears it. A host
/// Nightshift does not know, or a name no host accepts, is refused.
fn set_choices(role: &mut Map<String, Value>, a: &Args) -> Result<(), Die> {
    if let Some(host) = &a.host {
        if !host.is_empty() && !known(host) {
            return Err(Die(
                2,
                format!("unknown host {host}"),
                Some("use a host ns hosts lists"),
            ));
        }
        role.insert("host".into(), Value::String(host.clone()));
    }
    for (key, value) in [("model", &a.model), ("effort", &a.effort)] {
        let Some(value) = value else {
            continue;
        };
        if !value.is_empty() && !worker_name_ok(value) {
            return Err(die(
                2,
                format!("{key} {value} is not a name a host accepts"),
            ));
        }
        role.insert(key.into(), Value::String(value.clone()));
    }
    Ok(())
}

/// The file that holds the item: the named plan, or the named run's punch list.
fn item_file(site: &Site, a: &Args) -> Result<PathBuf, Die> {
    if !a.plan.is_empty() && !a.run.is_empty() {
        return Err(die(1, "pass --plan or --run, not both"));
    }
    if !a.plan.is_empty() {
        let key = nightshift_domain::naming::slug(&a.plan);
        if key.is_empty() {
            return Err(die(2, "that plan name has nothing to name a file by"));
        }
        if nightshift_infra::plans::root(site).is_none() {
            return Err(die(2, "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply"));
        }
        return nightshift_infra::plans::list_of(site, &a.plan)
            .filter(|f| is_plain_file(f))
            .ok_or_else(|| die(2, format!("no plan named {}", a.plan)));
    }
    if a.run.is_empty() {
        return Err(die(1, "pass --plan or --run with --item"));
    }
    if !site.keeps_shifts() {
        return Err(die(2, "--run needs a workspace that keeps named runs"));
    }
    let state = site.state();
    if !(shift_name_ok(&a.run)
        && shift_dir(state, &a.run).is_some_and(|d| state.root().join(d).is_dir()))
    {
        let all = shifts(state);
        let list = if all.is_empty() {
            "none".to_owned()
        } else {
            all.join(" ")
        };
        return Err(die(2, format!("no run named {}; runs: {list}", a.run)));
    }
    let file = site
        .for_shift(&a.run)
        .path("punch-list")
        .filter(|f| is_plain_file(f));
    file.ok_or_else(|| die(2, format!("no punch list for {}", a.run)))
}

fn item(site: &Site, a: &Args) -> Result<String, Die> {
    let file = item_file(site, a)?;
    if a.item.is_empty()
        || !a
            .item
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err(die(1, "the id is letters and digits"));
    }
    let no_item = || die(2, format!("no item {}", a.item));
    if a.seats.is_empty() {
        let text = fs::read_to_string(&file).map_err(|_| no_item())?;
        return worker_seats::read(&text, &a.item)
            .map(|s| worker_seats::report(&s))
            .ok_or_else(no_item);
    }
    let set = a
        .seats
        .iter()
        .map(|(role, spec)| canon_line(*role, spec))
        .collect::<Result<Vec<_>, Die>>()?;
    let _held = site_lock(site)?;
    if !is_plain_file(&file) {
        return Err(no_item());
    }
    let text = fs::read_to_string(&file).map_err(|_| no_item())?;
    let next = worker_seats::rewrite(&text, &a.item, &set).ok_or_else(no_item)?;
    nightshift_infra::write::replace(&file, &next)
        .map_err(|_| die(1, "could not write the item"))?;
    let specs = worker_seats::read(&next, &a.item).ok_or_else(no_item)?;
    Ok(format!(
        "ok item {}\n{}",
        a.item,
        worker_seats::report(&specs)
    ))
}

/// The line a role's spec becomes; `None` removes the line.
fn canon_line(role: Role, spec: &str) -> Result<(Role, Option<String>), Die> {
    if spec.is_empty() {
        return Ok((role, None));
    }
    let name_ok = |n: &str| worker_name_ok(n);
    let (canon, refusal) = match role {
        Role::Worker => (
            worker_seats::canon_worker(spec, &known, &name_ok),
            Die(
                2,
                "worker is a host, with an optional model and effort".into(),
                Some("for example: cursor model grok effort xhigh"),
            ),
        ),
        Role::Review => (
            worker_seats::canon_review(spec, &known, &name_ok),
            die(
                2,
                "review is none, or a host with an optional model and effort",
            ),
        ),
        Role::Fallback => (
            worker_seats::canon_fallback(spec, &known, &name_ok),
            Die(
                2,
                "fallback is one or more hosts, separated by ';'".into(),
                Some("for example: cursor model a; claude"),
            ),
        ),
    };
    canon.map(|c| (role, Some(role.line(&c)))).ok_or(refusal)
}
