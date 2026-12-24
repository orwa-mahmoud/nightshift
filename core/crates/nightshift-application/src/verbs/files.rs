//! `ns files`: the lifecycle of every file the layout names, resolved for one workspace and shift,
//! for Cleaner and anyone else deciding what may go.

use crate::ports::Lifecycle as _;
use serde_json::{json, Value};

use super::asked::{asked, site_of};

const USAGE: &str = include_str!("../../usage/files.txt");

fn fail(message: &str) -> u8 {
    eprintln!("files: {message}");
    1
}

/// `ns files [--project DIR] [--shift NAME] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match asked(args, true) {
        Ok(Some(asked)) => asked,
        Ok(None) => {
            print!("{USAGE}");
            return 1;
        }
        Err(why) => return fail(&why),
    };
    let table = match crate::ports::ShippedLifecycle.classes() {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let site = match site_of(&asked.project, asked.shift) {
        Ok(site) => site,
        Err(why) => return fail(&why),
    };
    let mut rows: Vec<Value> = Vec::new();
    for class in &table {
        let path = site.path(&class.key);
        let present = path
            .as_ref()
            .is_some_and(|p| std::fs::symlink_metadata(p).is_ok());
        let path = path.map_or_default(|p| p.display().to_string());
        if asked.json {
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
    if asked.json {
        println!("{}", Value::Array(rows));
    }
    0
}
