//! `ns park-needs`: park each item whose elevation the owner has not granted, one entry per item
//! and category, read from the preflight's own assessment so the guard, the preflight and the
//! entry name the same categories. Running it again adds nothing. Exit 0 ok, 1 usage, 2 the
//! entry cannot be written.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::record::decisions::{park_about, parking_add, StoreError};
use crate::shift::shift_page::parking_entries;
use nightshift_domain::punch;

const USAGE: &str = include_str!("../../usage/park-needs.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// An item that waits for the owner to allow a category of commands.
#[derive(PartialEq, Eq)]
pub(super) struct Need {
    pub category: String,
    /// The item's label, without the id its line carries.
    pub item: String,
}

impl Need {
    /// What stands in an entry before and after the item's label.
    fn around(category: &str) -> (String, String) {
        (
            format!("**needs allowance: {category}** — item \""),
            format!("\" needs the {category} elevation category"),
        )
    }

    /// The entry the owner reads: what is missing, which item it holds, and the default taken.
    fn entry(&self) -> String {
        let (before, after) = Self::around(&self.category);
        format!(
            "- {before}{}{after}, which is denied for this shift. Default: parked, worked last if the owner allows it before then.",
            self.item
        )
    }

    /// Whether `entry` is this need's own, whatever number the item had then.
    fn is_in(&self, entry: &str) -> bool {
        let words = |label: &str| {
            let label = punch::without_id(label).trim();
            let number = punch::item_number(label);
            label[number.len()..]
                .trim_start_matches(['.', ')', ' '])
                .to_owned()
        };
        let (before, after) = Self::around(&self.category);
        entry
            .split_once(&before)
            .and_then(|(_, rest)| rest.split_once(&after))
            .is_some_and(|(label, _)| words(label) == words(&self.item))
    }
}

/// `ns park-needs --project DIR`.
pub fn run(args: &[String]) -> u8 {
    let (project, shift) = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace(&project) {
        Ok(workspace) => workspace,
        Err(code) => return code,
    };
    if !records_folder(&workspace).holds_folder() {
        eprintln!("park-needs: {} — run setup first", no_records(&workspace));
        return 2;
    }
    let site = match Site::choose(&workspace, shift) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("park-needs: {e}");
            return 2;
        }
    };
    let added = match park(&site) {
        Ok(added) => added,
        Err(why) => {
            eprintln!("park-needs: {why}");
            return 2;
        }
    };
    for need in &added {
        println!("parked {}: {}", need.category, need.item);
    }
    println!("park-needs: added {}", added.len());
    0
}

/// Park each gap the preflight finds that the shift's parking lot does not hold yet: the gaps it
/// parked, or why an entry cannot be written.
pub(super) fn park(site: &Site) -> Result<Vec<Need>, String> {
    let lot = parking_entries(site).or_else(|| site.path("parking-lot"));
    let parked = lot
        .as_ref()
        .filter(|l| l.holds_file())
        .and_then(|l| fs::read_to_string(l).ok())
        .unwrap_or_default();
    let added = unparked(site, &parked);
    let keeps_files = site.path("parked").is_some();
    for need in &added {
        let done = if keeps_files {
            park_about(site, &need.item, &need.entry())
        } else {
            parking_add(site, &need.entry())
        };
        if let Err(e) = done {
            let why = match e {
                StoreError::Kept => "the entry belongs back in the parking lot".to_owned(),
                StoreError::Failed(why) => why,
            };
            let shown = lot.as_ref().map_or_default(|l| l.display().to_string());
            return Err(format!("cannot write {shown}: {why}"));
        }
    }
    Ok(added)
}

/// The project and the shift the arguments name; the exit status when they ask for the usage or are
/// not ones the verb takes.
fn parse(args: &[String]) -> Result<(PathBuf, Option<String>), u8> {
    let (mut project, mut shift) = (super::default_project(), None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--shift") => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage());
                };
                if flag == "--shift" {
                    shift = Some(v.clone());
                } else {
                    project = v.into();
                }
                i += 2;
            }
            "-h" | "--help" => return Err(usage()),
            other => {
                eprintln!("park-needs: unknown argument: {other}");
                return Err(usage());
            }
        }
    }
    Ok((project, shift))
}

/// The workspace of `project`: the folder itself, or the one its link names.
fn workspace(project: &Path) -> Result<PathBuf, u8> {
    let Ok(host) = crate::system::fs::resolved(project) else {
        eprintln!("park-needs: cannot cd to {}", project.display());
        return Err(1);
    };
    workspace_root(&host).map_err(|e| {
        eprintln!("park-needs: {e}");
        1
    })
}

/// The gaps the preflight finds that the `parked` lot does not hold yet, each once.
fn unparked(site: &Site, parked: &str) -> Vec<Need> {
    let mut added: Vec<Need> = Vec::new();
    for (category, title) in crate::rules::preflight_needs::assess(site).gaps() {
        let need = Need {
            category,
            item: punch::without_id(&title).to_owned(),
        };
        if !parked.lines().any(|entry| need.is_in(entry)) && !added.contains(&need) {
            added.push(need);
        }
    }
    added
}
