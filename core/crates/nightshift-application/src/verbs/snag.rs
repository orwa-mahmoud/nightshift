//! `ns snag`: the findings still open in the project's snag logs, closed there or kept as drafts.
//! Exit 0 done, 1 refused, 2 usage.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::record::findings::{self, Found};
use nightshift_domain::finding::DISPOSITIONS;

const USAGE: &str = include_str!("../../usage/snag.txt");

/// What can be done with the open findings.
const ACTIONS: [&str; 3] = ["list", "close", "draft"];

#[derive(Default)]
struct Args {
    action: String,
    id: String,
    project: Option<PathBuf>,
    disposition: String,
    note: String,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => a.json = true,
            flag @ ("--project" | "--as" | "--note") => {
                let value = words.next().ok_or(format!("{flag} needs a value"))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--as" => value.clone_into(&mut a.disposition),
                    _ => a.note = nightshift_domain::line_ends::one_line(value),
                }
            }
            w if w.starts_with("--") => return Err(format!("unknown argument: {w}")),
            w if a.action.is_empty() => w.clone_into(&mut a.action),
            w if a.id.is_empty() => w.clone_into(&mut a.id),
            w => return Err(format!("unknown argument: {w}")),
        }
    }
    let close = a.action == "close";
    match a.action.as_str() {
        "close" | "draft" if a.id.is_empty() => return Err("an id is required".to_owned()),
        "list" | "close" | "draft" => {}
        "" => return Err(format!("name what to do: {}", ACTIONS.join(", "))),
        other => return Err(super::no_action(other, &ACTIONS)),
    }
    if close && !DISPOSITIONS.contains(&a.disposition.as_str()) {
        return Err(format!("close needs --as {}", DISPOSITIONS.join("|")));
    }
    Ok(a)
}

fn line(f: &Found) -> String {
    let item = f.item.as_ref().map_or("", |(_, label)| label.as_str());
    format!(
        "{}\t{}\t{item}\t{}\t{}",
        f.finding.id, f.shift, f.finding.day, f.finding.title
    )
}

fn json(site: &Site, f: &Found) -> serde_json::Value {
    let path = f.file.strip_prefix(site.workspace()).unwrap_or(&f.file);
    serde_json::json!({
        "id": f.finding.id, "shift": f.shift, "title": f.finding.title,
        "evidence": f.finding.evidence, "day": f.finding.day,
        "item": f.item.as_ref().map(|(id, title)| serde_json::json!({ "id": id, "title": title })),
        "path": crate::project::paths::shown(path),
    })
}

fn act(site: &Site, a: &Args) -> Result<String, String> {
    match a.action.as_str() {
        "close" => {
            findings::close(site, &a.id, &a.disposition, &a.note)?;
            Ok(format!("ok close {}\n", a.id))
        }
        "draft" => {
            let kept = findings::to_draft(site, &a.id)?;
            let path = kept
                .file
                .strip_prefix(site.workspace())
                .unwrap_or(&kept.file);
            Ok(format!(
                "ok draft {} {} {}\n",
                a.id,
                kept.draft.id,
                path.display()
            ))
        }
        _ => {
            let open = findings::open(site)?;
            if a.json {
                let all: Vec<_> = open.iter().map(|f| json(site, f)).collect();
                return Ok(format!("{}\n", serde_json::Value::Array(all)));
            }
            Ok(open.iter().map(|f| line(f) + "\n").collect())
        }
    }
}

/// `ns snag`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
        return 2;
    }
    let a = match parse(args) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("snag: {why}");
            return 2;
        }
    };
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = match workspace_root(&project) {
        Ok(root) => root,
        Err(e) => {
            let (what, repair) = super::unusable(&e);
            return super::refuse(&what, Some(&repair));
        }
    };
    let site = Site::open(&workspace, None)
        .ok()
        .filter(|s| s.state().root().holds_folder());
    let Some(site) = site else {
        return super::refuse(
            &format!("workspace no workspace at {}", project.display()),
            Some("run Setup in the project first"),
        );
    };
    match act(&site, &a) {
        Ok(said) => {
            print!("{said}");
            0
        }
        Err(why) => super::refuse(
            &format!("snag {why}"),
            Some("ns snag list prints the open ones"),
        ),
    }
}
