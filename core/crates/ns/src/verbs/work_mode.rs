//! `ns work-mode`: the work mode Setup offers for a project folder. Writes nothing.

use std::path::Path;

use nightshift_infra::work_mode::{propose, ProposeError};

const USAGE: &str =
    "work-mode.sh — the work mode Setup offers for a project folder. Writes nothing.

  work-mode.sh --project DIR

Prints `repository` when DIR is a Git repository or holds one in an immediate non-hidden child,
otherwise `artifact`. A disposable scratch path gets no mode.

Exit: 0 printed · 1 usage, or DIR cannot be read · 2 DIR is a disposable scratch path
";

pub fn run(args: &[String]) -> u8 {
    let mut project = String::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("work-mode: --project needs a value");
                    return 1;
                };
                project.clone_from(value);
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => {
                eprintln!("work-mode: unknown argument: {other}");
                return 1;
            }
        }
    }
    if project.is_empty() {
        eprintln!("work-mode: --project is required");
        return 1;
    }
    match propose(Path::new(&project)) {
        Ok(mode) => {
            println!("{}", mode.as_str());
            0
        }
        Err(ProposeError::Scratch) => {
            eprintln!("work-mode: {project} is a disposable scratch path - create nothing there");
            2
        }
        Err(ProposeError::Unreadable) => {
            eprintln!("work-mode: cannot read {project}");
            1
        }
    }
}
