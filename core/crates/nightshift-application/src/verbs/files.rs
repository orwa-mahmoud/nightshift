//! `ns files`: the lifecycle of every file the layout names, resolved for one workspace and shift,
//! for Cleaner and anyone else deciding what may go.

use std::path::PathBuf;

use crate::ports::Lifecycle as _;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use serde_json::{json, Value};

const USAGE: &str = include_str!("../../usage/files.txt");

fn fail(message: &str) -> u8 {
    eprintln!("files: {message}");
    1
}

/// What `ns files` was asked: the project, the shift, and whether as JSON.
fn asked(args: &[String]) -> Result<(PathBuf, Option<String>, bool), u8> {
    let (mut project, mut named, mut as_json) =
        (super::default_project(), super::named_shift(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--shift") => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail(&format!("{a} needs a value")));
                };
                if a == "--project" {
                    project = v.into();
                } else {
                    named = Some(v.clone());
                }
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"))),
        }
    }
    Ok((project, named, as_json))
}

/// `ns files [--project DIR] [--shift NAME] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let (project, named, as_json) = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let table = match crate::ports::ShippedLifecycle.classes() {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let Ok(host) = nightshift_infra::paths::resolved(&project) else {
        return fail(&format!("cannot cd to {}", project.display()));
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => return fail(&e.to_string()),
    };
    let site = match Site::open(&workspace, named) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    if let Err(why) = super::check_shift(&site) {
        return fail(&why);
    }
    let mut rows: Vec<Value> = Vec::new();
    for class in &table {
        let path = site.path(&class.key);
        let present = path
            .as_ref()
            .is_some_and(|p| std::fs::symlink_metadata(p).is_ok());
        let path = path.map_or_default(|p| p.display().to_string());
        if as_json {
            rows.push(json!({
                "key": class.key,
                "lifecycle": class.lifecycle.word(),
                "writer": class.writer.word(),
                "path": path,
                "present": present,
                "persisted": class.persisted,
                "depends": class.depends,
                "release": class.release.word(),
            }));
        } else {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                class.key,
                class.lifecycle.word(),
                class.writer.word(),
                path,
                if present { "present" } else { "absent" },
                class.persisted,
                if class.depends.is_empty() {
                    "-".to_owned()
                } else {
                    class.depends.join(" ")
                },
                class.release.word()
            );
        }
    }
    if as_json {
        println!("{}", Value::Array(rows));
    }
    0
}
