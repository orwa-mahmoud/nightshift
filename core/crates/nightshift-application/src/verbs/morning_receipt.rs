//! `ns morning-receipt`: the compact receipt for one shift, in Markdown.

use std::path::PathBuf;

use nightshift_infra::control;
use nightshift_infra::morning::{Page, VIEWS};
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
    let mut project = super::default_project();
    let (mut view, mut out) = (String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--view" | "--out" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                match a {
                    "--project" => project = PathBuf::from(v),
                    "--view" => v.clone_into(&mut view),
                    _ => v.clone_into(&mut out),
                }
                i += 2;
            }
            "-h" | "--help" => return usage(),
            _ => {
                eprintln!("morning-receipt: unknown argument: {a}");
                return usage();
            }
        }
    }
    if !view.is_empty() && !VIEWS.contains(&view.as_str()) {
        return die("view must be owner, reviewer, release, or artifact", 1);
    }
    if !project.is_dir() {
        return die(&format!("cannot cd to {}", project.display()), 1);
    }
    let workspace = match control::resolve(&project) {
        Ok(r) => r.workspace,
        Err(2) => {
            return die(
                "invalid .nightshift-link — Nightshift will not guess a workspace",
                2,
            )
        }
        Err(_) => return die(&format!("cannot cd to {}", project.display()), 1),
    };
    if !workspace
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        return die(
            &format!(
                "no .nightshift/ at {} — run setup first",
                workspace.display()
            ),
            2,
        );
    }
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        return die(
            &format!(
                "no .nightshift/ at {} — run setup first",
                workspace.display()
            ),
            2,
        );
    };
    let md = Page::gather(&site, &view).markdown();
    if out.is_empty() {
        print!("{md}");
        return 0;
    }
    let path = PathBuf::from(&out);
    if out.contains('/') {
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return die(&format!("cannot write {out}"), 2);
            }
        }
    }
    if nightshift_infra::write::replace(&path, &md).is_err() {
        return die(&format!("cannot write {out}"), 2);
    }
    println!("{out}");
    0
}
