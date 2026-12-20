//! `ns park-needs`: park each item whose elevation the owner has not granted, one entry per item
//! and category, read from the preflight's own assessment so the guard, the preflight and the
//! entry name the same categories. Running it again adds nothing. Exit 0 ok, 1 usage, 2 the
//! entry cannot be written.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_infra::decisions::{parking_add, StoreError};
use nightshift_infra::shift_page::parking_entries;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/park-needs.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// The entry the owner reads: what is missing, which item it holds, and the default taken.
fn entry(category: &str, title: &str) -> String {
    format!(
        "- **needs allowance: {category}** — item \"{title}\" needs the {category} elevation category, which is denied for this shift. Default: parked, worked last if the owner allows it before then."
    )
}

/// `ns park-needs --project DIR`.
pub fn run(args: &[String]) -> u8 {
    let project = match parse(args) {
        Ok(project) => project,
        Err(code) => return code,
    };
    let workspace = match workspace(&project) {
        Ok(workspace) => workspace,
        Err(code) => return code,
    };
    if !workspace
        .join(nightshift_domain::layout::STATE_FOLDER)
        .is_dir()
    {
        eprintln!(
            "park-needs: no .nightshift/ at {} — run setup first",
            workspace.display()
        );
        return 2;
    }
    let site = match Site::open(&workspace, super::named_shift()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("park-needs: the layout table cannot be read: {e}");
            return 2;
        }
    };
    let lot = parking_entries(&site).or_else(|| site.path("parking-lot"));
    let parked = lot
        .as_ref()
        .filter(|l| l.is_file())
        .and_then(|l| fs::read_to_string(l).ok())
        .unwrap_or_default();
    let (added, lines) = unparked(&site, &parked);
    for line in &lines {
        if let Err(e) = parking_add(&site, line) {
            let why = match e {
                StoreError::Kept => "the entry belongs back in the parking lot".to_owned(),
                StoreError::Failed(why) => why,
            };
            let shown = lot.as_ref().map_or_default(|l| l.display().to_string());
            eprintln!("park-needs: cannot write {shown}: {why}");
            return 2;
        }
    }
    for (category, title) in &added {
        println!("parked {category}: {title}");
    }
    println!("park-needs: added {}", added.len());
    0
}

/// The project the arguments name; the exit status when they ask for the usage or are not ones
/// the verb takes.
fn parse(args: &[String]) -> Result<PathBuf, u8> {
    let mut project = super::default_project();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage());
                };
                project = v.into();
                i += 2;
            }
            "-h" | "--help" => return Err(usage()),
            other => {
                eprintln!("park-needs: unknown argument: {other}");
                return Err(usage());
            }
        }
    }
    Ok(project)
}

/// The workspace of `project`: the folder itself, or the one its link names.
fn workspace(project: &Path) -> Result<PathBuf, u8> {
    let Ok(host) = nightshift_infra::paths::resolved(project) else {
        eprintln!("park-needs: cannot cd to {}", project.display());
        return Err(1);
    };
    if fs::symlink_metadata(host.join(nightshift_domain::layout::LINK_FILE)).is_err() {
        return Ok(host);
    }
    workspace_root(&host).map_err(|_| {
        eprintln!("park-needs: invalid .nightshift-link — Nightshift will not guess a workspace");
        1
    })
}

/// The gaps the preflight finds that the `parked` lot does not hold yet, each once: by category
/// and title, and as the lines to add.
fn unparked(site: &Site, parked: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut added: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for (category, title) in nightshift_infra::preflight_needs::assess(site).gaps() {
        let line = entry(&category, &title);
        let bare = line.strip_prefix("- ").unwrap_or(&line);
        if parked.lines().any(|l| l == line || l == bare) || lines.contains(&line) {
            continue;
        }
        lines.push(line);
        added.push((category, title));
    }
    (added, lines)
}
