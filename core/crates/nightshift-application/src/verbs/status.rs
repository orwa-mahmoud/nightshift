//! `ns status`: the shift's status for the Status skill. In a workspace that keeps shifts, every shift
//! gets one line, then the facts of the shift named with `--shift`, by `NIGHTSHIFT_SHIFT`, or the only
//! one; with no shift, or several and none named, what they share and the shift lines are the report.
//! Exit 0 report printed, 1 usage.

use std::path::PathBuf;

use nightshift_infra::site::Site;
use nightshift_infra::status;
use nightshift_infra::workspace::{records_folder, workspace_root};

const USAGE: &str = include_str!("../../usage/status.txt");

fn fail(message: &str) -> u8 {
    eprintln!("status: {message}");
    1
}

/// `ns status --project DIR [--shift NAME]`.
pub fn run(args: &[String]) -> u8 {
    let (project, named) = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let Ok(host) = nightshift_infra::paths::resolved(&project) else {
        return fail(&format!("cannot cd to {}", project.display()));
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => {
            print!("{}", status::unusable(&host, &e));
            return 0;
        }
    };
    if !records_folder(&workspace).is_dir() {
        print!("{}", status::missing(&workspace));
        return 0;
    }
    let site = match Site::open(&workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    if !site.keeps_shifts() {
        print!("{}", status::report(&site));
        return 0;
    }
    let named = if named.is_empty() {
        super::named_shift().unwrap_or_default()
    } else {
        named
    };
    if !named.is_empty() {
        if let Err(e) = super::known_shift(&site, &named) {
            return fail(&e);
        }
        print!("{}", status::report(&site.for_shift(&named)));
        return 0;
    }
    match site.planned_shifts().as_slice() {
        [only] => print!("{}", status::report(&site.for_shift(only))),
        _ => print!("{}", status::shifts_only(&site)),
    }
    0
}

/// The project and the shift the arguments name; the exit status when they ask for the usage or
/// are not ones the verb takes.
fn parse(args: &[String]) -> Result<(PathBuf, String), u8> {
    let (mut project, mut named) = (super::default_project(), String::new());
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
                    v.clone_into(&mut named);
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"))),
        }
    }
    Ok((project, named))
}
