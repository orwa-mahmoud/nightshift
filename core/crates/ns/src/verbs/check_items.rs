//! `ns check-items`: check the shape of drafted items before they are promoted. Read-only.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use nightshift_domain::budget;
use nightshift_domain::check_items::{events, Event};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/check-items.txt");

pub fn run(args: &[String]) -> u8 {
    let (mut project, mut file) = (String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--file") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("check-items: {flag} needs a value");
                    return 1;
                };
                if flag == "--project" {
                    project.clone_from(value);
                } else {
                    file.clone_from(value);
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => {
                eprintln!("check-items: unknown argument: {other}");
                return 1;
            }
        }
    }
    if project.is_empty() {
        eprintln!("check-items: --project is required");
        return 1;
    }
    let file = if file.is_empty() {
        let Ok(workspace) = workspace_root(&PathBuf::from(&project)) else {
            eprintln!("check-items: no workspace at {project}");
            return 1;
        };
        let site = match Site::open(&workspace, super::named_run()) {
            Ok(site) => site,
            Err(error) => {
                eprintln!("check-items: {error}");
                return 1;
            }
        };
        site.path("drafting-table").unwrap_or_default()
    } else {
        PathBuf::from(file)
    };
    let text = if is_plain_file(&file) {
        fs::read_to_string(&file).ok()
    } else {
        None
    };
    let Some(text) = text else {
        println!("no items to check: {} is not there", file.display());
        return 0;
    };
    print!("{}", report(&text));
    0
}

fn report(text: &str) -> String {
    let mut out = String::new();
    let (mut items, mut with, mut outside) = (0, 0, 0);
    let mut label: Option<String> = None;
    let mut findings = 0;
    let close =
        |label: &mut Option<String>, findings: usize, with: &mut usize, out: &mut String| {
            if let Some(name) = label.take() {
                if findings == 0 {
                    let _ = writeln!(out, "{name}: ok");
                } else {
                    *with += 1;
                }
            }
        };
    for event in events(text) {
        match event {
            Event::Item(name) => {
                close(&mut label, findings, &mut with, &mut out);
                label = Some(name);
                findings = 0;
                items += 1;
            }
            Event::Find(finding) => {
                let _ = writeln!(out, "{}: {finding}", label.as_deref().unwrap_or_default());
                findings += 1;
            }
            Event::Budget(text) => {
                if budget::parse(&text).is_err() {
                    let _ = writeln!(
                        out,
                        "{}: Budget: does not parse ({text})",
                        label.as_deref().unwrap_or_default()
                    );
                    findings += 1;
                }
            }
            Event::Outside(line) => {
                close(&mut label, findings, &mut with, &mut out);
                let _ = writeln!(
                    out,
                    "line {line}: a checkbox outside an item line counts as an open item"
                );
                outside += 1;
            }
        }
    }
    close(&mut label, findings, &mut with, &mut out);
    if items == 0 && outside == 0 {
        return "no items to check\n".to_owned();
    }
    let _ = write!(out, "checked {items} items: {with} with findings");
    match outside {
        0 => {}
        1 => out.push_str(", 1 stray checkbox"),
        n => {
            let _ = write!(out, ", {n} stray checkboxes");
        }
    }
    out.push('\n');
    out
}
