//! `ns scaffold`: copy the state templates into the workspace, never over an existing file.

use std::path::{Path, PathBuf};

use nightshift_infra::scaffold::{scaffold, TEMPLATES};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{records_name, workspace_regardless, WorkspaceError};
use nightshift_infra::{control, receipts_ignore, records_move, setup};

const USAGE: &str = include_str!("../../usage/scaffold.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("scaffold: {message}");
    code
}

/// Make `folder` the records folder of the project at `project`, which has no records yet; `Err` is
/// the exit status of the refusal, already printed.
fn keep_records_in(project: &Path, folder: &Path) -> Result<(), u8> {
    let made = workspace_regardless(project)
        .map_err(|e| e.to_string())
        .and_then(|workspace| Site::open(&workspace, None).map_err(|e| e.to_string()))
        .and_then(|site| records_move::begin(&site, folder));
    match made {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            Ok(())
        }
        Err(why) => Err(fail(&why, 2)),
    }
}

/// `ns scaffold --project <ws> [--records-folder <folder>] [--list] [<file>...]`. Exit 0 done,
/// 1 usage, 2 refused.
pub fn run(args: &[String]) -> u8 {
    let mut project = super::default_project();
    let (mut list, mut keys) = (false, Vec::<String>::new());
    let mut receipts = false;
    let mut records: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--records-folder" => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"), 1);
                };
                if a == "--project" {
                    project = PathBuf::from(v);
                } else {
                    records = Some(PathBuf::from(v));
                }
                i += 1;
            }
            "--list" => list = true,
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return 1;
            }
            "work-orders" | "opportunity-map" | "product-research" | "plan-record" => {
                keys.push(a.to_owned());
            }
            "product" => keys.extend(["opportunity-map".to_owned(), "product-research".to_owned()]),
            "receipts-repo" => receipts = true,
            "shared" => keys.extend(["gitignore".to_owned(), "gitattributes".to_owned()]),
            other if other.starts_with('-') => return fail(&format!("unknown argument: {other}"), 1),
            other => {
                return fail(
                    &format!("{other} is not a file scaffold writes on request (work-orders, product, plan-record, shared, receipts-repo)"),
                    1,
                )
            }
        }
        i += 1;
    }
    if list {
        for (_, file, _) in TEMPLATES {
            println!("{file}");
        }
        return 0;
    }
    if !project.is_dir() {
        return fail(&format!("cannot cd to {}", project.display()), 1);
    }
    if let Some(folder) = &records {
        if let Err(code) = keep_records_in(&project, folder) {
            return code;
        }
    }
    let workspace = match control::resolve(&project) {
        Ok(r) => r.workspace,
        Err(WorkspaceError::Project(_)) => {
            return fail(&format!("cannot cd to {}", project.display()), 1)
        }
        Err(e) => return fail(&e.to_string(), 2),
    };
    let Ok(site) = Site::open(&workspace, super::named_shift()) else {
        return fail(
            &format!(
                "cannot create {}",
                super::records_in(&workspace.display().to_string(), &records_name(&workspace))
            ),
            2,
        );
    };
    if setup::ensure_state_dir(&site).is_err() {
        return fail(
            &format!("cannot create {}", site.state().root().display()),
            2,
        );
    }
    if receipts {
        match receipts_ignore::complete(&site) {
            Ok(wrote) => println!(
                "{} {}",
                if wrote { "wrote" } else { "kept" },
                site.name("gitignore")
            ),
            Err(e) => {
                return fail(
                    &format!("{} was not written: {e}", site.name("gitignore")),
                    2,
                )
            }
        }
        if keys.is_empty() {
            return 0;
        }
    }
    match scaffold(&site, &keys) {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
            0
        }
        Err((code, message)) => {
            eprintln!("{message}");
            code
        }
    }
}
