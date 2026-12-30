//! `ns delete-shift`: what deleting one paused or finished shift would take, and the delete itself.
//! `--check` writes nothing. The delete needs `--name` with the shift's folder name, and takes only
//! the worktrees, uncommitted work and branches named.

use std::path::PathBuf;

use crate::filing::delete_shift::{self, Asked};
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/delete-shift.txt");

pub const VERB: &str = "delete-shift";

pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace_root(&asked.project) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("{VERB}: {e}");
            return 2;
        }
    };
    let Some(shift) = asked.shift.clone() else {
        eprintln!("{VERB}: name the shift with --shift");
        return 1;
    };
    let site = match Site::choose(&workspace, Some(shift.clone())) {
        Ok(site) => site,
        Err(error) => {
            eprintln!("{VERB}: {error}");
            return 2;
        }
    };
    if asked.check {
        return match delete_shift::preview(&site, &shift) {
            Ok(preview) => {
                print_preview(&preview);
                0
            }
            Err(why) => {
                eprintln!("{VERB}: {why}");
                2
            }
        };
    }
    match delete_shift::delete(&site, &shift, &asked.delete) {
        Ok(()) => {
            println!("deleted {shift}");
            0
        }
        Err(why) => {
            println!("refuse delete {why}");
            println!("repair put right what the refusal names, then run this again");
            2
        }
    }
}

struct Parsed {
    project: PathBuf,
    shift: Option<String>,
    check: bool,
    delete: Asked,
}

fn parse(args: &[String]) -> Result<Parsed, u8> {
    let mut project = super::default_project();
    let mut shift = super::named_shift();
    let mut check = false;
    let mut delete = Asked::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            "--check" => {
                check = true;
                i += 1;
            }
            flag @ ("--project"
            | "--shift"
            | "--name"
            | "--worktree"
            | "--uncommitted"
            | "--branch"
            | "--shown-uncommitted"
            | "--shown-file") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("{VERB}: {flag} needs a value");
                    return Err(1);
                };
                match flag {
                    "--project" => project = PathBuf::from(value),
                    "--shift" => shift = Some(value.clone()),
                    "--name" => delete.name.clone_from(value),
                    "--worktree" => delete.worktrees.push(value.clone()),
                    "--uncommitted" => delete.uncommitted.push(value.clone()),
                    "--shown-uncommitted" => delete.shown.push((value.clone(), Vec::new())),
                    "--shown-file" => {
                        let Some((_, files)) = delete.shown.last_mut() else {
                            eprintln!("{VERB}: --shown-file follows --shown-uncommitted");
                            return Err(1);
                        };
                        files.push(value.clone());
                    }
                    _ => delete.branches.push(value.clone()),
                }
                i += 2;
            }
            other => {
                eprintln!("{VERB}: unknown argument: {other}");
                return Err(1);
            }
        }
    }
    if !check && delete.name.is_empty() {
        eprintln!("{VERB}: type the shift's name with --name");
        return Err(1);
    }
    Ok(Parsed {
        project,
        shift,
        check,
        delete,
    })
}

fn print_preview(preview: &delete_shift::Preview) {
    println!("shift {}", preview.name);
    if let Some(who) = &preview.at_work {
        println!("at work {who}");
    }
    for one in &preview.worktrees {
        println!("worktree {} {}", one.path, one.branch);
        for file in &one.uncommitted {
            println!("uncommitted {} {file}", one.path);
        }
    }
    for one in &preview.branches {
        if one.merged {
            println!(
                "branch {} merged into {}",
                one.name,
                one.into.as_deref().unwrap_or("HEAD")
            );
        } else {
            println!("branch {} commits lost {}", one.name, one.commits_lost);
        }
    }
    for one in &preview.stays {
        println!("stays {} {} {}", one.kind, one.path, one.said);
    }
}
