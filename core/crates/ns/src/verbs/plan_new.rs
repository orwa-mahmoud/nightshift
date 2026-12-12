//! `ns plan-new`: start a named plan from the shipped template, or from a run's open items.

use nightshift_infra::plans::{start, Source, Started};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/plan-new.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("plan-new: {message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let (mut project, mut name, mut from_run, mut from_set) =
        (String::new(), String::new(), String::new(), false);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--name" | "--from-run" => {
                let Some(value) = args.get(i + 1) else {
                    return fail(&format!("{arg} needs a value"), 1);
                };
                match arg {
                    "--project" => value.clone_into(&mut project),
                    "--name" => value.clone_into(&mut name),
                    _ => {
                        from_set = true;
                        value.clone_into(&mut from_run);
                    }
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
    }
    if project.is_empty() {
        return fail("--project is required", 1);
    }
    let (name, from_run) = (
        name.replace(['\r', '\n'], ""),
        from_run.replace(['\r', '\n'], ""),
    );
    let blank = |s: &str| s.trim().is_empty();
    if from_set && blank(&from_run) {
        return fail("--from-run needs a value", 1);
    }
    if !blank(&from_run) && !blank(&name) {
        return fail("pass --name or --from-run, not both", 1);
    }
    if blank(&from_run) && blank(&name) {
        return fail("--name is required", 1);
    }
    let Ok(workspace) = workspace_root(std::path::Path::new(&project)) else {
        return fail(&format!("no workspace at {project}"), 1);
    };
    let ns = workspace.join(".nightshift");
    if !ns.is_dir() || std::fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return fail(
            &format!(
                "no .nightshift/ at {} — run Setup first",
                workspace.display()
            ),
            1,
        );
    }
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        return fail(
            &format!(
                "no .nightshift/ at {} — run Setup first",
                workspace.display()
            ),
            1,
        );
    };
    let source = if blank(&from_run) {
        Source::Name(&name)
    } else {
        Source::Run(&from_run)
    };
    match start(&site, &source) {
        Ok(started) => {
            let file = started
                .file()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let word = if matches!(started, Started::Wrote(_)) {
                "wrote"
            } else {
                "kept"
            };
            println!("{word} {}/{file}", site.name("plans"));
            0
        }
        Err((code, message)) => {
            eprintln!("{message}");
            code
        }
    }
}
