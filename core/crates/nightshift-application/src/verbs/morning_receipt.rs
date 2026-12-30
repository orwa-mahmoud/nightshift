//! `ns morning-receipt`: the compact receipt for one shift, in Markdown.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::project::workspace::{no_records, records_folder, WorkspaceError};
use crate::receipt::morning::{Page, VIEWS};
use crate::record::shared_text::kept;
use crate::shift::control;

const USAGE: &str = include_str!("../../usage/morning-receipt.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

fn die(message: &str, code: u8) -> u8 {
    eprintln!("morning-receipt: {message}");
    code
}

/// What the arguments ask for: which shift's page, for which reader, and the file it goes to.
struct Asked {
    project: PathBuf,
    shift: Option<String>,
    view: String,
    out: String,
}

/// `ns morning-receipt [--shift NAME] [--project DIR] [--view owner|reviewer|release|artifact] [--out PATH]`.
/// Exit 0 ok, 1 usage, 2 a contract failure.
pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        shift,
        view,
        out,
    } = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    if !view.is_empty() && !VIEWS.contains(&view.as_str()) {
        return die("view must be owner, reviewer, release, or artifact", 1);
    }
    let site = match site(&project, shift) {
        Ok(site) => site,
        Err(code) => return code,
    };
    let md = Page::gather(&site, &view).markdown();
    if out.is_empty() {
        print!("{md}");
        return 0;
    }
    let page = std::path::absolute(&out).unwrap_or_else(|_| PathBuf::from(&out));
    if write_page(&out, &kept(&site, &page, &md)).is_err() {
        return die(&format!("cannot write {out}"), 2);
    }
    println!("{out}");
    0
}

/// What the arguments name; the exit status when they ask for the usage or are not ones the verb
/// takes.
fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        shift: None,
        view: String::new(),
        out: String::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--shift" | "--view" | "--out" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage());
                };
                match a {
                    "--project" => asked.project = PathBuf::from(v),
                    "--shift" => asked.shift = Some(v.clone()),
                    "--view" => v.clone_into(&mut asked.view),
                    _ => v.clone_into(&mut asked.out),
                }
                i += 2;
            }
            "-h" | "--help" => return Err(usage()),
            _ => {
                eprintln!("morning-receipt: unknown argument: {a}");
                return Err(usage());
            }
        }
    }
    Ok(asked)
}

/// The shift the page is about, in the workspace `project` resolves to; the exit status when there is
/// none.
fn site(project: &Path, shift: Option<String>) -> Result<Site, u8> {
    if !project.holds_folder() {
        return Err(die(&format!("cannot cd to {}", project.display()), 1));
    }
    let workspace = match control::resolve(project) {
        Ok(r) => r.workspace,
        Err(WorkspaceError::Project(_)) => {
            return Err(die(&format!("cannot cd to {}", project.display()), 1))
        }
        Err(e) => return Err(die(&e.to_string(), 2)),
    };
    if !records_folder(&workspace).holds_folder() {
        let none = format!("{} — run setup first", no_records(&workspace));
        return Err(die(&none, 2));
    }
    Site::choose(&workspace, shift).map_err(|e| die(&e, 2))
}

/// Writes the page to `out`, making the folder it names first.
fn write_page(out: &str, md: &str) -> std::io::Result<()> {
    let path = PathBuf::from(out);
    if out.contains('/') {
        if let Some(parent) = path.parent() {
            crate::system::fs::create_dir_all(parent)?;
        }
    }
    crate::system::write::replace(&path, md)
}
