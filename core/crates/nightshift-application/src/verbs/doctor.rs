//! `ns doctor`: the read-only diagnosis of a site; it prints what Nightshift sees and never
//! repairs. In a workspace that keeps runs it checks the shift named with `--shift`, by
//! `NIGHTSHIFT_SHIFT`, or the only one; with several shifts and none named, one report per shift.
//! Exit 0 report printed, 1 usage.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use nightshift_infra::doctor::{self, Finding, Origin};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/doctor.txt");

fn fail(message: &str) -> u8 {
    eprintln!("doctor: {message}");
    1
}

/// One finding as the Health page reads it.
fn finding_json(f: &Finding) -> serde_json::Value {
    let choices: Vec<_> = f
        .choices
        .iter()
        .map(|(shift, fix)| serde_json::json!({ "shift": shift, "fix": fix }))
        .collect();
    let mut found = serde_json::json!({
        "level": f.level.word(),
        "area": f.area,
        "text": f.text,
        "words": f.words.json(),
        "action": f.action,
        "advice": f.advice.as_ref().map(nightshift_infra::said::Words::json),
        "fix": f.fix,
        "choices": choices,
    });
    if !f.difference.is_empty() {
        found["difference"] = crate::app::templates::lines_json(&f.difference);
    }
    found
}

/// The findings of one report as the Health page reads them, under the shift they are about.
fn findings_json(shift: Option<&str>, findings: &[Finding]) -> serde_json::Value {
    serde_json::json!({
        "shift": shift,
        "findings": findings.iter().map(finding_json).collect::<Vec<_>>(),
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

/// `ns doctor [--project DIR] [--shift NAME] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let (project, named, json) = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut out = Output {
        json,
        reports: Vec::new(),
    };
    let origin = match origin(&project) {
        Ok(origin) => origin,
        Err(code) => return code,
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
    if !site.keeps_shifts() {
        out.one(None, doctor::examine(&site, &origin));
        return out.done();
    }
    let named = if named.is_empty() {
        super::named_shift().unwrap_or_default()
    } else {
        named
    };
    examine_shifts(out, &site, &origin, &named)
}

/// The project, the shift named and whether JSON is asked for, from the arguments; the exit
/// status when they ask for the usage or are not ones the verb takes.
fn parse(args: &[String]) -> Result<(PathBuf, String, bool), u8> {
    let (mut project, mut named, mut json) = (super::default_project(), String::new(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--shift") => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail(&format!("{a} needs a value")));
                };
                if a == "--project" {
                    project = v.into();
                } else {
                    v.clone_into(&mut named);
                }
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"))),
        }
    }
    Ok((project, named, json))
}

/// Where Doctor looks from `project`: the folder itself, the workspace its link names, and
/// whether that link is absent, valid or invalid.
fn origin(project: &Path) -> Result<Origin, u8> {
    let Ok(host) = nightshift_infra::paths::resolved(project) else {
        return Err(fail(&format!("cannot cd to {}", project.display())));
    };
    let linked = fs::symlink_metadata(host.join(nightshift_domain::layout::LINK_FILE)).is_ok();
    let (workspace, link) = if linked {
        workspace_root(&host).map_or_else(|_| (host.clone(), "invalid"), |w| (w, "valid"))
    } else {
        (host.clone(), "absent")
    };
    Ok(Origin {
        host,
        workspace,
        link,
        core: crate::CORE_VERSION,
        contract: crate::app::contract::digest(),
    })
}

/// What `examine` says of each shift, in their order. Each shift is read on its own and most of the
/// time goes to waiting on files and Git, so several are read at once.
fn side_by_side<T: Send>(runs: &[String], examine: impl Fn(&str) -> T + Sync) -> Vec<T> {
    const AT_ONCE: usize = 8;
    let next = AtomicUsize::new(0);
    let mut read: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE.min(runs.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    while let Some((at, run)) = Some(next.fetch_add(1, Ordering::Relaxed))
                        .and_then(|at| runs.get(at).map(|run| (at, run)))
                    {
                        mine.push((at, examine(run)));
                    }
                    mine
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("a shift's check does not panic"))
            .collect()
    });
    read.sort_by_key(|(at, _)| *at);
    read.into_iter().map(|(_, report)| report).collect()
}

/// Examines a workspace that keeps shifts: the shift `named`, the selected one, every shift one report
/// each, or the workspace as a whole when it has at most one shift.
fn examine_shifts(mut out: Output, site: &Site, origin: &Origin, named: &str) -> u8 {
    if !named.is_empty() {
        if let Err(e) = super::known_shift(site, named) {
            return fail(&e);
        }
        out.one(Some(named), doctor::examine(&site.for_shift(named), origin));
        return out.done();
    }
    let all = site.planned_shifts();
    if let [only] = all.as_slice() {
        out.one(Some(only), doctor::examine(&site.for_shift(only), origin));
        return out.done();
    }
    if all.len() > 1 {
        if !out.json {
            println!("Nightshift Doctor: {} shifts, one report each", all.len());
        }
        for (r, report) in all.iter().zip(side_by_side(&all, |r| {
            doctor::examine(&site.for_shift(r), origin)
        })) {
            if !out.json {
                println!("\n== shift {r}");
            }
            out.one(Some(r), report);
        }
        return out.done();
    }
    out.one(None, doctor::examine(site, origin));
    out.done()
}
