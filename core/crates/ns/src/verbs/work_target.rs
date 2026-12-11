//! `ns work-target`: records the folder a project's shifts work in, and its work mode.

use std::path::Path;

use nightshift_infra::setup::{record_work_target, RecordError};
use nightshift_infra::site::Site;
use nightshift_infra::work_mode::WorkMode;

const USAGE: &str =
    "work-target.sh — records the folder a project's shifts work in, and its work mode.

  work-target.sh --project DIR --path TARGET [--mode repository|artifact]

Writes TARGET's absolute canonical path to the project's work-target record and the mode
(default repository) to its work-mode record, then prints `work-target <path> mode <mode>`. In
repository mode TARGET is the top of the Git repository that holds it; in artifact mode it is
TARGET itself, which must be a folder.

Exit: 0 recorded · 1 usage, or TARGET is not a repository (or, in artifact mode, not a folder),
      or the records could not be written · 2 TARGET is a disposable scratch path
";

pub fn run(args: &[String]) -> u8 {
    let (mut project, mut target, mut mode) =
        (String::new(), String::new(), "repository".to_owned());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--path" | "--mode") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("work-target: {flag} needs a value");
                    return 1;
                };
                match flag {
                    "--project" => project.clone_from(value),
                    "--path" => target.clone_from(value),
                    _ => mode.clone_from(value),
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => {
                eprintln!("work-target: unknown argument: {other}");
                return 1;
            }
        }
    }
    if project.is_empty() {
        eprintln!("work-target: --project is required");
        return 1;
    }
    if target.is_empty() {
        eprintln!("work-target: --path is required");
        return 1;
    }
    let mode = match mode.as_str() {
        "repository" => WorkMode::Repository,
        "artifact" => WorkMode::Artifact,
        other => {
            eprintln!("work-target: --mode is repository or artifact, not {other}");
            return 1;
        }
    };
    let site = match Site::open(Path::new(&project), super::named_run()) {
        Ok(site) => site,
        Err(error) => {
            eprintln!("work-target: {error}");
            return 1;
        }
    };
    match record_work_target(&site, Path::new(&target), mode) {
        Ok(top) => {
            println!("work-target {} mode {}", top.display(), mode.as_str());
            0
        }
        Err(RecordError::Scratch) => {
            eprintln!(
                "work-target: {target} is a disposable scratch path - record a persistent folder"
            );
            2
        }
        Err(RecordError::Unusable(_)) => {
            match mode {
                WorkMode::Artifact => eprintln!(
                    "work-target: could not record {target} as an artifact work target - it must be an existing folder"
                ),
                WorkMode::Repository => eprintln!(
                    "work-target: could not record {target} as a repository work target - it must be inside a Git repository"
                ),
            }
            1
        }
    }
}
