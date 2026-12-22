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

/// What a call of `ns scaffold` asks for.
struct Asked {
    project: PathBuf,
    records: Option<PathBuf>,
    list: bool,
    receipts: bool,
    keys: Vec<String>,
}

/// What `args` ask for; `Err` is the exit status of a call that ends here, already answered.
fn asked(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        records: None,
        list: false,
        receipts: false,
        keys: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let mut value = || {
            rest.next()
                .map(PathBuf::from)
                .ok_or_else(|| fail(&format!("{a} needs a value"), 1))
        };
        match a.as_str() {
            "--project" => asked.project = value()?,
            "--records-folder" => asked.records = Some(value()?),
            "--list" => asked.list = true,
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return Err(1);
            }
            "work-orders" | "opportunity-map" | "product-research" | "plan-record" => {
                asked.keys.push(a.to_owned());
            }
            "product" => asked
                .keys
                .extend(["opportunity-map", "product-research"].map(str::to_owned)),
            "receipts-repo" => asked.receipts = true,
            "shared" => asked
                .keys
                .extend(["gitignore", "gitattributes"].map(str::to_owned)),
            other if other.starts_with('-') => {
                return Err(fail(&format!("unknown argument: {other}"), 1));
            }
            other => {
                return Err(fail(
                    &format!("{other} is not a file scaffold writes on request (work-orders, product, plan-record, shared, receipts-repo)"),
                    1,
                ));
            }
        }
    }
    Ok(asked)
}

/// `ns scaffold --project <ws> [--records-folder <folder>] [--list] [<file>...]`. Exit 0 done,
/// 1 usage, 2 refused.
pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        records,
        list,
        receipts,
        keys,
    } = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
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
