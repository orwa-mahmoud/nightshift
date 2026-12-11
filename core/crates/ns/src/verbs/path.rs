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

const USAGE: &str = "path.sh — where a state file lives in this workspace's layout.

  path.sh [--project DIR] <key>...    one absolute path per key, in the order named
  path.sh [--project DIR] --list      every key with its path, tab separated

The layout table beside the library is the one answer. A skill command names a key instead of
spelling a path under .nightshift/, so the same command lands in the right place whichever
layout the workspace keeps. Nothing is created or changed.

Exit: 0 printed · 1 usage or a key this layout does not have
";

pub fn run(args: &[String]) -> u8 {
    let mut project: PathBuf = super::default_project();
    let mut list = false;
    let mut keys: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("path: --project needs a value");
                    return 1;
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
                return 1;
            }
            other if other.starts_with('-') => {
                eprintln!("path: unknown argument: {other}");
                return 1;
            }
            key => {
                keys.extend(key.split_whitespace());
                i += 1;
            }
        }
    }

    let Ok(workspace) = workspace_root(&project) else {
        eprintln!("path: invalid .nightshift-link — Nightshift will not guess a workspace");
        return 1;
    };
    let ns = workspace.join(".nightshift");
    let table = match nightshift_infra::layout_table() {
        Ok(table) => table,
        Err(error) => {
            eprintln!("path: {error}");
            return 1;
        }
    };
    let view = StateDir::new(&ns);
    let named = super::named_run();
    let layout = Layout {
        table: &table,
        view: &view,
        named_run: named.as_deref(),
    };
    let absolute = |rel: String| format!("{}/{rel}", ns.display());

    if list {
        let mut seen = HashSet::new();
        for row in table.rows() {
            if !row.kind.resolves() || !seen.insert(row.key.as_str()) {
                continue;
            }
            if let Some(rel) = layout.relative(&row.key, "*") {
                println!("{}\t{}", row.key, absolute(rel));
            } else {
                seen.remove(row.key.as_str());
            }
        }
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
        println!("{}", absolute(rel));
    }
    0
}
