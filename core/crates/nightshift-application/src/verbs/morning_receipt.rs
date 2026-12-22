//! `ns morning-receipt`: the compact receipt for one shift, in Markdown.

use std::path::{Path, PathBuf};

use nightshift_infra::control;
use nightshift_infra::morning::{Page, VIEWS};
use nightshift_infra::shared_text::kept;
use nightshift_infra::site::Site;

const USAGE: &str = include_str!("../../usage/morning-receipt.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

fn die(message: &str, code: u8) -> u8 {
    eprintln!("morning-receipt: {message}");
    code
}

/// `ns morning-receipt [--project DIR] [--view owner|reviewer|release|artifact] [--out PATH]`.
/// Exit 0 ok, 1 usage, 2 a contract failure.
pub fn run(args: &[String]) -> u8 {
    let (project, view, out) = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    if !view.is_empty() && !VIEWS.contains(&view.as_str()) {
        return die("view must be owner, reviewer, release, or artifact", 1);
    }
    let site = match site(&project) {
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

/// The project, the view and the output path the arguments name; the exit status when they ask
/// for the usage or are not ones the verb takes.
fn parse(args: &[String]) -> Result<(PathBuf, String, String), u8> {
    let mut project = super::default_project();
    let (mut view, mut out) = (String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--view" | "--out" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage());
                };
                match a {
                    "--project" => project = PathBuf::from(v),
                    "--view" => v.clone_into(&mut view),
                    _ => v.clone_into(&mut out),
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
    Ok((project, view, out))
}

/// The site of the workspace `project` resolves to; the exit status when there is none.
fn site(project: &Path) -> Result<Site, u8> {
    if !project.is_dir() {
        return Err(die(&format!("cannot cd to {}", project.display()), 1));
    }
    let workspace = match control::resolve(project) {
        Ok(r) => r.workspace,
        Err(2) => {
            return Err(die(
                "invalid .nightshift-link — Nightshift will not guess a workspace",
                2,
            ))
        }
        Err(_) => return Err(die(&format!("cannot cd to {}", project.display()), 1)),
    };
    let no_state = || {
        die(
            &format!(
                "no .nightshift/ at {} — run setup first",
                workspace.display()
            ),
            2,
        )
    };
    if !workspace
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        return Err(no_state());
    }
    Site::open(&workspace, super::named_shift()).map_err(|_| no_state())
}

/// Writes the page to `out`, making the folder it names first.
fn write_page(out: &str, md: &str) -> std::io::Result<()> {
    let path = PathBuf::from(out);
    if out.contains('/') {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    nightshift_infra::write::replace(&path, md)
}
