//! `ns snag`: a finding added as a snag, and the findings still open, closed or kept as drafts.
//! Exit 0 done, 1 refused, 2 usage.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::host::host_adapter;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::record::findings::{self, Found};
use nightshift_domain::finding::{self, DISPOSITIONS};

const USAGE: &str = include_str!("../../usage/snag.txt");

/// What can be done with the open findings.
const ACTIONS: [&str; 4] = ["add", "list", "close", "draft"];

#[derive(Default)]
struct Args {
    action: String,
    /// The id of a finding; for `add`, what was found.
    id: String,
    evidence: String,
    item: String,
    project: Option<PathBuf>,
    disposition: String,
    note: String,
    /// The conversation it was found in, where the host tells a command of none.
    conversation: String,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => a.json = true,
            flag @ ("--project" | "--as" | "--note" | "--evidence" | "--item"
            | "--conversation") => {
                let value = words.next().ok_or(format!("{flag} needs a value"))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--as" => value.clone_into(&mut a.disposition),
                    "--evidence" => value.clone_into(&mut a.evidence),
                    "--item" => value.clone_into(&mut a.item),
                    "--conversation" => value.clone_into(&mut a.conversation),
                    _ => a.note = nightshift_domain::line_ends::one_line(value),
                }
            }
            w if w.starts_with("--") => return Err(format!("unknown argument: {w}")),
            w if a.action.is_empty() => w.clone_into(&mut a.action),
            w if a.id.is_empty() => w.clone_into(&mut a.id),
            w => return Err(format!("unknown argument: {w}")),
        }
    }
    let (add, close) = (a.action == "add", a.action == "close");
    match a.action.as_str() {
        "add" if a.id.trim().is_empty() => return Err("add needs what was found".to_owned()),
        "close" | "draft" if a.id.is_empty() => return Err("an id is required".to_owned()),
        "add" | "list" | "close" | "draft" => {}
        "" => return Err(format!("name what to do: {}", ACTIONS.join(", "))),
        other => return Err(super::no_action(other, &ACTIONS)),
    }
    if !add
        && [&a.evidence, &a.item, &a.conversation]
            .iter()
            .any(|v| !v.is_empty())
    {
        return Err("--evidence, --item and --conversation go with add".to_owned());
    }
    if add && a.disposition.is_empty() && !a.note.is_empty() {
        return Err("--note goes with --as".to_owned());
    }
    if (close || !a.disposition.is_empty()) && !DISPOSITIONS.contains(&a.disposition.as_str()) {
        return Err(format!(
            "{} needs --as {}",
            a.action,
            DISPOSITIONS.join("|")
        ));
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

/// `file` from the workspace, as a person reads a path.
fn shown(site: &Site, file: &Path) -> String {
    crate::project::paths::shown(file.strip_prefix(site.workspace()).unwrap_or(file))
}

fn json(site: &Site, f: &Found) -> serde_json::Value {
    serde_json::json!({
        "id": f.finding.id, "shift": f.shift, "title": f.finding.title,
        "evidence": f.finding.evidence, "day": f.finding.day,
        "item": f.item.as_ref().map(|(id, title)| serde_json::json!({ "id": id, "title": title })),
        "path": shown(site, &f.file),
    })
}

fn act(site: &Site, a: &Args) -> Result<String, String> {
    match a.action.as_str() {
        "add" => {
            let done =
                (!a.disposition.is_empty()).then(|| finding::disposed(&a.disposition, &a.note));
            let session =
                host_adapter::conversation_here().map_or_else(|| a.conversation.clone(), |c| c.1);
            let found = (a.id.as_str(), a.evidence.as_str());
            let in_hand = site.in_hand(&session);
            let (id, file) =
                findings::add(site, in_hand.as_ref(), found, &a.item, done.as_deref())?;
            Ok(format!("ok add {id} {}\n", shown(site, &file)))
        }
        "close" => {
            findings::close(site, &a.id, &a.disposition, &a.note)?;
            Ok(format!("ok close {}\n", a.id))
        }
        "draft" => {
            let kept = findings::to_draft(site, &a.id)?;
            Ok(format!(
                "ok draft {} {} {}\n",
                a.id,
                kept.draft.id,
                shown(site, &kept.file)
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
    let site = Site::open(&workspace, super::named_shift())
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
