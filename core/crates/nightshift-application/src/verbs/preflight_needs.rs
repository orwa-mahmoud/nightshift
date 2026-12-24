//! `ns preflight-needs`: which elevation categories tonight's open items need, and which they have.
//! It reports and never refuses: exit 0 with the report, 1 for a usage error.

use std::path::Path;

use nightshift_infra::site::Site;
use nightshift_infra::workspace::{workspace_root, WorkspaceError};

const USAGE: &str = include_str!("../../usage/preflight-needs.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// `ns preflight-needs --project DIR [--json|--text]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut json) = (super::default_project(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                project = v.into();
                i += 2;
            }
            "--json" | "--text" => {
                json = args[i] == "--json";
                i += 1;
            }
            "-h" | "--help" => return usage(),
            other => {
                eprintln!("preflight-needs: unknown argument: {other}");
                return usage();
            }
        }
    }
    let workspace = match workspace_root(Path::new(&project)) {
        Ok(w) => w,
        Err(WorkspaceError::Project(_)) => {
            eprintln!("preflight-needs: cannot cd to {}", project.display());
            return 1;
        }
        Err(e) => {
            eprintln!("preflight-needs: {e}");
            return 1;
        }
    };
    let site = match Site::open(&workspace, super::named_shift()) {
        Ok(site) => site,
        Err(e) => {
            eprintln!("preflight-needs: the layout table cannot be read: {e}");
            return 1;
        }
    };
    let unnamed = site.keeps_shifts() && site.selected_shift().is_none();
    let site = if unnamed && !site.planned_shifts().is_empty() {
        Site::choose(&workspace, None).unwrap_or_else(|_| {
            eprintln!(
                "preflight-needs: there are several shifts, and the items of none were read; name one with NIGHTSHIFT_SHIFT: {}",
                site.planned_shifts().join(" ")
            );
            site
        })
    } else {
        site
    };
    print!("{}", nightshift_infra::preflight_needs::read(&site, json));
    0
}
