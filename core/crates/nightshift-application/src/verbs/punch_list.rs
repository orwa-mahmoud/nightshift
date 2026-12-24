//! `ns punch-list`: the gates block and one item, printed exactly as the owner wrote them, with
//! the settings the shift works under now.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::ITEM;
use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::punch::{gates_block, item_text, items};
use nightshift_domain::shift_choices::Checks;
use nightshift_infra::pulse::checks::checks_of;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/punch-list.txt");

/// What the command line asks for.
struct Asked {
    project: PathBuf,
    shift: Option<String>,
    /// The item's number, id or label; none for the next one.
    item: Option<String>,
}

/// The arguments, read. A refusal is told, and gives the exit status.
fn asked(args: &[String]) -> Result<Asked, u8> {
    let mut project: PathBuf = super::default_project();
    let mut shift: Option<String> = None;
    let mut want: Option<Option<String>> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--shift") => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("punch-list: {flag} needs a value");
                    return Err(1);
                };
                if flag == "--shift" {
                    shift = Some(value.clone());
                } else {
                    project = PathBuf::from(value);
                }
                i += 2;
            }
            "next" => {
                want = Some(None);
                i += 1;
            }
            "item" => {
                let Some(value) = args.get(i + 1) else {
                    eprintln!("punch-list: item needs a number, an id, or a label");
                    return Err(1);
                };
                want = Some(Some(value.clone()));
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => {
                eprintln!("punch-list: unknown argument: {other}");
                return Err(1);
            }
        }
    }
    let Some(item) = want else {
        eprintln!("punch-list: usage: ns punch-list [--shift NAME] [--project DIR] next|item <number|id|label>");
        return Err(1);
    };
    Ok(Asked {
        project,
        shift,
        item,
    })
}

/// The text of the punch list `punch`. One that is missing or cannot be read is told, and gives the
/// exit status.
fn list_text(punch: &Path) -> Result<String, u8> {
    let text = is_plain_file(punch)
        .then(|| fs::read_to_string(punch).ok())
        .flatten();
    text.ok_or_else(|| {
        match nightshift_infra::punch_file::unread(punch) {
            Some(damage) => eprintln!(
                "punch-list: {} cannot be read: {}; {}",
                punch.display(),
                damage.why,
                damage.repair
            ),
            None => eprintln!("punch-list: no punch list at {}", punch.display()),
        }
        2
    })
}

pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        shift,
        item: want,
    } = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let Ok(host) = nightshift_infra::paths::resolved(&project) else {
        eprintln!("punch-list: cannot cd to {}", project.display());
        return 1;
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("punch-list: {e}");
            return 2;
        }
    };
    let site = match Site::choose(&workspace, shift) {
        Ok(site) => site,
        Err(error) => {
            eprintln!("punch-list: {error}");
            return 2;
        }
    };
    let punch = site.path("punch-list").unwrap_or_default();
    let text = match list_text(&punch) {
        Ok(text) => text,
        Err(code) => return code,
    };
    let (report, missing) = match item_text(&text, want.as_deref()) {
        Some(body) => (
            format!(
                "{}{}{}{body}\n",
                gates_block(&text),
                settings(&site),
                when_checked(&site, &text)
            ),
            None,
        ),
        None if want.is_some() => (gates_block(&text), want),
        None => (format!("{}none\n", gates_block(&text)), None),
    };
    if let Err(e) = std::io::stdout().lock().write_all(report.as_bytes()) {
        eprintln!("punch-list: the item was not printed: {e}");
        return 1;
    }
    if let Some(label) = missing {
        eprintln!("punch-list: {}", ITEM.refusal(&label, items(&text)));
        return 2;
    }
    0
}

/// The settings the shift works under now, beside the item they are read with; empty while no
/// shift is at work, when nothing is in force.
fn settings(site: &Site) -> String {
    if site.is_live() {
        nightshift_infra::pulse::settings::in_force(site).block()
    } else {
        String::new()
    }
}

/// When the shift's checks run, beside the item they are read with; empty when nobody chose, or
/// there is nothing to run.
fn when_checked(site: &Site, text: &str) -> String {
    if gate_commands(text).is_empty() {
        return String::new();
    }
    let Some(checks) = checks_of(site, text) else {
        return String::new();
    };
    let now = match checks {
        Checks::Never => "run none of them",
        Checks::End => "not with this item, unless it is the last one open",
        Checks::EachItem => "run them before this item is ticked",
        Checks::Items(_) | Checks::Minutes(_) => {
            "a `checks: due` notice says when; not with this item before that"
        }
    };
    format!("checks: {checks}. {}.\n", capital(now))
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map_or_default(|c| c.to_uppercase().chain(chars).collect())
}
