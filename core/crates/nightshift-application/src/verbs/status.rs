//! `ns status`: the shift's status for the Status skill. In a workspace that keeps runs, every run
//! gets one line, then the facts of the run named with `--run`, by `NIGHTSHIFT_RUN`, or the only
//! one; with several runs and none named, the run lines are the report. Exit 0 report printed, 1
//! usage.

use nightshift_domain::layout::{run_dir, run_name_ok, runs};
use nightshift_infra::site::Site;
use nightshift_infra::status;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/status.txt");

fn fail(message: &str) -> u8 {
    eprintln!("status: {message}");
    1
}

/// `ns status --project DIR [--run NAME]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut named) = (super::default_project(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--run") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"));
                };
                if a == "--project" {
                    project = v.into();
                } else {
                    v.clone_into(&mut named);
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    let Ok(host) = std::fs::canonicalize(&project) else {
        return fail(&format!("cannot cd to {}", project.display()));
    };
    let workspace = workspace_root(&host).unwrap_or_else(|_| host.clone());
    if !workspace
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        print!("{}", status::missing(&workspace));
        return 0;
    }
    let site = match Site::open(&workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    if !site.keeps_runs() {
        print!("{}", status::report(&site));
        return 0;
    }
    if named.is_empty() {
        named = super::named_run().unwrap_or_default();
    }
    let all = runs(site.state());
    if !named.is_empty() {
        let known = run_name_ok(&named)
            && run_dir(site.state(), &named).is_some_and(|d| site.state().root().join(d).is_dir());
        if !known {
            let list = if all.is_empty() {
                "none".to_owned()
            } else {
                all.join(" ")
            };
            return fail(&format!("no run named {named}; runs: {list}"));
        }
        print!("{}", status::report(&site.for_run(&named)));
        return 0;
    }
    match site.selected_run() {
        Some(only) => print!("{}", status::report(&site.for_run(&only))),
        None => print!("{}", status::runs_only(&site)),
    }
    0
}
