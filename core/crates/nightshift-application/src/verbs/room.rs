//! `ns room`: where the person's own room for the project is, outside the repository; promoting a
//! record from it into the shared tree, previewed with the room records it links to and anything
//! that must not leave the machine; and giving the room its own local Git history. Nothing is
//! staged, and the room gets no remote.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::planning::room;
use nightshift_domain::sharing;
use serde_json::{json, Value};

use super::share::Project;

const USAGE: &str = include_str!("../../usage/room.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("room: {message}");
    code
}

fn folder(p: &Project) -> Result<PathBuf, String> {
    room::folder(p.site.workspace())
        .ok_or_else(|| "the person has no Nightshift folder to keep a room in".to_owned())
}

/// The room, as the contract's `Room`.
///
/// # Errors
/// The room or its layout file cannot be read.
fn describe(p: &Project) -> Result<Value, String> {
    let at = folder(p)?;
    let overrides: Vec<Value> = room::overrides(p.site.workspace(), p.site.table())?
        .into_iter()
        .map(
            |o| json!({ "key": o.key, "path": o.path.display().to_string(), "refused": o.refused }),
        )
        .collect();
    Ok(json!({
        "path": at.display().to_string(),
        "history": crate::checkout::git::holds_repository(&at),
        "overrides": overrides,
        "records": room::records(&at)?,
    }))
}

/// Make the room its own Git repository, local only, and answer the room.
///
/// # Errors
/// The room cannot be made, or Git cannot start a repository in it.
fn init_history(p: &Project) -> Result<Value, String> {
    let at = folder(p)?;
    fs::create_dir_all(&at).map_err(|e| format!("{} cannot be made: {e}", at.display()))?;
    if !crate::checkout::git::holds_repository(&at) {
        crate::checkout::git::exchange(&at, &["init", "-q"], &[], |c| c == 0)?;
    }
    describe(p)
}

/// The record at `named` in the room: a path inside it, relative or absolute.
fn record(at: &Path, named: &str) -> Result<PathBuf, String> {
    let path = if Path::new(named).is_absolute() {
        PathBuf::from(named)
    } else {
        at.join(named)
    };
    let real = crate::system::fs::resolved(&path)
        .map_err(|e| format!("{} is not in the room: {e}", path.display()))?;
    let room = crate::system::fs::resolved(at)
        .map_err(|e| format!("{} cannot be read: {e}", at.display()))?;
    if !real.starts_with(&room) || !real.holds_file() {
        return Err(format!(
            "{named} is not a file in the room {}",
            at.display()
        ));
    }
    Ok(real)
}

/// Where a room record goes in the shared tree: under the shared path of the key the room moves
/// there, else at the same place in the records folder.
fn destination(p: &Project, room_dir: &Path, from: &Path) -> Result<PathBuf, String> {
    let moved = room::overrides(p.site.workspace(), p.site.table())?;
    let state = p.site.state().root();
    for o in moved.iter().filter(|o| o.refused.is_none()) {
        let base = crate::system::fs::resolved(&o.path).unwrap_or_else(|_| o.path.clone());
        if let Ok(rest) = from.strip_prefix(&base) {
            let shared = p
                .site
                .layout()
                .relative(&o.key, "")
                .ok_or_else(|| format!("the layout has no {}", o.key))?;
            return Ok(state.join(shared.trim_end_matches('/')).join(rest));
        }
    }
    let rest = from
        .strip_prefix(room_dir)
        .map_err(|_| format!("{} is not in the room", from.display()))?;
    Ok(state.join(rest))
}

/// What promoting `named` would copy into the shared tree, or did with `apply`, as the
/// contract's `PromoteAnswer`.
///
/// # Errors
/// The record is not a file in the room, or the destination already holds other content.
fn promote(p: &Project, named: &str, apply: bool) -> Result<Value, String> {
    let at = folder(p)?;
    let room_dir = crate::system::fs::resolved(&at)
        .map_err(|e| format!("{} cannot be read: {e}", at.display()))?;
    let from = record(&at, named)?;
    let to = destination(p, &room_dir, &from)?;
    let bytes = fs::read(&from).map_err(|e| format!("{} cannot be read: {e}", from.display()))?;
    let mut dependencies = Vec::new();
    let mut sensitive = Vec::new();
    let name_of = |path: &Path| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    if let Some(kind) = sharing::by_name(&name_of(&from)) {
        sensitive.push(json!({ "path": from.display().to_string(), "kind": kind.word() }));
    }
    if from.extension().is_some_and(|e| e == "md") {
        let text = String::from_utf8_lossy(&bytes);
        let base = from.parent().unwrap_or(&room_dir);
        for target in sharing::links(&text) {
            let linked = base.join(&target);
            let Ok(real) = crate::system::fs::resolved(&linked) else {
                continue;
            };
            if real.starts_with(&room_dir) && real != from {
                if let Some(kind) = sharing::by_name(&name_of(&real)) {
                    sensitive
                        .push(json!({ "path": real.display().to_string(), "kind": kind.word() }));
                }
                dependencies.push(real.display().to_string());
            }
        }
    }
    let differs = fs::read(&to).is_ok_and(|there| there != bytes);
    if apply {
        if differs {
            return Err(format!(
                "{} already holds other content; nothing was copied, so neither side's work is lost",
                to.display()
            ));
        }
        let parent = to.parent().unwrap_or(p.site.state().root());
        fs::create_dir_all(parent)
            .map_err(|e| format!("{} cannot be made: {e}", parent.display()))?;
        crate::system::write::replace_bytes(&to, &bytes)
            .map_err(|e| format!("{} was not written: {e}", to.display()))?;
    }
    Ok(json!({
        "from": from.display().to_string(),
        "to": to.display().to_string(),
        "dependencies": dependencies,
        "sensitive": sensitive,
        "applied": apply,
    }))
}

fn print(v: &Value) {
    let s = |x: &Value| x.as_str().map_or_else(|| x.to_string(), str::to_owned);
    if v.get("from").is_some() {
        println!("from {}", s(&v["from"]));
        println!("to {}", s(&v["to"]));
        for d in v["dependencies"].as_array().into_iter().flatten() {
            println!("depends {}", s(d));
        }
        for x in v["sensitive"].as_array().into_iter().flatten() {
            println!("sensitive {} {}", s(&x["kind"]), s(&x["path"]));
        }
        if v["applied"] == true {
            println!("copied into the shared tree; nothing was staged");
        } else {
            println!("preview nothing was copied: --apply copies it");
        }
        return;
    }
    println!("room {}", s(&v["path"]));
    println!(
        "history {}",
        if v["history"] == true {
            "own Git repository, local only"
        } else {
            "none"
        }
    );
    for o in v["overrides"].as_array().into_iter().flatten() {
        match o["refused"].as_str() {
            Some(why) => println!("override refused {} {}: {why}", s(&o["key"]), s(&o["path"])),
            None => println!("override {} {}", s(&o["key"]), s(&o["path"])),
        }
    }
    for record in v["records"].as_array().into_iter().flatten() {
        println!("record {}", s(record));
    }
}

/// `ns room [--project DIR] [--json] [--promote PATH [--apply] | --init-git]`.
/// Exit: 0 done · 1 refused · 2 usage.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut json_out, mut apply, mut init) = (None, false, false, false);
    let mut promoted: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--promote" => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"), 2);
                };
                if a == "--project" {
                    project = Some(PathBuf::from(v));
                } else {
                    promoted = Some(v.clone());
                }
                i += 1;
            }
            "--json" => json_out = true,
            "--apply" => apply = true,
            "--init-git" => init = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return 2;
            }
            other => return fail(&format!("unknown argument: {other}"), 2),
        }
        i += 1;
    }
    if apply && promoted.is_none() {
        return fail("--apply needs a --promote to carry out", 2);
    }
    if init && promoted.is_some() {
        return fail("--init-git and --promote are separate steps", 2);
    }
    let p = match Project::open(&project.unwrap_or_else(super::default_project)) {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    let answer = match (&promoted, init) {
        (Some(named), _) => promote(&p, named, apply),
        (None, true) => init_history(&p),
        (None, false) => describe(&p),
    };
    match answer {
        Ok(v) if json_out => println!("{v}"),
        Ok(v) => print(&v),
        Err(e) => return fail(&e, 1),
    }
    0
}
