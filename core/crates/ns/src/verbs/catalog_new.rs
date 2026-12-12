//! `ns catalog-new`: start one catalog entry from the template in force, in the project folder or
//! with `--user` in the user folder, and print the new file's path. Nothing is overwritten.
//! Exit 0 written, 1 usage, 2 refused.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::key_valid;
use nightshift_infra::catalog;
use nightshift_infra::site::Site;

const USAGE: &str = include_str!("../../usage/catalog-new.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("catalog-new: {message}");
    code
}

/// The template's text without the template-status marker a plugin file opens with.
fn entry_text(template: &str) -> String {
    let mut lines = template.split_inclusive('\n');
    let first = template.split_inclusive('\n').next().unwrap_or_default();
    let marker = first
        .trim_end_matches(['\n', '\r'])
        .strip_prefix("<!-- nightshift-template: ")
        .is_some_and(|r| r.ends_with(" -->"));
    if marker {
        lines.next();
    }
    let mut out: String = lines.collect();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// `ns catalog-new --catalog NAME --key KEY [--user] [--project DIR] [--plugin-root DIR]`.
pub fn run(args: &[String]) -> u8 {
    let (mut name, mut key, mut user) = (String::new(), String::new(), false);
    let (mut project, mut root): (String, Option<PathBuf>) = (String::new(), None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--catalog" | "--key" | "--project" | "--plugin-root") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"), 1);
                };
                match a {
                    "--catalog" => v.clone_into(&mut name),
                    "--key" => v.clone_into(&mut key),
                    "--project" => v.clone_into(&mut project),
                    _ => root = Some(v.into()),
                }
                i += 2;
            }
            "--user" => {
                user = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
    }
    if name.is_empty() || key.is_empty() {
        return fail("--catalog and --key are required", 1);
    }
    if catalog::row(&name).is_none() {
        let names = catalog::names().join(" ");
        return fail(&format!("unknown catalog: {name} (one of: {names})"), 1);
    }
    if !key_valid(&key) {
        return fail(
            &format!("{key} is not a key: use lowercase words joined by hyphens"),
            2,
        );
    }
    let site = (!project.is_empty())
        .then(|| Site::open(Path::new(&project), super::named_run()).ok())
        .flatten();
    let dir = if user {
        catalog::user_root().join("catalogs").join(&name)
    } else {
        if project.is_empty() {
            return fail(
                "--project is required for a project entry; pass --user for every project",
                1,
            );
        }
        let Some(dir) = site
            .as_ref()
            .and_then(|s| s.path(&format!("catalog-{name}")))
        else {
            return fail(
                &format!("cannot resolve the {name} folder under {project}/.nightshift"),
                2,
            );
        };
        dir
    };
    let root = root
        .or_else(nightshift_infra::plugin::root)
        .unwrap_or_default();
    let template = catalog::template(&root, site.as_ref(), &name).unwrap_or_default();
    let link = fs::symlink_metadata(&template).is_ok_and(|m| m.file_type().is_symlink());
    if !template.is_file() || link {
        return fail(&format!("no template at {}", template.display()), 2);
    }
    let target = dir.join(format!("{key}.md"));
    if fs::symlink_metadata(&target).is_ok() {
        return fail(&format!("{} already exists", target.display()), 2);
    }
    if let Err(e) = fs::create_dir_all(&dir) {
        return fail(&format!("cannot create {}: {e}", dir.display()), 2);
    }
    let text = match fs::read_to_string(&template) {
        Ok(t) => entry_text(&t),
        Err(e) => return fail(&format!("cannot read {}: {e}", template.display()), 2),
    };
    if let Err(e) = fs::write(&target, text) {
        return fail(&format!("cannot write {}: {e}", target.display()), 2);
    }
    println!("{}", target.display());
    0
}
