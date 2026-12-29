//! `ns scaffold`: copy the state templates into the workspace, never over an existing file.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::project::scaffold::{scaffold, TEMPLATES};
use crate::project::setup;
use crate::project::site::Site;
use crate::project::workspace::{records_name, workspace_regardless, WorkspaceError};
use crate::receipt::receipts_ignore;
use crate::record::records_move;
use crate::record::sharing::{self, Repo};
use crate::shift::control;

const USAGE: &str = include_str!("../../usage/scaffold.txt");
/// The file that says what others get of the records.
const SHARED_RULES: &str = "gitignore";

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
                .extend([SHARED_RULES, "gitattributes"].map(str::to_owned)),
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

/// Bring the project's ignore lines up to date, and say whether they changed.
fn complete_ignores(site: &Site) -> Result<(), u8> {
    let file = site.name("gitignore");
    match receipts_ignore::complete(site) {
        Ok(wrote) => {
            println!("{} {file}", if wrote { "wrote" } else { "kept" });
            Ok(())
        }
        Err(e) => Err(fail(&format!("{file} was not written: {e}"), 2)),
    }
}

/// The project at `project` with its records folder made, in the folder `records` when it names one.
fn opened(project: &Path, records: Option<&Path>) -> Result<Site, u8> {
    if !project.holds_folder() {
        return Err(fail(&format!("cannot cd to {}", project.display()), 1));
    }
    if let Some(folder) = records {
        keep_records_in(project, folder)?;
    }
    let workspace = control::resolve(project)
        .map_err(|e| match e {
            WorkspaceError::Project(_) => fail(&format!("cannot cd to {}", project.display()), 1),
            e => fail(&e.to_string(), 2),
        })?
        .workspace;
    let site = Site::open(&workspace, super::named_shift()).map_err(|_| {
        let records =
            super::records_in(&workspace.display().to_string(), &records_name(&workspace));
        fail(&format!("cannot create {records}"), 2)
    })?;
    setup::ensure_state_dir(&site).map_err(|_| {
        fail(
            &format!("cannot create {}", site.state().root().display()),
            2,
        )
    })?;
    Ok(site)
}

/// Whether the project at `project` has a records folder.
pub(super) fn has_records(project: &Path) -> bool {
    workspace_regardless(project).is_ok_and(|workspace| Repo::of(&workspace).state.is_there())
}

/// Keep a records folder that was just made out of Git, until the person shares from it. A Git
/// folder nothing can be written to leaves that to them.
pub(super) fn keep_private(site: &Site) {
    let records = site.records_name();
    match sharing::hidden_whole(&Repo::of(site.workspace())) {
        Ok(false) => {}
        Ok(true) => println!(
            "hidden {records}/ from Git, in this copy of the repository; ns share shares records"
        ),
        Err(why) => println!(
            "warn {why}; a line {records}/ in the repository's .gitignore keeps it private"
        ),
    }
}

/// What Git sees once the files are there: the shared rules when they were asked for, and nothing of
/// a records folder that was just made.
fn settle_sharing(site: &Site, keys: &[String], new: bool) -> u8 {
    if keys.iter().any(|key| key == SHARED_RULES) {
        if let Err(why) = sharing::shown_again(&Repo::of(site.workspace())) {
            return fail(&why, 2);
        }
    }
    if new {
        keep_private(site);
    }
    0
}

/// `ns scaffold --project <ws> [--records-folder <folder>] [--list] [<file>...]`. Exit 0 done,
/// 1 usage, 2 refused.
pub fn run(args: &[String]) -> u8 {
    let asked = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    if asked.list {
        for (_, file, _) in TEMPLATES {
            println!("{file}");
        }
        return 0;
    }
    let new = !has_records(&asked.project);
    let site = match opened(&asked.project, asked.records.as_deref()) {
        Ok(site) => site,
        Err(code) => return code,
    };
    if asked.receipts {
        if let Err(code) = complete_ignores(&site) {
            return code;
        }
        if asked.keys.is_empty() {
            return 0;
        }
    }
    crate::rules::catalog::share_or_say(crate::installed::plugin::root().as_deref());
    match scaffold(&site, &asked.keys) {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
            settle_sharing(&site, &asked.keys, new)
        }
        Err((code, message)) => {
            eprintln!("{message}");
            code
        }
    }
}
