//! `ns doctor`: the read-only diagnosis of a site; it prints what Nightshift sees and never
//! repairs. In a workspace that keeps runs it checks the run named with `--run`, by
//! `NIGHTSHIFT_RUN`, or the only one; with several runs and none named, one report per run.
//! Exit 0 report printed, 1 usage.

use std::fs;

use nightshift_domain::layout::{run_dir, run_name_ok, runs};
use nightshift_infra::doctor::{self, Finding, Origin};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/doctor.txt");

fn fail(message: &str) -> u8 {
    eprintln!("doctor: {message}");
    1
}

/// The findings of one report as the Health page reads them, under the run they are about.
fn findings_json(run: Option<&str>, findings: &[Finding]) -> serde_json::Value {
    serde_json::json!({
        "run": run,
        "findings": findings.iter().map(|f| serde_json::json!({
            "level": f.level.word(),
            "area": f.area,
            "text": f.text,
            "action": f.action,
            "fix": f.fix,
        })).collect::<Vec<_>>(),
    })
}

/// One report, printed as text, or kept as its findings when `--json` asked for them.
struct Output {
    json: bool,
    reports: Vec<serde_json::Value>,
}

impl Output {
    fn one(&mut self, run: Option<&str>, (text, findings): (String, Vec<Finding>)) {
        if self.json {
            self.reports.push(findings_json(run, &findings));
        } else {
            print!("{text}");
        }
    }

    fn done(self) -> u8 {
        if self.json {
            println!("{}", serde_json::Value::Array(self.reports));
        }
        0
    }
}

/// `ns doctor [--project DIR] [--run NAME] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut named) = (super::default_project(), String::new());
    let mut out = Output {
        json: false,
        reports: Vec::new(),
    };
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
            "--json" => {
                out.json = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    let Ok(host) = fs::canonicalize(&project) else {
        return fail(&format!("cannot cd to {}", project.display()));
    };
    let linked = fs::symlink_metadata(host.join(nightshift_domain::layout::LINK_FILE)).is_ok();
    let (workspace, link) = if linked {
        workspace_root(&host).map_or_else(|_| (host.clone(), "invalid"), |w| (w, "valid"))
    } else {
        (host.clone(), "absent")
    };
    let origin = Origin {
        host,
        workspace,
        link,
    };
    if !origin
        .workspace
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        out.one(None, doctor::examine_missing(&origin));
        return out.done();
    }
    let site = match Site::open(&origin.workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    if !site.keeps_runs() {
        out.one(None, doctor::examine(&site, &origin));
        return out.done();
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
        out.one(
            Some(&named),
            doctor::examine(&site.for_run(&named), &origin),
        );
        return out.done();
    }
    if let Some(only) = site.selected_run() {
        out.one(Some(&only), doctor::examine(&site.for_run(&only), &origin));
        return out.done();
    }
    if all.len() > 1 {
        if !out.json {
            println!("Nightshift Doctor: {} runs, one report each", all.len());
        }
        for r in &all {
            if !out.json {
                println!("\n== run {r}");
            }
            out.one(Some(r), doctor::examine(&site.for_run(r), &origin));
        }
        return out.done();
    }
    out.one(None, doctor::examine(&site, &origin));
    out.done()
}
