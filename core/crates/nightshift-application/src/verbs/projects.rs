//! `ns projects`: the person's Nightshift projects, one absolute path per line.

use crate::project::projects::{change, found, list, Change, Did};

const USAGE: &str = include_str!("../../usage/projects.txt");

/// Lists a folder inside a project as a project of its own.
const OWN: &str = "--own";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        command,
        folder,
        own,
    } = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let command = command.unwrap_or_else(|| "list".to_owned());
    let is_named = folder.is_some();
    let folder = match folder_for(&command, folder, project) {
        Ok(folder) => folder,
        Err(code) => return code,
    };
    match command.as_str() {
        "list" => print_all(list()),
        "found" => print_all(found()),
        "import" => import(),
        op => {
            let folder = folder.unwrap_or_default();
            match op {
                "add" if own => changed(Change::AddAsOwn, &folder),
                "add" if is_named => changed(Change::Add, &folder),
                "add" => add_project_of(&folder),
                _ => changed(Change::Remove, &folder),
            }
        }
    }
}

/// Adds the project the folder `folder` belongs to: itself, or the one it is inside. It is where the
/// verb runs, and nobody named it as the project.
fn add_project_of(folder: &str) -> u8 {
    match change(Change::Add, folder) {
        Ok(done) if done.did == Did::Inside => changed(Change::Add, &done.path),
        Ok(done) => {
            println!("{done}");
            0
        }
        Err(e) => fail(&e, 2),
    }
}

/// Does `op` with `folder` and prints what it came to.
fn changed(op: Change, folder: &str) -> u8 {
    match change(op, folder) {
        Ok(done) if done.did == Did::Inside => fail(
            &format!(
                "projects: {folder} is inside the project {}: add that folder, or list this one as a project of its own with add {OWN}",
                done.path
            ),
            2,
        ),
        Ok(done) => {
            println!("{done}");
            0
        }
        Err(e) => fail(&e, 2),
    }
}

/// What `ns projects` is asked: the project, the command and the folder, each when named, and
/// whether a folder inside a project is added as one of its own.
struct Asked {
    project: Option<String>,
    command: Option<String>,
    folder: Option<String>,
    own: bool,
}

/// What the arguments ask; the exit status when they ask for the usage or are not ones the verb
/// takes.
fn parse(args: &[String]) -> Result<Asked, u8> {
    let (mut project, mut command, mut folder, mut own) = (None, None, None, false);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(fail("projects: --project needs a value", 1));
                };
                project = Some(value.clone());
                i += 1;
            }
            OWN => own = true,
            "list" | "add" | "remove" | "found" | "import" => {
                once(&mut command, arg)?;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other if other.starts_with('-') => {
                return Err(fail(&format!("projects: unknown argument: {other}"), 1))
            }
            other => once(&mut folder, other)?,
        }
        i += 1;
    }
    if own && command.as_deref() != Some("add") {
        return Err(fail(&format!("projects: {OWN} goes with add"), 1));
    }
    Ok(Asked {
        project,
        command,
        folder,
        own,
    })
}

/// Keeps `arg` in `slot`, which takes one argument only.
fn once(slot: &mut Option<String>, arg: &str) -> Result<(), u8> {
    if slot.is_some() {
        return Err(fail(&format!("projects: unknown argument: {arg}"), 1));
    }
    *slot = Some(arg.to_owned());
    Ok(())
}

/// The folder `command` acts on: none for the commands that take none, and for `add` the
/// project, or the folder the verb runs in, when no folder is named.
fn folder_for(
    command: &str,
    folder: Option<String>,
    project: Option<String>,
) -> Result<Option<String>, u8> {
    if matches!(command, "list" | "found" | "import") && folder.is_some() {
        return Err(fail(&format!("projects: {command} takes no folder"), 1));
    }
    if folder.is_some() {
        return Ok(folder);
    }
    match command {
        "add" => project
            .or_else(|| {
                crate::system::env::current_dir()
                    .ok()
                    .and_then(|d| crate::system::fs::resolved(d).ok())
                    .map(|d| d.to_string_lossy().into_owned())
            })
            .map(Some)
            .ok_or_else(|| fail("projects: add needs a folder", 1)),
        "remove" => Err(fail("projects: remove needs a folder", 1)),
        _ => Ok(None),
    }
}

/// Prints each line, or names the failure.
fn print_all(lines: Result<Vec<String>, String>) -> u8 {
    match lines {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            0
        }
        Err(e) => fail(&format!("projects: {e}"), 2),
    }
}

/// Adds every project found, each on its own; one that is not added is named and fails the command.
fn import() -> u8 {
    let folders = match found() {
        Ok(folders) => folders,
        Err(e) => return fail(&format!("projects: {e}"), 2),
    };
    let mut code = 0;
    for folder in folders {
        code = code.max(changed(Change::AddAsOwn, &folder));
    }
    code
}
