//! `ns share`: what the project shares through Git and what stays the person's, and the one way
//! Nightshift changes it. Each category of records is a set of layout keys; whether a path is
//! shared is what Git's ignore rules make of it, asked of Git itself, in the repository that holds
//! the records: the project's, the records folder's own, or another one around it. A change
//! rewrites only Nightshift's own block of that folder's `.gitignore`, keeps every line the person
//! wrote, and checks the index again afterwards. Nothing here stages, untracks, commits, pushes or
//! touches a remote. An event history already shared takes in the project's signed actions and keys
//! first, in that same block. Shared rules, plans and catalogs that others
//! changed since the person's last start are listed, and a start names them. A record that names this
//! computer, by a path of it or a conversation's id, is listed, and so is one whose text seems to hold
//! a password, key or token, with the kind and the line and never the value. `--clean` writes the
//! named records without those.

mod changing;
mod instructions;
mod state;

use std::path::PathBuf;

use crate::record::sharing as git_sharing;
use nightshift_domain::sharing::Category;
use serde_json::Value;

pub(super) use changing::{change, clean, decline_offer};
pub use instructions::{changed_by_others, followed_changes};
pub(super) use state::{state, Project};

const USAGE: &str = include_str!("../../usage/share.txt");

/// The layout key of the folder that holds the filed shifts.
const ARCHIVE: &str = "archive";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("share: {message}");
    code
}

/// The lines `ns share` prints for a state.
fn print_state(v: &Value) {
    let list = |field: &str| v[field].as_array().cloned().unwrap_or_default();
    let s = |x: &Value| x.as_str().unwrap_or_default().to_owned();
    println!(
        "repository {}",
        v["repository"].as_str().unwrap_or("none: solo and offline")
    );
    println!("solo {}", v["solo"]);
    for c in list("categories") {
        println!("category {} {}", s(&c["category"]), s(&c["choice"]));
        for path in c["paths"].as_array().into_iter().flatten() {
            let own = if path["ownChoice"] == true {
                " own"
            } else {
                ""
            };
            println!(
                "path {} {}{own} {}",
                s(&path["choice"]),
                s(&path["git"]),
                s(&path["path"])
            );
        }
    }
    for l in list("unfollowable") {
        println!(
            "unfollowable {} {} -> {}",
            s(&l["why"]),
            s(&l["from"]),
            s(&l["to"])
        );
    }
    for r in list("reconstructable") {
        println!("reconstructable {}", s(&r));
    }
    for r in list("own") {
        println!("own {}", s(&r));
    }
    for x in list("sensitive") {
        println!("sensitive {} {}", s(&x["kind"]), s(&x["path"]));
    }
    print_naming("names", &v["naming"]);
    print_secrets("secrets", &v["secrets"]);
    print_secret_problem(v);
    for x in list("pulled") {
        let was = x["before"].as_str().unwrap_or("none");
        println!(
            "pulled {} {} before {was}",
            s(&x["path"]),
            s(&x["revision"])
        );
    }
}

/// One line for each record that names this computer: what it names, and why it is not one
/// `--clean` writes again.
fn print_naming(word: &str, records: &Value) {
    for x in records.as_array().into_iter().flatten() {
        let mut what = Vec::new();
        if x["paths"] == true {
            what.push("a path".to_owned());
        }
        match x["conversations"].as_u64().unwrap_or_default() {
            0 => {}
            1 => what.push("1 conversation".to_owned()),
            n => what.push(format!("{n} conversations")),
        }
        let fixed = x["fixed"]
            .as_str()
            .map_or_default(|why| format!(" ({why}, never cleaned)"));
        println!(
            "{word} {}: {}{fixed}",
            x["path"].as_str().unwrap_or_default(),
            what.join(" and ")
        );
    }
}

/// One line for each record whose text seems to hold a password, key or token: the kind and the
/// line, never the value, and why it is not one `--clean` writes again.
fn print_secrets(word: &str, records: &Value) {
    for x in records.as_array().into_iter().flatten() {
        let finds: Vec<String> = x["finds"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|one| {
                format!(
                    "a {} on line {}",
                    one["kind"].as_str().unwrap_or_default(),
                    one["line"].as_u64().unwrap_or_default()
                )
            })
            .collect();
        let fixed = x["fixed"]
            .as_str()
            .map_or_default(|why| format!(" ({why}, never cleaned)"));
        println!(
            "{word} {}: {}{fixed}",
            x["path"].as_str().unwrap_or_default(),
            finds.join(" and ")
        );
    }
}

/// Why a pattern of the owner's cannot be read, when sharing still lists by Nightshift's own list.
fn print_secret_problem(v: &Value) {
    if let Some(why) = v["secretProblem"].as_str() {
        println!("{why}");
    }
}

fn print_clean(v: &Value) {
    let applied = v["applied"] == true;
    let wrote = if applied { "cleaned" } else { "cleans" };
    print_naming(wrote, &v["cleaning"]);
    print_secrets(wrote, &v["secrets"]);
    print_naming("leaves", &v["left"]);
    print_secrets("leaves", &v["leftSecrets"]);
    print_secret_problem(v);
    if applied {
        println!("applied paths and conversation ids of this computer, and passwords, keys and tokens, were written out of these records; nothing was staged");
    } else {
        println!("preview nothing was changed: --apply writes these records");
    }
}

/// The lines `ns share --set` prints for a change of the block in `ignore_file`.
fn print_change(v: &Value, ignore_file: &str) {
    let list = |field: &str| -> Vec<String> {
        v[field]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned))
            .collect()
    };
    for l in list("managedBefore") {
        println!("before {l}");
    }
    for l in list("managedAfter") {
        println!("after {l}");
    }
    for (field, word) in [
        ("sharing", "shares"),
        ("keeping", "keeps"),
        ("stillTracked", "still-tracked"),
        ("unexpected", "unexpected"),
        ("unshareable", "unshareable"),
    ] {
        for path in list(field) {
            println!("{word} {path}");
        }
    }
    for x in v["sensitive"].as_array().into_iter().flatten() {
        println!(
            "sensitive {} {}",
            x["kind"].as_str().unwrap_or_default(),
            x["path"].as_str().unwrap_or_default()
        );
    }
    if let (Some(file), Some(line)) = (
        v["leftOutBy"]["file"].as_str(),
        v["leftOutBy"]["line"].as_str(),
    ) {
        println!("explain the line {line} in {file} leaves the whole storage location out of Git: once your choice is applied, take that line out to share these");
    }
    print_naming("names", &v["naming"]);
    print_secrets("secrets", &v["secrets"]);
    print_secret_problem(v);
    if !list("stillTracked").is_empty() || !list("unexpected").is_empty() {
        println!("explain ignoring a tracked file does not withdraw it: Git keeps the copies already committed. To take them out of Git, ask the agent to follow Nightshift's page for taking files out of Git");
    }
    if v["applied"] == true {
        println!("applied {ignore_file}: only Nightshift's own lines changed; nothing was staged");
    } else {
        println!("preview nothing was changed: --apply writes Nightshift's block");
    }
    if v["offerSigning"] == true {
        println!("offerSigning");
    }
}

/// What `ns share` was asked.
#[derive(Default)]
struct Asked {
    project: Option<PathBuf>,
    json: bool,
    set: Vec<(String, String)>,
    apply: bool,
    /// The paths `--clean` names, when it was asked.
    clean: Option<Vec<String>>,
    /// `--offer declined`, when the person said no to signing after Share through Git.
    offer: Option<String>,
}

impl Asked {
    /// Why what was asked does not go together, when it does not.
    fn conflict(&self) -> Option<&'static str> {
        match &self.clean {
            Some(_) if self.offer.is_some() => Some("--offer takes no --clean"),
            Some(_) if !self.set.is_empty() => Some("--clean takes no --set"),
            Some(paths) if paths.is_empty() => Some("--clean needs the files or folders to clean"),
            None if self.offer.is_some() && (!self.set.is_empty() || self.apply) => {
                Some("--offer takes no --set and no --apply")
            }
            None if self.offer.as_deref().is_some_and(|o| o != "declined") => {
                Some("--offer takes declined")
            }
            None if self.apply && self.set.is_empty() && self.offer.is_none() => {
                Some("--apply needs a --set or a --clean to carry out")
            }
            _ => None,
        }
    }
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--project needs a value", 2));
                };
                asked.project = Some(v.into());
                i += 1;
            }
            "--json" => asked.json = true,
            "--apply" => asked.apply = true,
            "--offer" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--offer needs declined", 2));
                };
                asked.offer = Some(v.clone());
                i += 1;
            }
            "--clean" => {
                asked.clean.get_or_insert_default();
            }
            "--set" => {
                let Some((target, choice)) = args.get(i + 1).and_then(|v| v.split_once('=')) else {
                    return Err(fail(
                        "--set needs <category|path>=shared|personal|category",
                        2,
                    ));
                };
                asked.set.push((target.to_owned(), choice.to_owned()));
                i += 1;
            }
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return Err(2);
            }
            other if other.starts_with('-') => {
                return Err(fail(&format!("unknown argument: {other}"), 2))
            }
            more => match (asked.clean.as_mut(), more.split_once('=')) {
                (Some(paths), _) => paths.push(more.to_owned()),
                // One --set takes every choice that follows it.
                (None, Some((target, choice))) if !asked.set.is_empty() => {
                    asked.set.push((target.to_owned(), choice.to_owned()));
                }
                _ => return Err(fail(&format!("unknown argument: {more}"), 2)),
            },
        }
        i += 1;
    }
    match asked.conflict() {
        Some(why) => Err(fail(why, 2)),
        None => Ok(asked),
    }
}

/// Says of each path `set` names that the records folder holds nothing there: the choice waits for
/// it, and a category written wrong reads as such a path.
fn note_absent(p: &Project, set: &[(String, String)]) {
    for (target, _) in set.iter().filter(|(t, _)| Category::parse(t).is_none()) {
        let Ok(rel) = p.typed(target) else {
            continue;
        };
        if !p.tree.files.contains(&rel) && !p.is_dir(&rel) {
            super::note(&format!(
                "{}/ has no {rel} yet, so the choice waits for it; categories: {}",
                p.site.records_name(),
                Category::ALL.map(Category::word).join(", ")
            ));
        }
    }
}

/// `ns share [--project DIR] [--json] [--set <target>=<choice>]... [--apply] |
/// --clean PATH... [--apply] | --offer declined`.
/// Exit: 0 done · 1 refused · 2 usage.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    if asked.offer.is_some() {
        let v = match decline_offer() {
            Ok(v) => v,
            Err(e) => return fail(&e, 1),
        };
        if asked.json {
            println!("{v}");
        } else {
            println!("shareOffer declined");
        }
        return 0;
    }
    let project = asked.project.clone().unwrap_or_else(super::default_project);
    let opened = Project::open(&project).and_then(|p| {
        if git_sharing::share_whole_history(&p.site) {
            Project::open(&project)
        } else {
            Ok(p)
        }
    });
    let p = match opened {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    let answer = match &asked.clean {
        Some(named) => clean(&p, named, asked.apply),
        None if asked.set.is_empty() => state(&p),
        None => {
            note_absent(&p, &asked.set);
            change(&p, &asked.set, asked.apply)
        }
    };
    let v = match answer {
        Ok(v) => v,
        Err(e) => return fail(&e, 1),
    };
    match &asked.clean {
        _ if asked.json => println!("{v}"),
        Some(_) => print_clean(&v),
        None if !asked.set.is_empty() => {
            let ignore_file = p.site.state().root().join(git_sharing::IGNORE_FILE);
            print_change(&v, &super::shown(&p.site, &ignore_file));
        }
        _ => print_state(&v),
    }
    0
}
