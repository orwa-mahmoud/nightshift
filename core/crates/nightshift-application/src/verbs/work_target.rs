//! `ns work-target`: records the folder a project's shifts work in, or the repositories a
//! workspace's do, and its work mode.

use std::path::Path;

use nightshift_domain::repositories::record_line;
use nightshift_infra::repositories::Chosen;
use nightshift_infra::setup::{record_work_target, record_workspace, RecordError};
use nightshift_infra::site::Site;
use nightshift_infra::work_mode::WorkMode;

use super::scaffold;

const USAGE: &str = include_str!("../../usage/work-target.txt");

struct Opts {
    project: String,
    target: String,
    mode: WorkMode,
    repositories: Vec<Chosen>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let (mut project, mut target, mut repositories) = (String::new(), String::new(), Vec::new());
    let mut mode = WorkMode::Repository.as_str().to_owned();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--path" | "--mode" | "--repository") => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{flag} needs a value"))?;
                match flag {
                    "--project" => project.clone_from(value),
                    "--path" => target.clone_from(value),
                    "--repository" => repositories.push(Chosen::parse(value)),
                    _ => mode.clone_from(value),
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(String::new());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if project.is_empty() {
        return Err("--project is required".into());
    }
    if target.is_empty() && mode != WorkMode::Workspace.as_str() {
        return Err("--path is required".into());
    }
    let mode = WorkMode::parse(&mode)
        .ok_or_else(|| format!("--mode is repository, artifact or workspace, not {mode}"))?;
    if mode != WorkMode::Workspace && !repositories.is_empty() {
        return Err("--repository goes with --mode workspace".into());
    }
    if mode == WorkMode::Workspace && !target.is_empty() {
        return Err(
            "--mode workspace works in the project folder itself; name its repositories with --repository in place of --path"
                .into(),
        );
    }
    Ok(Opts {
        project,
        target,
        mode,
        repositories,
    })
}

/// Records what `o` names and prints it.
fn record(site: &Site, o: &Opts) -> Result<(), RecordError> {
    let mode = o.mode.as_str();
    if o.mode == WorkMode::Workspace {
        let repositories = record_workspace(site, &o.repositories)?;
        println!("work-target {} mode {mode}", site.workspace().display());
        for repository in &repositories {
            println!("{}", record_line(repository));
        }
    } else {
        let top = record_work_target(site, Path::new(&o.target), o.mode)?;
        println!("work-target {} mode {mode}", top.display());
    }
    Ok(())
}

/// Why the folder `o` names cannot be recorded in its mode.
fn unusable(o: &Opts, error: Option<&std::io::Error>) -> String {
    let target = &o.target;
    match o.mode {
        WorkMode::Artifact => format!("could not record {target} as an artifact work target - it must be an existing folder"),
        WorkMode::Repository => format!("could not record {target} as a repository work target - it must be inside a Git repository"),
        WorkMode::Workspace => format!(
            "could not record the repositories of {}: {}",
            o.project,
            error.map_or_default(ToString::to_string)
        ),
    }
}

pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("work-target: {why}");
            }
            return 1;
        }
    };
    let site = match Site::open(Path::new(&o.project), super::named_shift()) {
        Ok(site) => site,
        Err(error) => {
            eprintln!("work-target: {error}");
            return 1;
        }
    };
    // Setup records the work target before it writes any file, so the folder may be made here.
    let new = !scaffold::has_records(Path::new(&o.project));
    match record(&site, &o) {
        Ok(()) => {
            if new {
                scaffold::keep_private(&site);
            }
            0
        }
        Err(RecordError::Scratch) => {
            let folder = if o.target.is_empty() {
                &o.project
            } else {
                &o.target
            };
            eprintln!(
                "work-target: {folder} is a disposable scratch path - record a persistent folder"
            );
            2
        }
        Err(RecordError::Repositories(wrong)) => {
            for why in wrong {
                eprintln!("work-target: {why}");
            }
            1
        }
        Err(RecordError::Unusable(error)) => {
            eprintln!("work-target: {}", unusable(&o, error.as_ref()));
            1
        }
    }
}
