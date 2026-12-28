//! `ns doctor`: the read-only diagnosis of a site; it prints what Nightshift sees and never
//! repairs. In a workspace that keeps runs it checks the shift named with `--shift`, by
//! `NIGHTSHIFT_SHIFT`, or the only one; with several shifts and none named, one report per shift.
//! Exit 0 report printed, 1 usage.

use crate::system::fs::OnDisk as _;
use std::path::Path;
use std::sync::OnceLock;

use crate::project::site::Site;
use crate::project::workspace::{choice, has_link, workspace_root};
use crate::shift::doctor::{self, Finding, Origin};

use super::asked::asked;
use crate::at_once;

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
        "advice": f.advice.as_ref().map(crate::record::said::Words::json),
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
    let asked = match asked(args, true) {
        Ok(Some(asked)) => asked,
        Ok(None) => {
            print!("{USAGE}");
            return 1;
        }
        Err(why) => return fail(&why),
    };
    let mut out = Output {
        json: asked.json,
        reports: Vec::new(),
    };
    let origin = match origin(&asked.project) {
        Ok(origin) => origin,
        Err(code) => return code,
    };
    if !origin
        .kept
        .as_ref()
        .is_ok_and(|kept| kept.records.holds_folder())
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
    let named = asked.shift.unwrap_or_default();
    examine_shifts(out, &site, &origin, &named)
}

/// Where Doctor looks from `project`: the folder itself, the workspace it belongs to, and which
/// records folder that one uses, or why none can be told.
fn origin(project: &Path) -> Result<Origin, u8> {
    let Ok(host) = crate::system::fs::resolved(project) else {
        return Err(fail(&format!("cannot cd to {}", project.display())));
    };
    let (workspace, kept) = match workspace_root(&host) {
        Ok(root) => {
            let kept = choice(&root);
            (root, kept)
        }
        Err(e) => (host.clone(), Err(e)),
    };
    Ok(Origin {
        linked: has_link(&host),
        host,
        workspace,
        kept,
        core: crate::CORE_VERSION,
        contract: crate::app::contract::digest(),
        migration: OnceLock::new(),
    })
}

/// Examines a workspace that keeps shifts: the shift `named`, the selected one, every shift one report
/// each, or the workspace as a whole when it has at most one shift.
fn examine_shifts(mut out: Output, site: &Site, origin: &Origin, named: &str) -> u8 {
    if !named.is_empty() {
        if let Err(e) = site.known_shift(named) {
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
        for (r, report) in all.iter().zip(at_once::each(&all, |r| {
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
