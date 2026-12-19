//! `ns path`: where a state file lives in this workspace's layout.
//!
//!   path [--project DIR] <key>...    one absolute path per key, in the order named
//!   path [--project DIR] --list      every key with its path, tab separated
//!
//! Exit: 0 printed · 1 usage or a key this layout does not have

use std::collections::HashSet;
use std::path::PathBuf;

use nightshift_domain::layout::{layout_version, Layout};
use nightshift_infra::state_dir::StateDir;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/path.txt");

pub fn run(args: &[String]) -> u8 {
    let (project, list, keys) = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let Ok(workspace) = workspace_root(&project) else {
        eprintln!("path: invalid .nightshift-link — Nightshift will not guess a workspace");
        return 1;
    };
    let ns = workspace.join(nightshift_domain::layout::STATE_FOLDER);
    let table = match nightshift_infra::layout_table() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("path: {error}");
            return 1;
        }
    };
    let view = StateDir::new(&ns);
    let named = super::named_shift();
    let layout = Layout {
        table: &table,
        view: &view,
        named_shift: named.as_deref(),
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
        print_list(&layout, &at);
        return 0;
    }

    if keys.is_empty() {
        eprintln!("path: name a state key, or --list");
        return 1;
    }
    for key in keys {
        let Some(rel) = layout.relative(key, "") else {
            eprintln!("path: layout {} has no {key}", layout_version(&view));
            return 1;
        };
        println!("{}", at(key, rel));
    }
    0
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
                print!("{USAGE}");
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
