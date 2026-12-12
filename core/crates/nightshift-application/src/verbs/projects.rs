//! `ns projects`: the person's Nightshift projects, one absolute path per line.

use nightshift_infra::projects::{change, found, list, Change};

const USAGE: &str = include_str!("../../usage/projects.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let (mut project, mut command, mut folder): (Option<String>, Option<String>, Option<String>) =
        (None, None, None);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    return fail("projects: --project needs a value", 1);
                };
                project = Some(value.clone());
                i += 2;
                continue;
            }
            "list" | "add" | "remove" | "found" | "import" => {
                if command.is_some() {
                    return fail(&format!("projects: unknown argument: {arg}"), 1);
                }
                command = Some(arg.to_owned());
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other if other.starts_with('-') => {
                return fail(&format!("projects: unknown argument: {other}"), 1)
            }
            other => {
                if folder.is_some() {
                    return fail(&format!("projects: unknown argument: {other}"), 1);
                }
                folder = Some(other.to_owned());
            }
        }
        i += 1;
    }
    let command = command.unwrap_or_else(|| "list".to_owned());
    if matches!(command.as_str(), "list" | "found" | "import") && folder.is_some() {
        return fail(&format!("projects: {command} takes no folder"), 1);
    }
    if command == "add" && folder.is_none() {
        folder = project.or_else(|| {
            std::env::current_dir()
                .ok()
                .and_then(|d| std::fs::canonicalize(d).ok())
                .map(|d| d.to_string_lossy().into_owned())
        });
        if folder.is_none() {
            return fail("projects: add needs a folder", 1);
        }
    }
    if command == "remove" && folder.is_none() {
        return fail("projects: remove needs a folder", 1);
    }
    let print_all = |lines: Vec<String>| {
        for line in lines {
            println!("{line}");
        }
    };
    match command.as_str() {
        "list" => match list() {
            Ok(lines) => print_all(lines),
            Err(e) => return fail(&format!("projects: {e}"), 2),
        },
        "found" => match found() {
            Ok(lines) => print_all(lines),
            Err(e) => return fail(&format!("projects: {e}"), 2),
        },
        "import" => {
            let folders = match found() {
                Ok(folders) => folders,
                Err(e) => return fail(&format!("projects: {e}"), 2),
            };
            let mut code = 0;
            for folder in folders {
                match change(Change::Add, &folder) {
                    Ok(line) => println!("{line}"),
                    Err(e) => {
                        eprintln!("{e}");
                        code = 2;
                    }
                }
            }
            return code;
        }
        op => {
            let op = if op == "add" {
                Change::Add
            } else {
                Change::Remove
            };
            match change(op, folder.as_deref().unwrap_or_default()) {
                Ok(line) => println!("{line}"),
                Err(e) => return fail(&e, 2),
            }
        }
    }
    0
}
