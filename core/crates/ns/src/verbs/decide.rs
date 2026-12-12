//! `ns decide`: answer one parked decision. Sets its status, who answered and when, appends the
//! note under a new `## Answer`, and for a follow-up adds one open item to the named plan, linked
//! both ways. The pages that list decisions are rebuilt after.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::{decision, naming, plan, punch, record};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::lock::PidLock;
use nightshift_infra::paths::relative;
use nightshift_infra::plans::start_named;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{decision_pages, ids, work_target, write};

const USAGE: &str = include_str!("../../usage/decide.txt");

fn usage_error(message: &str) -> u8 {
    eprintln!("decide: {message}");
    2
}

fn refuse(what: &str, repair: &str) -> u8 {
    println!("refuse {what}");
    if !repair.is_empty() {
        println!("repair {repair}");
    }
    1
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], "")
}

struct Call {
    project: PathBuf,
    id: String,
    answer: String,
    by: String,
    note: String,
    plan: String,
}

fn parse(args: &[String]) -> Result<Call, u8> {
    let mut c = Call {
        project: super::project_from(&[
            "CLAUDE_PROJECT_DIR",
            "CODEX_PROJECT_DIR",
            "CURSOR_PROJECT_DIR",
        ]),
        id: String::new(),
        answer: String::new(),
        by: String::new(),
        note: String::new(),
        plan: String::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--by" | "--note" | "--plan" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(usage_error(&format!("{arg} needs a value")));
                };
                match arg {
                    "--project" => c.project = value.into(),
                    "--by" => value.clone_into(&mut c.by),
                    "--note" => value.clone_into(&mut c.note),
                    _ => value.clone_into(&mut c.plan),
                }
                i += 2;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            a if a.starts_with("--") => return Err(usage_error(&format!("unknown argument: {a}"))),
            a if c.id.is_empty() => a.clone_into(&mut c.id),
            a if c.answer.is_empty() => a.clone_into(&mut c.answer),
            a => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
        i += 1;
    }
    for field in [&mut c.id, &mut c.answer, &mut c.note, &mut c.plan] {
        *field = one_line(field);
    }
    Ok(c)
}

fn status_of(answer: &str) -> Option<&'static str> {
    match answer {
        "approve" => Some("approved"),
        "reject" => Some("rejected"),
        "ignore" => Some("ignored"),
        "follow-up" => Some("follow-up"),
        _ => None,
    }
}

pub fn run(args: &[String]) -> u8 {
    let c = match parse(args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    if c.id.is_empty() {
        return usage_error("an id is required");
    }
    let Some(status) = status_of(&c.answer) else {
        return usage_error("the answer is approve, reject, follow-up or ignore");
    };
    if c.answer == "follow-up" && c.plan.trim().is_empty() {
        return usage_error("follow-up needs --plan");
    }
    let (site, ns, by) = match resolve(&c) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let Some(lock) = site.path("lock") else {
        return refuse("the lock is busy", "wait, then run ns decide again");
    };
    let Some(held) = PidLock::acquire(&lock, 10) else {
        return refuse("the lock is busy", "wait, then run ns decide again");
    };
    let Some(file) = find(&ns, &c.id) else {
        return refuse(
            &format!("no decision {}", c.id),
            &format!("open decisions:{}", open_ids(&ns)),
        );
    };
    let text = fs::read_to_string(&file).unwrap_or_default();
    let body = record::body(&text);
    let first = body.split('\n').next().unwrap_or("").trim_end_matches('\r');
    let title = first.strip_prefix("# ").unwrap_or(first);
    let title = if title.is_empty() {
        c.id.clone()
    } else {
        title.to_owned()
    };
    let mut link = String::new();
    if c.answer == "follow-up" {
        match follow(&site, &file, &title, &c.id, &c.plan) {
            Ok(l) => link = l,
            Err(()) => {
                return refuse(
                    &format!("plan {} did not take the item", c.plan),
                    "run ns plan-new --name and read the reason",
                )
            }
        }
    }
    if answer(&file, status, &by, &c.note, &link).is_err() {
        return refuse(
            &format!("decision {} was not updated", c.id),
            "check that .nightshift/ is writable, then run this again",
        );
    }
    drop(held);
    // A project-inbox file is not under a run: deriving the run from it would name the wrong folder.
    let run = file
        .strip_prefix(ns.join("runs"))
        .ok()
        .and_then(|r| r.components().next())
        .map(|r| r.as_os_str().to_string_lossy().into_owned());
    let pages_site = match run {
        Some(run) => site.for_run(&run),
        None => site,
    };
    if decision_pages::build(&pages_site).is_err() {
        return refuse(
            "the answer is saved, but the decision pages were not rewritten",
            "run ns pages",
        );
    }
    println!("ok answer {status} {} by {by}", c.id);
    0
}

/// The site, its state folder and the name to put on the answer, or the refusal already printed.
fn resolve(c: &Call) -> Result<(Site, PathBuf, String), u8> {
    let Ok(workspace) = workspace_root(&c.project) else {
        return Err(refuse(
            &format!("workspace no workspace at {}", c.project.display()),
            "run Setup in the project first",
        ));
    };
    let ns = workspace.join(".nightshift");
    if !ns.is_dir() || fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(refuse(
            &format!("workspace no .nightshift/ at {}", workspace.display()),
            "run Setup in the project first",
        ));
    }
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        return Err(refuse(
            &format!("workspace no .nightshift/ at {}", workspace.display()),
            "run Setup in the project first",
        ));
    };
    if site.path("decision-index").is_none() {
        return Err(refuse(
            "layout the workspace keeps no decision files",
            "preview the move to run folders with ns migrate-state, make it with --apply",
        ));
    }
    let by = if c.by.is_empty() {
        git_user_name(&site)
    } else {
        c.by.clone()
    };
    let by = one_line(&by);
    if by.trim().is_empty() {
        return Err(refuse(
            "name no --by and no Git user name",
            "pass --by with the name to put on the answer",
        ));
    }
    if by.contains(" · ") {
        return Err(refuse(
            &format!("name {by} holds the record's separator"),
            "pass a name without ' · '",
        ));
    }
    Ok((site, ns, by))
}

fn git_user_name(site: &Site) -> String {
    let target = work_target::work_target(site).unwrap_or_else(|_| site.workspace().to_path_buf());
    Command::new("git")
        .arg("-C")
        .arg(target)
        .args(["config", "user.name"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| one_line(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// The id `ns decide` matches: the header's, when an older file carries one, else the one at the
/// end of the file name. None for a notice.
fn id_of(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    if decision::is_notice(&text) {
        return None;
    }
    let header = record::get(&text, "id");
    if !header.is_empty() {
        return Some(header);
    }
    decision::file_id(&file.file_name()?.to_string_lossy())
}

fn decision_files(ns: &Path) -> Vec<PathBuf> {
    let md = |dir: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir)
            .map(|e| {
                e.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension().is_some_and(|x| x == "md")
                            && is_plain_file(p)
                            && !p
                                .file_name()
                                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let mut runs: Vec<PathBuf> = fs::read_dir(ns.join("runs"))
        .map(|e| e.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    runs.sort();
    let mut out: Vec<PathBuf> = runs
        .iter()
        .flat_map(|r| md(&r.join("inbox/decisions")))
        .collect();
    out.extend(md(&ns.join("inbox/decisions")));
    out
}

fn find(ns: &Path, id: &str) -> Option<PathBuf> {
    decision_files(ns)
        .into_iter()
        .filter(|f| {
            f.file_stem()
                .is_some_and(|s| s.to_string_lossy().ends_with(id))
        })
        .find(|f| id_of(f).as_deref() == Some(id))
}

fn open_ids(ns: &Path) -> String {
    decision_files(ns)
        .iter()
        .filter(|f| fs::read_to_string(f).is_ok_and(|t| record::get(&t, "status") == "open"))
        .filter_map(|f| id_of(f))
        .fold(String::new(), |out, id| out + " " + &id)
}

fn answer(file: &Path, status: &str, by: &str, note: &str, link: &str) -> Result<(), ()> {
    let mut text = fs::read_to_string(file).map_err(|_| ())?;
    for (key, value) in [
        ("status", status.to_owned()),
        ("by", by.to_owned()),
        ("answered", local_now(Precision::Minute)),
    ] {
        text = record::set(&text, key, &value).ok_or(())?;
    }
    for part in ["\n## Answer\n\n", status, " by ", by, "\n"] {
        text.push_str(part);
    }
    for extra in [note, link] {
        if !extra.is_empty() {
            text.push('\n');
            text.push_str(extra);
            text.push('\n');
        }
    }
    write::replace(file, &text).map_err(|_| ())
}

/// One open item on the named plan, linked both ways; the answer's link to the plan. The caller
/// holds the lock.
fn follow(site: &Site, file: &Path, title: &str, id: &str, name: &str) -> Result<String, ()> {
    if naming::slug(name).is_empty() {
        return Err(());
    }
    let plan_file = match start_named(site, name) {
        Ok(
            nightshift_infra::plans::Started::Wrote(f) | nightshift_infra::plans::Started::Kept(f),
        ) => f,
        Err(why) => {
            eprintln!("{why}");
            return Err(());
        }
    };
    if !is_plain_file(&plan_file) {
        return Err(());
    }
    let text = fs::read_to_string(&plan_file).map_err(|_| ())?;
    let taken = punch::item_ids(&text);
    let item = ids::fresh(site, &taken).ok_or(())?;
    let dir = |p: &Path| {
        p.parent()
            .map(|d| d.display().to_string())
            .unwrap_or_default()
    };
    let href = relative(&dir(&plan_file), &file.display().to_string());
    let back = relative(&dir(file), &plan_file.display().to_string());
    if href.is_empty() || back.is_empty() {
        return Err(());
    }
    let pad = format!("\n- [ ] **{title}** <!-- id: {item} -->\n  - [{id}]({href})\n");
    write::replace(&plan_file, &plan::insert_items(&text, &pad)).map_err(|_| ())?;
    Ok(format!("[{name}]({back})"))
}
