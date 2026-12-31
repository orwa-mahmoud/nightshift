//! `ns punch-list`: the gates block and one item, printed exactly as the owner wrote them, with
//! the settings the shift works under now.

use std::fmt::Display;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::host::pulse::checks::checks_of;
use crate::host::pulse::contract;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::workspace_root;
use crate::shift::punch_file;
use nightshift_domain::contract_given;
use nightshift_domain::fits::ITEM;
use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::punch::{item_text, items};
use nightshift_domain::shift_choices::Checks;

const USAGE: &str = include_str!("../../usage/punch-list.txt");

/// What the command was asked for: an item, or with none the next open one, of a shift's list.
struct Asked {
    project: PathBuf,
    shift: Option<String>,
    item: Option<String>,
}

fn fail(why: impl Display, code: u8) -> u8 {
    eprintln!("punch-list: {why}");
    code
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut project: PathBuf = super::default_project();
    let mut shift: Option<String> = None;
    let mut want: Option<Option<String>> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--project" | "--shift") => {
                let Some(value) = args.get(i + 1) else {
                    return Err(fail(format_args!("{flag} needs a value"), 1));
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
                    return Err(fail("item needs a number, an id, or a label", 1));
                };
                want = Some(Some(value.clone()));
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(format_args!("unknown argument: {other}"), 1)),
        }
    }
    let Some(item) = want else {
        return Err(fail(
            "usage: ns punch-list [--shift NAME] [--project DIR] next|item <number|id|label>",
            1,
        ));
    };
    Ok(Asked {
        project,
        shift,
        item,
    })
}

/// The site the command is about, and the text of its list.
fn read(project: &Path, shift: Option<String>) -> Result<(Site, String), u8> {
    let Ok(host) = crate::system::fs::resolved(project) else {
        return Err(fail(format_args!("cannot cd to {}", project.display()), 1));
    };
    let workspace = workspace_root(&host).map_err(|e| fail(e, 2))?;
    let site = Site::choose(&workspace, shift).map_err(|e| fail(e, 2))?;
    let punch = site.path("punch-list").unwrap_or_default();
    let shown = punch.display();
    let text = is_plain_file(&punch)
        .then(|| crate::shift::punch_file::read(&punch).ok())
        .flatten();
    match text {
        Some(text) => Ok((site, text)),
        None => Err(match punch_file::unread(&punch) {
            Some(damage) => fail(
                format_args!("{shown} cannot be read: {}; {}", damage.why, damage.repair),
                2,
            ),
            None => fail(format_args!("no punch list at {shown}"), 2),
        }),
    }
}

pub fn run(args: &[String]) -> u8 {
    let printed = parse(args).and_then(|asked| {
        let (site, _) = read(&asked.project, asked.shift.clone())?;
        crate::shift::list_history::note(&site).map_err(|e| fail(e, 1))?;
        let (site, text) = read(&asked.project, asked.shift)?;
        print_item(&site, &text, asked.item)
    });
    printed.err().unwrap_or(0)
}

fn print_item(site: &Site, text: &str, want: Option<String>) -> Result<(), u8> {
    let stands = if contract::is_given(site) {
        String::new()
    } else {
        format!("{}\n\n", contract_given::whole(text))
    };
    let (report, missing) = match item_text(text, want.as_deref()) {
        Some(body) => (
            format!(
                "{stands}{}{}{body}\n",
                settings(site),
                when_checked(site, text)
            ),
            None,
        ),
        None if want.is_some() => (stands, want),
        None => (format!("{stands}none\n"), None),
    };
    std::io::stdout()
        .lock()
        .write_all(report.as_bytes())
        .map_err(|e| fail(format_args!("the item was not printed: {e}"), 1))?;
    match missing {
        Some(label) => Err(fail(ITEM.refusal(&label, items(text)), 2)),
        None => Ok(()),
    }
}

/// The settings the shift works under now, beside the item they are read with; empty while no
/// shift is at work, when nothing is in force.
fn settings(site: &Site) -> String {
    if site.is_live() {
        crate::host::pulse::settings::in_force(site).block()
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
