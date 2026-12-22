//! The plan room's verbs: `plan-enter` opens it and lists what the owner resumes from,
//! `plan-exit` is the owner closing it from a terminal, and `plan-record` reads or adds an
//! attributed line to a plan's record.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::slug;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{archive, git, hosts, plan_record, plan_room, scaffold, shift_log};

const ENTER_USAGE: &str = include_str!("../../usage/plan-enter.txt");
const EXIT_USAGE: &str = include_str!("../../usage/plan-exit.txt");
const RECORD_USAGE: &str = include_str!("../../usage/plan-record.txt");
const WRITE_USAGE: &str = include_str!("../../usage/plan-write.txt");
/// How many times a write tries the site lock before it refuses.
const LOCK_TRIES: u32 = 20;

fn fail(verb: &str, message: &str, code: u8) -> u8 {
    eprintln!("{verb}: {message}");
    code
}

/// The site of `project`'s workspace, or the message that says why there is none.
fn site_of(verb: &str, project: &Path, setup_hint: &str) -> Result<Site, u8> {
    let Ok(ws) = workspace_root(project) else {
        return Err(fail(
            verb,
            &format!("no workspace at {}", project.display()),
            1,
        ));
    };
    let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
    let link = fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink());
    if !ns.is_dir() || link {
        return Err(fail(
            verb,
            &format!("no .nightshift/ at {}{setup_hint}", ws.display()),
            1,
        ));
    }
    Site::open(&ws, super::named_shift())
        .map_err(|e| fail(verb, &format!("the layout table cannot be read: {e}"), 1))
}

/// `--project` and the flags a verb takes with a value, the rest refused.
fn parse(
    verb: &str,
    args: &[String],
    flags: &[&str],
    usage: &str,
    code: u8,
) -> Result<Vec<(String, String)>, u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" {
            print!("{usage}");
            return Err(code);
        }
        if !flags.contains(&a) {
            return Err(fail(verb, &format!("unknown argument: {a}"), code));
        }
        let Some(v) = args.get(i + 1) else {
            return Err(fail(verb, &format!("{a} needs a value"), code));
        };
        out.push((a.to_owned(), v.clone()));
        i += 2;
    }
    Ok(out)
}

fn value(pairs: &[(String, String)], flag: &str) -> Option<String> {
    pairs
        .iter()
        .rev()
        .find(|(f, _)| f == flag)
        .map(|(_, v)| v.clone())
}

/// What entering resumes from: the record, its open plans, the decision threads, the waiting
/// plans and what waits for review.
fn record(site: &Site) {
    if nightshift_infra::plans::root(site).is_some() {
        println!(
            "plan folder {}<name>/ from the first planning session: start it with ns plan-new --name <working title>, keep the discussion in its discussion.md and its decision threads in its decisions/, one file each",
            plan_room::place_name(site)
        );
    } else {
        if scaffold::scaffold(site, &["plan-record".to_owned()]).is_err() {
            eprintln!("plan-enter: could not create {}", site.name("plan-record"));
        }
        println!("plan record {}", site.name("plan-record"));
    }
    let open = plan_room::record_open(site);
    if open.is_empty() {
        println!("open plan: none");
    }
    for line in open {
        println!("open plan: {line}");
    }
    if archive::site_shares(site, "decisions") && nightshift_infra::plans::root(site).is_none() {
        println!(
            "decision threads go in {}, one file each",
            site.name("decisions")
        );
    }
    for thread in plan_room::threads_open(site) {
        println!("open thread: {thread}");
    }
    if nightshift_infra::plans::root(site).is_some() {
        let plans = plan_room::plans(site);
        if plans.is_empty() {
            println!("plan file: none");
        }
        for (key, name, open) in plans {
            println!("plan file: {key} · {name} · {open} open");
        }
        offers(site);
    }
    for line in plan_room::review(site) {
        println!("{line}");
    }
}

/// What a new plan can start from: one line for each plan contract and each plan item template, the
/// one in use marked, so a catalog with more than one entry is asked about.
fn offers(site: &Site) {
    use nightshift_infra::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    for (catalog, what) in [
        (PLAN_CONTRACTS, "plan contract"),
        (PLAN_ITEMS, "plan item template"),
    ] {
        for offer in nightshift_infra::plan_choice::offers(site, catalog) {
            let mark = if offer.chosen { " · in use" } else { "" };
            println!("{what}: {} · {}{mark}", offer.key, offer.title);
        }
    }
    profiles(site);
}

/// The profiles a new plan can choose, one line each with the project's marked, when the catalog
/// holds more than one: with one, there is nothing to ask.
fn profiles(site: &Site) {
    use nightshift_infra::profile;
    let Some(plugin) = nightshift_infra::plugin::root() else {
        return;
    };
    let all = nightshift_infra::catalog::index("ns", &plugin, Some(site), profile::PROFILES);
    if all.len() < 2 {
        return;
    }
    let in_use = profile::of_project(site).unwrap_or_else(|| profile::RECOMMENDED.to_owned());
    for entry in all {
        let mark = if entry.key == in_use {
            " · in use"
        } else {
            ""
        };
        println!("profile: {} · {}{mark}", entry.key, entry.title);
    }
}

/// `ns plan-enter --project DIR [--host HOST]`. Exit 0 open, 1 usage or resolve.
pub fn run_enter(args: &[String]) -> u8 {
    let pairs = match parse("plan-enter", args, &["--project", "--host"], ENTER_USAGE, 1) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project") else {
        return fail("plan-enter", "--project is required", 1);
    };
    let host = value(&pairs, "--host")
        .or_else(|| {
            std::env::var(hosts::HOST_ENV)
                .ok()
                .filter(|h| !h.is_empty())
        })
        .unwrap_or_else(|| hosts::legacy_default().to_owned());
    if !hosts::known(&host) {
        return fail("plan-enter", &format!("unknown host: {host}"), 1);
    }
    let site = match site_of("plan-enter", Path::new(&project), " — run Setup first") {
        Ok(site) => site,
        Err(code) => return code,
    };
    if plan_room::is_open(&site) {
        let bound = plan_room::bound(&site);
        if bound.is_empty() {
            println!(
                "plan room already {}, bound to no conversation yet",
                plan_room::opening(&site)
            );
        } else {
            println!("plan room already open, bound to conversation {bound}");
        }
        record(&site);
        return 0;
    }
    if plan_room::enter(&site, &host).is_err() {
        return fail(
            "plan-enter",
            &format!("could not write {}", site.name("plan-room")),
            1,
        );
    }
    if let Err(e) = shift_log::append(&site, &format!("plan room opened ({host})")) {
        eprintln!("plan-enter: the shift log was not written: {e}");
    }
    println!("plan room {}", plan_room::opening(&site));
    println!("plan goes in {}", plan_room::place_name(&site));
    record(&site);
    0
}

/// `ns plan-exit --project DIR`. Exit 0 closed or no room was open, 1 usage, resolve, or the
/// marker could not be removed.
pub fn run_exit(args: &[String]) -> u8 {
    let pairs = match parse("plan-exit", args, &["--project"], EXIT_USAGE, 1) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project") else {
        return fail("plan-exit", "--project is required", 1);
    };
    let site = match site_of("plan-exit", Path::new(&project), "") {
        Ok(site) => site,
        Err(code) => return code,
    };
    if !plan_room::is_open(&site) {
        println!("plan room was not open");
        return 0;
    }
    let Ok(renamed) = plan_room::leave(&site, "ran plan-exit in a terminal") else {
        return fail(
            "plan-exit",
            &format!("could not remove {}", site.name("plan-room")),
            1,
        );
    };
    println!("plan room closed: nothing is fenced any more");
    for line in renamed {
        println!("plan {line}");
    }
    0
}

fn refuse(what: &str, repair: Option<&str>) -> u8 {
    println!("refuse {what}");
    if let Some(r) = repair {
        println!("repair {r}");
    }
    1
}

/// A waiting plan opened for a verb: its site, key, file, record and text.
struct Opened {
    site: Site,
    key: String,
    file: PathBuf,
    record: PathBuf,
    text: String,
}

/// Open the plan `plan` of the workspace `--project` names, or print why there is none.
fn open_plan(pairs: &[(String, String)], plan: &str) -> Result<Opened, u8> {
    let project: PathBuf =
        value(pairs, "--project").map_or_else(super::host_project, PathBuf::from);
    let Ok(ws) = workspace_root(&project) else {
        return Err(refuse(
            &format!("workspace no workspace at {}", project.display()),
            Some("run Setup in the project first"),
        ));
    };
    let site = match Site::open(&ws, super::named_shift()) {
        Ok(site) => site,
        Err(e) => {
            return Err(refuse(
                &format!("layout the layout table cannot be read: {e}"),
                None,
            ))
        }
    };
    if slug(plan).is_empty() {
        return Err(refuse(
            &format!("plan {plan} has no letters or digits to name it by"),
            None,
        ));
    }
    let Some(record_file) = plan_record::file(&site, plan) else {
        return Err(refuse(
            "layout this workspace keeps no plan records",
            Some("preview the move to the current layout with ns migrate-state, make it with --apply"),
        ));
    };
    let opened = nightshift_infra::plans::find(&site, plan).and_then(|w| {
        let file = w.list(&site);
        let text = fs::read_to_string(&file).ok()?;
        Some((w.key, file, text))
    });
    let Some((key, plan_file, text)) = opened else {
        return Err(refuse(
            &format!("plan no plan named {plan} in {}", site.name("plans")),
            Some("choose one of the folders there"),
        ));
    };
    Ok(Opened {
        site,
        key,
        file: plan_file,
        record: record_file,
        text,
    })
}

/// `ns plan-record [--project DIR] --plan NAME [--action A [--by NAME] [--shift RUN] [--note T]]`.
/// Exit 0 printed or recorded, 1 refused, 2 usage.
pub fn run_record(args: &[String]) -> u8 {
    let flags = [
        "--project",
        "--plan",
        "--action",
        "--by",
        "--shift",
        "--note",
    ];
    let pairs = match parse("plan-record", args, &flags, RECORD_USAGE, 2) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(plan) = value(&pairs, "--plan").filter(|p| !p.is_empty()) else {
        return fail("plan-record", "--plan is required", 2);
    };
    let action = value(&pairs, "--action").unwrap_or_default();
    if !matches!(
        action.as_str(),
        "" | "proposed" | "approved" | "reviewed" | "decided"
    ) {
        return fail(
            "plan-record",
            "--action must be proposed, approved, reviewed or decided",
            2,
        );
    }
    let opened = match open_plan(&pairs, &plan) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let Opened {
        site,
        key,
        record: record_file,
        text,
        ..
    } = opened;
    let rev = plan_record::revision(&text);
    if action.is_empty() {
        println!("revision {rev}");
        for (a, name, at) in plan_record::lines(&record_file) {
            let at = if at.is_empty() {
                "unknown".to_owned()
            } else {
                at
            };
            println!("record {a} by {name} at {at}");
        }
        return 0;
    }
    add(
        &site,
        &pairs,
        &Plan {
            key: &key,
            text: &text,
            rev: &rev,
            action: &action,
            record: &record_file,
        },
    )
}

/// The plan an action is recorded against.
struct Plan<'a> {
    key: &'a str,
    text: &'a str,
    rev: &'a str,
    action: &'a str,
    record: &'a Path,
}

/// Append one attributed line for `p`, the name from `--by` or the Git user.
fn add(site: &Site, pairs: &[(String, String)], p: &Plan<'_>) -> u8 {
    let by = value(pairs, "--by")
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| git::user_name(site));
    let by: String = by.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    if by.trim().is_empty() {
        return refuse(
            "name no --by and no Git user name to record",
            Some("pass --by with the name to put on the record"),
        );
    }
    if by.contains(" · ") {
        return refuse(
            &format!("name {by} holds the record's separator"),
            Some("pass a name without ' · '"),
        );
    }
    let mut extras = Vec::new();
    if let Some(run) = value(pairs, "--shift").filter(|r| !r.is_empty()) {
        extras.push(plan_record::shift_field(&run));
    }
    if let Some(note) = value(pairs, "--note").filter(|n| !n.is_empty()) {
        let note: String = note.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        extras.push(format!("note {note}"));
    }
    if plan_record::append(p.record, p.text, p.action, &by, &extras).is_err() {
        return refuse(
            &format!(
                "record could not write {}/{}.md",
                site.name("plan-records"),
                p.key
            ),
            Some("check that .nightshift/ is writable, then run this again"),
        );
    }
    println!("ok record {} by {by} at revision {}", p.action, p.rev);
    0
}

/// `ns plan-write [--project DIR] --plan NAME --revision REV --from FILE`: replace a waiting
/// plan's text with FILE's, only while the plan is still at REV, under the site lock, so a writer
/// never overwrites a later edit it has not seen. Exit 0 written, 1 refused (stale included), 2 usage.
pub fn run_write(args: &[String]) -> u8 {
    let flags = ["--project", "--plan", "--revision", "--from"];
    let pairs = match parse("plan-write", args, &flags, WRITE_USAGE, 2) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let (Some(plan), Some(based_on), Some(from)) = (
        value(&pairs, "--plan").filter(|p| !p.is_empty()),
        value(&pairs, "--revision").filter(|r| !r.is_empty()),
        value(&pairs, "--from").filter(|f| !f.is_empty()),
    ) else {
        return fail(
            "plan-write",
            "--plan, --revision and --from are required",
            2,
        );
    };
    let Ok(given) = fs::read_to_string(&from) else {
        return refuse(
            &format!("from {from} cannot be read as text"),
            Some("pass the file that holds the plan's new text"),
        );
    };
    // The plan is read again under the lock, so the revision it is checked at is the one written over.
    let was = match open_plan(&pairs, &plan) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let site = &was.site;
    let next = nightshift_infra::shared_text::revised(site, &was.file, &was.text, &given);
    let Some(_held) = site
        .path("lock")
        .and_then(|l| nightshift_infra::lock::PidLock::acquire(&l, LOCK_TRIES))
    else {
        return refuse(
            "lock another writer holds the site lock",
            Some("run this again"),
        );
    };
    let opened = match open_plan(&pairs, &plan) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let current = plan_record::revision(&opened.text);
    if current != based_on {
        println!("refuse stale the plan is at revision {current}, not {based_on}");
        println!("current {current}");
        println!("repair read the plan again and make the change on revision {current}");
        return 1;
    }
    if let Err(e) = nightshift_infra::write::replace(&opened.file, &next) {
        return refuse(
            &format!("write {} could not be written: {e}", opened.file.display()),
            Some("check that .nightshift/ is writable, then run this again"),
        );
    }
    println!("ok written revision {}", plan_record::revision(&next));
    0
}
