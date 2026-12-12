//! `ns retain-history`: preview, or with `--apply` perform, history retention. The preview lists
//! each eligible path, its age and the rule that governs it; `--apply` removes only that list,
//! and only while no run is armed. Exit 0 previewed or applied, 1 usage, 2 armed or refused, 3 the
//! removal failed.

use std::fs;

use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::retention::{self, Rule, Stopped};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::kind;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/retain-history.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("retain-history: {message}");
    code
}

/// `ns retain-history [--project DIR] [--apply]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut apply) = (super::default_project(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return fail("--project needs a value", 1);
                };
                project = v.into();
                i += 2;
            }
            "--apply" => {
                apply = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
    }
    let Ok(host) = fs::canonicalize(&project) else {
        return fail(&format!("cannot cd to {}", project.display()), 1);
    };
    let linked = fs::symlink_metadata(host.join(nightshift_domain::layout::LINK_FILE)).is_ok();
    let workspace = if linked {
        match workspace_root(&host) {
            Ok(w) => w,
            Err(_) => {
                return fail(
                    "invalid .nightshift-link — Nightshift will not guess a workspace",
                    2,
                )
            }
        }
    } else {
        host
    };
    match kind(&workspace) {
        k @ (StateKind::Malformed | StateKind::Future) => return fail(&refuse_message(k), 2),
        StateKind::Absent => {
            return fail(&format!("no .nightshift/ at {}", workspace.display()), 2)
        }
        _ => {}
    }
    let site = match Site::open(&workspace, None) {
        Ok(s) => s,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}"), 2),
    };
    report(&site, apply)
}

fn report(site: &Site, apply: bool) -> u8 {
    let log_days = retention::days(site, Rule::RuntimeLog);
    let arch_days = retention::days(site, Rule::Archive);
    let armed = retention::armed_run(site);
    println!("Nightshift retention preview");
    println!("Workspace:      {}", site.workspace().display());
    println!("runtimeLogDays: {log_days}");
    println!("archiveDays:    {arch_days}");
    match &armed {
        Some(run) => {
            println!(
                "Armed:          yes ({run}) — deletion is refused until every run is unarmed"
            );
        }
        None => println!("Armed:          no"),
    }
    println!();
    let eligible = retention::eligible(site);
    if eligible.is_empty() {
        println!("Eligible: none");
        if log_days == "0" && arch_days == "0" {
            println!("Both rules are 0 (keep forever). Upgrading changes nothing until the owner opts in.");
        }
        return 0;
    }
    println!("Eligible");
    for e in &eligible {
        println!(
            "  {}  age={}d  rule={}:{}",
            e.rel,
            e.age,
            e.rule.label(),
            e.days
        );
    }
    if !apply {
        println!("\nDry run. Re-run with --apply after explicit confirmation to delete only the listed paths.");
        return 0;
    }
    if let Some(run) = armed {
        if run == "workspace" {
            return fail("refuse to delete while the shift is armed", 2);
        }
        return fail(
            &format!("refuse to delete while the shift is armed (run {run})"),
            2,
        );
    }
    match retention::apply(site) {
        Ok(()) => {
            println!("\nDeleted the eligible allowlisted paths.");
            0
        }
        Err(Stopped::Armed) => fail("refuse to delete while a run is armed", 2),
        Err(Stopped::Failed(why)) => {
            eprintln!("retain-history: {why}");
            fail("refused or failed to delete a target", 3)
        }
    }
}
