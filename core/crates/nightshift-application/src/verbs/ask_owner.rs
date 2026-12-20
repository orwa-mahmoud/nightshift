//! `ns ask-owner`: how the owner is asked about a parked decision, for a project and for one shift.
//!
//! With no change it prints the mode, the wait and what happens on a timeout, each with where it
//! comes from. `--mode`, `--wait`, `--on-timeout` and `--unset` change the shared rules file, or
//! with `--shift` that shift's own. While a shift such a change reaches is armed, it is the same
//! change as `ns set-rule` makes and needs the same request of the owner. Exit 0 done, 1 usage,
//! refused or not written.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::ask::{Mode, OnTimeout};
use nightshift_domain::owner_request::SET_RULE;
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{ask_owner, rules_loader};
use serde_json::{Map, Value};

use super::set_rule;

const USAGE: &str = include_str!("../../usage/ask-owner.txt");
const BLOCK: &str = "askOwner";
const KEYS: [&str; 3] = ["mode", "waitMinutes", "onTimeout"];
const LOCK_TRIES: u32 = 20;

fn fail(message: &str) -> u8 {
    eprintln!("ask-owner: {message}");
    1
}

#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    run: String,
    set: Vec<(&'static str, Value)>,
    unset: Vec<&'static str>,
}

fn key_named(name: &str) -> Option<&'static str> {
    KEYS.into_iter().find(|k| *k == name)
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(flag, "-h" | "--help") {
            print!("{USAGE}");
            return Err(String::new());
        }
        let Some(value) = args.get(i + 1) else {
            return Err(format!("{flag} needs a value"));
        };
        match flag {
            "--project" => a.project = Some(value.into()),
            "--shift" => value.clone_into(&mut a.run),
            "--mode" => {
                let mode = Mode::parse(value).ok_or("--mode is default or ask")?;
                a.set.push(("mode", mode.word().into()));
            }
            "--on-timeout" => {
                let rule =
                    OnTimeout::parse(value).ok_or("--on-timeout is default, defer or wait")?;
                a.set.push(("onTimeout", rule.word().into()));
            }
            "--wait" => {
                let minutes = value
                    .parse::<u64>()
                    .ok()
                    .filter(|m| *m > 0)
                    .ok_or("--wait takes whole minutes, at least 1")?;
                a.set.push(("waitMinutes", minutes.into()));
            }
            "--unset" => a
                .unset
                .push(key_named(value).ok_or("--unset takes mode, waitMinutes or onTimeout")?),
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 2;
    }
    Ok(a)
}

/// Each change `a` asks for as the call of `ns set-rule` that makes it.
fn as_rules(a: &Args) -> Vec<Vec<String>> {
    let sets = a.set.iter().map(|(key, value)| {
        let text = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        (*key, text)
    });
    let unsets = a.unset.iter().map(|key| (*key, "--unset".to_owned()));
    let scope = if a.run.is_empty() { "project" } else { "shift" };
    sets.chain(unsets)
        .map(|(key, value)| {
            let mut call = vec![
                SET_RULE.to_owned(),
                format!("{BLOCK}.{key}"),
                value,
                "--scope".to_owned(),
                scope.to_owned(),
            ];
            if !a.run.is_empty() {
                call.extend(["--shift".to_owned(), a.run.clone()]);
            }
            call
        })
        .collect()
}

/// The changes the arguments `args` ask for, each as the call of `ns set-rule` that makes it.
///
/// # Errors
/// They cannot be read.
pub(crate) fn changes(args: &[String]) -> Result<Vec<Vec<String>>, String> {
    parse(args).map(|a| as_rules(&a))
}

/// Make the changes of `a` as `ns set-rule` does, each with the owner's own request, when a shift
/// they reach is armed. Answers whether they were.
fn made_as_rules(a: &Args, workspace: &Path) -> Result<bool, String> {
    let calls = as_rules(a);
    let mut armed = false;
    for call in &calls {
        armed |= super::owner_change(call, workspace)?.is_some();
    }
    if !armed {
        return Ok(false);
    }
    let mut done: Vec<&str> = Vec::new();
    for call in &calls {
        let mut args = call[1..].to_vec();
        args.extend(["--project".to_owned(), workspace.display().to_string()]);
        set_rule::work(&args).map_err(|why| {
            if done.is_empty() {
                why
            } else {
                format!("{} changed; {}: {why}", done.join(", "), call[1])
            }
        })?;
        done.push(&call[1]);
    }
    Ok(true)
}

/// The `askOwner` block of a rules file; empty for a file that is missing or holds none.
fn block(file: &Path) -> Map<String, Value> {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|doc| doc.get(BLOCK).and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

/// Write the changes into `file`, keeping everything else it holds; a shift's file that is missing
/// starts with the block alone.
fn write(file: &Path, a: &Args, whole_file: bool) -> Result<(), String> {
    let mut doc = match fs::read_to_string(file) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(doc)) => doc,
            _ => return Err(format!("{} could not be read", file.display())),
        },
        Err(_) if !whole_file => Map::new(),
        Err(_) => return Err("no rules.json: run Setup first".to_owned()),
    };
    let held = doc
        .entry(BLOCK)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("the askOwner block is not an object")?;
    for key in &a.unset {
        held.shift_remove(*key);
    }
    for (key, value) in &a.set {
        held.insert((*key).to_owned(), value.clone());
    }
    if held.is_empty() {
        doc.shift_remove(BLOCK);
    }
    let next = nightshift_domain::json::pretty(&Value::Object(doc)) + "\n";
    nightshift_domain::rules::scan(&next).map_err(|e| format!("the rules would not load: {e}"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    nightshift_infra::write::replace(file, &next)
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// The three settings in force for `site`, each with the file that states it.
fn shown(site: &Site, shared: &Path, run: Option<&Path>, for_run: bool) -> String {
    let (run_block, shared_block) = (run.map_or_default(block), block(shared));
    let source = |key: &str| {
        if run_block.contains_key(key) {
            "shift"
        } else if shared_block.contains_key(key) {
            "rules"
        } else {
            "built-in"
        }
    };
    // A shift's settings are the ones its shift reads. The project's are the shared file's own,
    // whatever shift happens to be selected.
    let own = |key: &str| shared_block.get(key);
    let values = if for_run {
        [
            ask_owner::mode(site).word().to_owned(),
            ask_owner::wait(site).to_string(),
            ask_owner::on_timeout(site).word().to_owned(),
        ]
    } else {
        [
            own("mode")
                .and_then(Value::as_str)
                .and_then(Mode::parse)
                .unwrap_or_default()
                .word()
                .to_owned(),
            own("waitMinutes")
                .and_then(Value::as_u64)
                .filter(|m| *m > 0)
                .unwrap_or(ask_owner::DEFAULT_WAIT_MINUTES)
                .to_string(),
            own("onTimeout")
                .and_then(Value::as_str)
                .and_then(OnTimeout::parse)
                .unwrap_or_default()
                .word()
                .to_owned(),
        ]
    };
    let mut out = String::new();
    for (key, value) in KEYS.into_iter().zip(values) {
        writeln!(out, "{key} {value} {}", source(key)).expect("a String takes any text");
    }
    out
}

fn work(a: &Args) -> Result<String, String> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    let named = (!a.run.is_empty()).then(|| a.run.clone());
    let site = if named.is_some() {
        Site::choose(&workspace, named)?
    } else {
        Site::open(&workspace, None).map_err(|e| e.to_string())?
    };
    let shared = site
        .path("rules")
        .ok_or("this layout names no rules file")?;
    let run = (!a.run.is_empty())
        .then(|| {
            rules_loader::shift_file_path(&site).ok_or("this layout keeps no rules for a shift")
        })
        .transpose()?;
    let changing = !a.set.is_empty() || !a.unset.is_empty();
    if changing && !made_as_rules(a, &workspace)? {
        let _held = site
            .path("lock")
            .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
            .ok_or("the lock is busy: wait, then run ns ask-owner again")?;
        match &run {
            Some(file) => write(file, a, false)?,
            None => write(&shared, a, true)?,
        }
    }
    Ok(shown(
        &site,
        &shared,
        run.as_deref().filter(|f| is_plain_file(f)),
        run.is_some(),
    ))
}

/// `ns ask-owner`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|a| work(&a)) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(message) if message.is_empty() => 1,
        Err(message) => fail(&message),
    }
}
