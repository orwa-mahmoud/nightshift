//! `ns path`: where a state file lives in this workspace's layout.
//!
//!   path [--project DIR] <key>...    one absolute path per key, in the order named
//!   path [--project DIR] --list      every key with its path, tab separated
//!
//! A key each shift has a file of its own for answers for the shift `NIGHTSHIFT_SHIFT` names, else
//! for the only one.
//!
//! Exit: 0 printed · 1 usage, a key this layout does not have, or one of a shift with none chosen

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::{alike, STATE_KEY};
use nightshift_domain::layout::{
    is_per_shift, layout_version, shift_name_ok, Layout, UNNAMED_SHIFT,
};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::StateDir;
use nightshift_infra::workspace::{records_folder, workspace_root};

/// How `--list` writes the shift in a path when none is chosen.
const ANY_SHIFT: &str = "/<shift>/";
const USAGE: &str = include_str!("../../usage/path.txt");

pub fn run(args: &[String]) -> u8 {
    let (project, list, keys) = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let workspace = match workspace_root(&project) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("path: {e}");
            return 1;
        }
    };
    let ns = records_folder(&workspace);
    let table = match nightshift_infra::layout_table() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("path: {error}");
            return 1;
        }
    };
    let view = StateDir::new(&ns);
    let (shift, no_shift) = chosen(&workspace);
    let layout = Layout {
        table: &table,
        view: &view,
        named_shift: shift.as_deref(),
    };
    let of_a_shift = |key: &str| {
        table
            .path_at(layout_version(&view), key)
            .is_some_and(is_per_shift)
    };
    let absolute = |rel: String| format!("{}/{rel}", ns.display());
    // A personal key the person's room moves is where the room keeps it.
    let moved = nightshift_infra::room::moved(&workspace, &table);
    let at = |key: &str, rel: String| {
        moved
            .iter()
            .find(|(k, _)| k == key)
            .map_or_else(|| absolute(rel), |(_, p)| p.display().to_string())
    };

    if list {
        // With no shift chosen, a shift's own files are shown by where each shift keeps them.
        print_list(&layout, &|key, rel| match &no_shift {
            Some(_) if of_a_shift(key) => at(
                key,
                rel.replacen(&format!("/{UNNAMED_SHIFT}/"), ANY_SHIFT, 1),
            ),
            _ => at(key, rel),
        });
        return 0;
    }

    if keys.is_empty() {
        eprintln!("path: name a state key, or --list");
        return 1;
    }
    for key in keys {
        let Some(rel) = layout.relative(key, "") else {
            eprintln!("path: {}", no_key(&layout, key));
            return 1;
        };
        if let Some(why) = no_shift.as_ref().filter(|_| of_a_shift(key)) {
            eprintln!("path: {key} is a file of one shift, and {why}");
            return 1;
        }
        println!("{}", at(key, rel));
    }
    0
}

/// The shift a shift's own keys are for, as `NIGHTSHIFT_SHIFT` names it, else the only one; or why
/// there is none to choose.
fn chosen(workspace: &Path) -> (Option<String>, Option<String>) {
    let named = super::named_shift().filter(|n| !n.is_empty());
    let Ok(site) = Site::open(workspace, named.clone()) else {
        return (named, None);
    };
    if !site.keeps_shifts() {
        return (named, None);
    }
    if let Some(name) = named {
        let unusable =
            (!shift_name_ok(&name)).then(|| format!("{name} is not a name a shift can have"));
        return (Some(name), unusable);
    }
    match site.planned_shifts().as_slice() {
        [only] => (Some(only.clone()), None),
        [] => (
            None,
            Some("there are no shifts yet; start a plan with ns start-shift".to_owned()),
        ),
        several => (
            None,
            Some(format!(
                "there are several; name one with NIGHTSHIFT_SHIFT: {}",
                several.join(" ")
            )),
        ),
    }
}

/// The project, whether the list is asked for, and the keys the arguments name; the exit status
/// when they ask for the usage or are not ones the verb takes.
fn parse(args: &[String]) -> Result<(PathBuf, bool, Vec<&str>), u8> {
    let mut project: PathBuf = super::default_project();
    let mut list = false;
    let mut keys: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("path: --project needs a value");
                    return Err(1);
                };
                project = PathBuf::from(value);
                i += 2;
            }
            "--list" => {
                list = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return Err(1);
            }
            other if other.starts_with('-') => {
                eprintln!("path: unknown argument: {other}");
                return Err(1);
            }
            key => {
                keys.extend(key.split_whitespace());
                i += 1;
            }
        }
    }
    Ok((project, list, keys))
}

/// That the layout keeps no file under `key`, and the keys like it.
fn no_key(layout: &Layout<'_>, key: &str) -> String {
    let have: Vec<&str> = layout
        .table
        .rows()
        .iter()
        .filter(|row| row.kind.resolves() && layout.relative(&row.key, "").is_some())
        .map(|row| row.key.as_str())
        .collect();
    let mut like = alike(key, &have, '-');
    like.sort_unstable();
    like.dedup();
    STATE_KEY.refusal(key, like)
}

/// Prints every key the layout resolves, once each, with where `at` places it.
fn print_list(layout: &Layout<'_>, at: &dyn Fn(&str, String) -> String) {
    let mut seen = HashSet::new();
    for row in layout.table.rows() {
        if !row.kind.resolves() || !seen.insert(row.key.as_str()) {
            continue;
        }
        if let Some(rel) = layout.relative(&row.key, "*") {
            println!("{}\t{}", row.key, at(&row.key, rel));
        } else {
            seen.remove(row.key.as_str());
        }
    }
}
