//! `ns migrate-state`: move a workspace's state files into the current layout. Previews by default;
//! `--apply` performs exactly what the preview lists. Exit 0 previewed, applied or nothing to do, 1
//! refused, 2 unsupported state, 3 a move or write failed, 4 usage, 5 conflict.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::{render, Record};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{workspace_root, WorkspaceError};
use nightshift_infra::{decision_pages, migrate};

const USAGE: &str = include_str!("../../usage/migrate-state.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("migrate-state: {message}");
    code
}

/// Write the project's index of decisions again, so its links lead to the new files.
fn list_decisions(workspace: &Path) -> Result<(), String> {
    let site =
        Site::open(workspace, None).map_err(|e| format!("the layout table cannot be read: {e}"))?;
    decision_pages::index_page(&site)
}

/// What `ns migrate-state` was asked: the project, and whether to make the changes.
fn asked(args: &[String]) -> Result<(PathBuf, bool), u8> {
    let (mut project, mut apply) = (super::default_project(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--project needs a value", 4));
                };
                project = v.into();
                i += 2;
            }
            "--apply" => {
                apply = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(4);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 4)),
        }
    }
    Ok((project, apply))
}

/// `ns migrate-state [--project DIR] [--apply]`.
pub fn run(args: &[String]) -> u8 {
    let (project, apply) = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace_root(&project) {
        Ok(w) => w,
        Err(WorkspaceError::Project(_)) => {
            return fail(&format!("cannot cd to {}", project.display()), 4)
        }
        Err(e) => return fail(&e.to_string(), 2),
    };
    let site = match Site::open(&workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}"), 2),
    };
    let migration = match migrate::plan(&site) {
        Ok(migration) => migration,
        Err(reason) => return fail(&reason, 2),
    };
    let plan = &migration.records;
    let from = plan
        .iter()
        .find_map(|r| match r {
            Record::State(v) => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_default();
    println!(
        "migrate-state: {} is state-version {from}; version {LAYOUT_VERSION} is the current layout",
        super::records_in(&workspace.display().to_string(), &site.records_name())
    );
    if plan.iter().any(|r| matches!(r, Record::Refuse(_))) {
        print!("{}", render(plan, false));
        return 1;
    }
    if plan.iter().any(|r| matches!(r, Record::Conflict(..))) {
        print!("{}", render(plan, false));
        return 5;
    }
    if !apply {
        print!("{}", render(plan, false));
        return 0;
    }
    if let Err(e) = migrate::apply(&site, &migration) {
        let unmarked: Vec<Record> = plan
            .iter()
            .filter(|r| !matches!(r, Record::Marker(..)))
            .cloned()
            .collect();
        print!("{}", render(&unmarked, false));
        eprintln!("migrate-state: {e}");
        return fail(
            "stopped part way - what finished stands and state-version is unchanged; run it again to finish",
            3,
        );
    }
    print!("{}", render(plan, true));
    if migration.files_decisions() {
        if let Err(why) = list_decisions(&workspace) {
            eprintln!("migrate-state: every decision has its file, but the project's list of them is not up to date: {why}. Run ns pages to write it again");
        }
    }
    if plan.iter().any(|r| {
        matches!(
            r,
            Record::Move(..) | Record::Link(..) | Record::Path(..) | Record::Page(_)
        )
    }) {
        println!("Bring old records up to date: follow the \"Bring old records up to date\" section of the Archive skill. It lists what to fill in and where each fact may come from.");
    }
    0
}
