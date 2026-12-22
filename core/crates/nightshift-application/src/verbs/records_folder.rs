//! `ns records-folder`: which folder a project keeps its records in and what chose it; moving the
//! whole folder, setting a new one up, or taking one into use that holds records already; and
//! accepting the project's own link when it leads outside the project.

use std::path::{Path, PathBuf};

use nightshift_infra::paths::shown;
use nightshift_infra::projects::records_before;
use nightshift_infra::records_move::{self, Way};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{self, ChosenBy, WorkspaceError};
use serde_json::{json, Value};

const USAGE: &str = include_str!("../../usage/records-folder.txt");
/// The word that accepts the project's link.
const ACCEPT: &str = "accept";

fn fail(message: &str) -> u8 {
    eprintln!("records-folder: {message}");
    2
}

/// What a call asks for.
enum Asked {
    /// Which folder is in use.
    Tell,
    Change(Way, PathBuf),
    Accept,
}

struct Call {
    project: PathBuf,
    asked: Asked,
    json: bool,
    apply: bool,
    share_link: bool,
}

/// Read the arguments; `Err` holds what is wrong with them, empty when they ask for the help text.
fn parse(args: &[String]) -> Result<Call, String> {
    let mut project = None;
    let (mut json, mut apply, mut share_link) = (false, false, false);
    let mut words = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--project" => {
                let named = rest.next().ok_or("--project needs a value")?;
                project = Some(PathBuf::from(named));
            }
            "--json" => json = true,
            "--apply" => apply = true,
            "--share-link" => share_link = true,
            "-h" | "--help" => return Err(String::new()),
            other if other.starts_with('-') => return Err(format!("unknown argument: {other}")),
            other => words.push(other),
        }
    }
    let way = |word: &str| Way::ALL.into_iter().find(|way| way.word() == word);
    let asked = match words.as_slice() {
        [] => Asked::Tell,
        [ACCEPT] => Asked::Accept,
        [word, folder] if way(word).is_some() => {
            let way = way(word).ok_or("name a way to change the folder")?;
            Asked::Change(way, PathBuf::from(folder))
        }
        [word] if way(word).is_some() => return Err(format!("{word} needs a folder")),
        [word, _, extra, ..] if way(word).is_some() => {
            return Err(format!(
                "{word} takes one folder, and {extra} is a second: quote a path that holds a space"
            ))
        }
        [word, ..] => {
            return Err(format!(
                "{word} is not a way to change the folder: use move, fresh, use or accept"
            ))
        }
    };
    if !matches!(asked, Asked::Change(..)) && (apply || share_link) {
        return Err("--apply and --share-link go with move, fresh or use".to_owned());
    }
    Ok(Call {
        project: project.unwrap_or_else(super::default_project),
        asked,
        json,
        apply,
        share_link,
    })
}

/// What chose the folder, as a sentence names it.
fn chooser(by: ChosenBy) -> &'static str {
    match by {
        ChosenBy::List => "your project list",
        ChosenBy::Link => "the project's link",
        ChosenBy::Default => "default",
    }
}

/// Which folder the project at `project` keeps its records in; the exit status is 1 when it cannot
/// be used.
fn tell(project: &Path, as_json: bool) -> u8 {
    let choice = match workspace::choice(project) {
        Ok(choice) => choice,
        Err(e) => return tell_unusable(project, &e, as_json),
    };
    let earlier: Vec<String> = records_before(project)
        .iter()
        .filter(|folder| **folder != choice.records)
        .map(|folder| shown(folder))
        .collect();
    let unfinished = Site::open(project, None)
        .ok()
        .and_then(|site| records_move::unfinished(&site))
        .map(|from| shown(&from));
    let records = shown(&choice.records);
    let link = choice.other.as_deref().map(shown);
    let is_there = workspace::holds_records(&choice.records);
    if as_json {
        println!(
            "{}",
            json!({
                "project": shown(project),
                "records": records,
                "there": is_there,
                "chosenBy": choice.by.word(),
                "link": link,
                "earlier": earlier,
                "unfinished": unfinished,
                "wrong": Value::Null,
                "command": Value::Null,
            })
        );
        return 0;
    }
    println!("records {records}");
    println!("chosen by {}", chooser(choice.by));
    if !is_there {
        println!("empty the project has no records yet: ns setup-project sets it up");
    }
    if let Some(link) = link {
        println!("link the project's link names {link}, which is not used");
    }
    for folder in earlier {
        println!("earlier {folder} still holds records of this project");
    }
    if let Some(from) = unfinished {
        println!("unfinished something still depends on {from}, where the records were: ns records-folder move \"{records}\" --apply finishes the move");
    }
    0
}

/// Why the folder chosen for the project's records cannot be used, and what puts it right.
fn tell_unusable(project: &Path, error: &WorkspaceError, as_json: bool) -> u8 {
    if !as_json {
        let (what, repair) = super::unusable(error);
        return super::refuse(&what, Some(&repair));
    }
    let told = workspace::explained(error);
    let records = match error {
        WorkspaceError::Gone { records, .. } | WorkspaceError::Unaccepted { records, .. } => {
            Some(shown(records))
        }
        WorkspaceError::Project(_) | WorkspaceError::Link(_) => None,
    };
    let by = match error {
        WorkspaceError::Gone { by, .. } => *by,
        _ => ChosenBy::Link,
    };
    println!(
        "{}",
        json!({
            "project": shown(project),
            "records": records,
            "there": false,
            "chosenBy": by.word(),
            "link": Value::Null,
            "earlier": records_before(project).iter().map(|folder| shown(folder)).collect::<Vec<_>>(),
            "unfinished": Value::Null,
            "wrong": told.wrong.text,
            "command": told.command,
        })
    );
    1
}

/// Say that the change was refused with `why`, and answer the exit status of a refusal.
fn refused(why: &str, as_json: bool) -> u8 {
    if as_json {
        println!("{}", json!({ "applied": false, "refused": why }));
    } else {
        println!("refuse records-folder {why}");
    }
    1
}

/// Change where the project at `project` keeps its records, or say what the change would do.
fn change(project: &Path, way: Way, folder: &Path, call: &Call) -> u8 {
    let planned = Site::open(project, None)
        .map_err(|e| e.to_string())
        .and_then(|site| Ok((records_move::plan(&site, way, folder)?, site)));
    let (planned, site) = match planned {
        Ok(planned) => planned,
        Err(why) => return refused(&why, call.json),
    };
    // Taking a folder into use moves and makes nothing, so it needs no look first.
    let apply = call.apply || way == Way::Use;
    let lines = if apply {
        match records_move::carry_out(&site, way, &planned, call.share_link) {
            Ok(lines) => lines,
            Err(why) => return refused(&why, call.json),
        }
    } else {
        planned.lines.clone()
    };
    if call.json {
        println!(
            "{}",
            json!({
                "way": way.word(),
                "from": shown(&planned.from),
                "to": shown(&planned.to),
                "applied": apply,
                "lines": lines,
            })
        );
        return 0;
    }
    for line in lines {
        println!("{line}");
    }
    if !apply {
        println!("preview nothing was changed: --apply makes the change");
    }
    0
}

/// Accept the link of the project at `project`, which leads outside it.
fn accept(project: &Path, as_json: bool) -> u8 {
    match workspace::accept_link(project) {
        Ok(records) if as_json => {
            println!("{}", json!({ "accepted": shown(&records) }));
            0
        }
        Ok(records) => {
            println!("accepted the project's link to {}", shown(&records));
            0
        }
        Err(why) => refused(&why, as_json),
    }
}

/// `ns records-folder [--project DIR] [--json] [move|fresh|use <folder> [--apply] [--share-link] | accept]`.
/// Exit: 0 done · 1 refused · 2 usage.
pub fn run(args: &[String]) -> u8 {
    let call = match parse(args) {
        Ok(call) => call,
        Err(why) if why.is_empty() => {
            print!("{USAGE}");
            return 2;
        }
        Err(why) => return fail(&why),
    };
    let project = match workspace::workspace_regardless(&call.project) {
        Ok(project) => project,
        Err(e) => return refused(&e.to_string(), call.json),
    };
    match &call.asked {
        Asked::Tell => tell(&project, call.json),
        Asked::Change(way, folder) => change(&project, *way, folder, &call),
        Asked::Accept => accept(&project, call.json),
    }
}
