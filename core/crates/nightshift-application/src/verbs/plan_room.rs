//! The plan room's verbs: `plan-enter` opens it and lists what the owner resumes from,
//! `plan-exit` is the owner closing it from a terminal, and `plan-record` reads or adds an
//! attributed line to a plan's record.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::lock::SHORT_WAIT;
use std::path::{Path, PathBuf};

use crate::attestation;
use crate::filing::archive;
use crate::host::hosts;
use crate::planning::plan_record;
use crate::planning::plan_room;
use crate::project::scaffold;
use crate::project::site::Site;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::shift::shift_log;
use nightshift_domain::attestation::{Role, PLAN_APPROVED};
use nightshift_domain::naming::slug;

const ENTER_USAGE: &str = include_str!("../../usage/plan-enter.txt");
const EXIT_USAGE: &str = include_str!("../../usage/plan-exit.txt");
const RECORD_USAGE: &str = include_str!("../../usage/plan-record.txt");
const WRITE_USAGE: &str = include_str!("../../usage/plan-write.txt");
/// Say `message` of the verb `verb` on the error stream, and end with `code`.
pub(super) fn fail(verb: &str, message: &str, code: u8) -> u8 {
    eprintln!("{verb}: {message}");
    code
}

/// The site of `project`'s workspace, or the message that says why there is none.
fn site_of(verb: &str, project: &Path, setup_hint: &str) -> Result<Site, u8> {
    let ws = workspace_root(project).map_err(|e| fail(verb, &e.to_string(), 1))?;
    let ns = records_folder(&ws);
    let link = ns.is_link();
    if !ns.holds_folder() || link {
        return Err(fail(verb, &format!("{}{setup_hint}", no_records(&ws)), 1));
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

/// The value given last for `flag`.
pub(super) fn value(pairs: &[(String, String)], flag: &str) -> Option<String> {
    pairs
        .iter()
        .rev()
        .find(|(f, _)| f == flag)
        .map(|(_, v)| v.clone())
}

/// What entering resumes from: the record, its open plans, the decision threads, the waiting
/// plans and what waits for review.
fn record(site: &Site) {
    if crate::planning::plans::root(site).is_some() {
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
    if archive::site_shares(site, "decisions") && crate::planning::plans::root(site).is_none() {
        println!(
            "decision threads go in {}, one file each",
            site.name("decisions")
        );
    }
    for thread in plan_room::threads_open(site) {
        println!("open thread: {thread}");
    }
    if crate::planning::plans::root(site).is_some() {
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
    use crate::rules::catalog::{PLAN_CONTRACTS, PLAN_ITEMS};
    for (catalog, what) in [
        (PLAN_CONTRACTS, "plan contract"),
        (PLAN_ITEMS, "plan item template"),
    ] {
        for offer in crate::planning::plan_choice::offers(site, catalog) {
            let mark = if offer.chosen { " · in use" } else { "" };
            println!("{what}: {} · {}{mark}", offer.key, offer.title);
        }
    }
    profiles(site);
}

/// The plan room's questions the profile `held` answers already, one line each.
fn say_answers(held: &nightshift_domain::profile::Profile) {
    if !held.skills.is_empty() {
        let words = nightshift_domain::assignment::Assignment {
            skills: held.skills.clone(),
            ..nightshift_domain::assignment::Assignment::default()
        };
        println!("skills: {words}");
    }
    if let Some(said) = &held.brainstorming {
        println!("brainstorming: {said}");
    }
    if let Some(evidence) = &held.evidence {
        println!("evidence: {}", evidence.words);
    }
    if let Some(review) = &held.review {
        println!("review: {}", review.words);
    }
}

/// The profiles a new plan can choose, one line each with the project's marked, when the catalog
/// holds more than one: with one, there is nothing to ask.
fn profiles(site: &Site) {
    use crate::rules::profile;
    let Some(plugin) = crate::installed::plugin::root() else {
        return;
    };
    let all = crate::rules::catalog::index("ns", &plugin, Some(site), profile::PROFILES);
    let in_use = profile::of_project(site).unwrap_or_else(|| profile::RECOMMENDED.to_owned());
    let several = all.len() > 1;
    for entry in all {
        let mark = if entry.key == in_use {
            " · in use"
        } else {
            ""
        };
        if several {
            println!("profile: {} · {}{mark}", entry.key, entry.title);
        } else if entry.key != in_use {
            continue;
        }
        if let Ok((_, held)) = profile::read(site, &entry.key) {
            say_answers(&held);
        }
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
            crate::system::env::var(hosts::HOST_ENV)
                .ok()
                .filter(|h| !h.is_empty())
        })
        .unwrap_or_else(|| hosts::legacy_default().to_owned());
    if !hosts::known(&host) {
        return fail("plan-enter", &hosts::no_host(&host), 1);
    }
    let site = match site_of("plan-enter", Path::new(&project), " — run Setup first") {
        Ok(site) => site,
        Err(code) => return code,
    };
    let new = match plan_room::enter(&site, &host) {
        Ok(new) => new,
        Err(e) => {
            let why = format!("could not write {}: {e}", site.name("plan-room"));
            return fail("plan-enter", &why, 1);
        }
    };
    let opening = plan_room::opening(&site).unwrap_or_default();
    if !new {
        println!("plan room already {opening}, bound to no conversation yet");
        record(&site);
        return 0;
    }
    if let Err(e) = shift_log::append(&site, &format!("plan room opened ({host})")) {
        eprintln!("plan-enter: the shift log was not written: {e}");
    }
    println!("plan room {opening}");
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
    let how = "ran plan-exit in a terminal";
    let renamed = match plan_room::leave(&site, plan_room::Whose::Everyone, how) {
        Ok(renamed) => renamed,
        Err(e) => {
            let why = format!("could not remove {}: {e}", site.name("plan-room"));
            return fail("plan-exit", &why, 1);
        }
    };
    println!("plan room closed: nothing is fenced any more");
    for line in renamed {
        println!("plan {line}");
    }
    0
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
    let ws = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        super::refuse(&what, Some(&repair))
    })?;
    let site = match Site::open(&ws, super::named_shift()) {
        Ok(site) => site,
        Err(e) => {
            return Err(super::refuse(
                &format!("layout the layout table cannot be read: {e}"),
                None,
            ))
        }
    };
    if slug(plan).is_empty() {
        return Err(super::refuse(
            &format!("plan {plan} has no letters or digits to name it by"),
            None,
        ));
    }
    let Some(record_file) = plan_record::file(&site, plan) else {
        return Err(super::refuse(
            "layout this workspace keeps no plan records",
            Some("preview the move to the current layout with ns migrate-state, make it with --apply"),
        ));
    };
    let waiting = crate::planning::plans::named(&site, plan)
        .map_err(|why| super::refuse(&format!("plan {why}"), None))?;
    let plan_file = waiting.list(&site);
    let text = crate::shift::punch_file::read(&plan_file).map_err(|e| {
        let shown = super::shown(&site, &plan_file);
        super::refuse(&format!("plan {shown} could not be read: {e}"), None)
    })?;
    Ok(Opened {
        site,
        key: waiting.key,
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
        for line in plan_record::lines(&record_file) {
            let at: &str = if line.revision.is_empty() {
                plan_record::UNKNOWN
            } else {
                &line.revision
            };
            println!("record {} by {} at {at}", line.action, line.who);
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

/// Append one attributed line for `p`, in the name of `--by` or of the person who runs it.
fn add(site: &Site, pairs: &[(String, String)], p: &Plan<'_>) -> u8 {
    let who = match super::acting(site, &value(pairs, "--by").unwrap_or_default()) {
        Ok(who) => who,
        Err(code) => return code,
    };
    let mut extras = Vec::new();
    if let Some(run) = value(pairs, "--shift").filter(|r| !r.is_empty()) {
        extras.push(plan_record::shift_field(&run));
    }
    if let Some(note) = value(pairs, "--note").filter(|n| !n.is_empty()) {
        let note: String = note.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        extras.push(format!("note {note}"));
    }
    let pending = if p.action == "approved" {
        let req = attestation::request(
            PLAN_APPROVED,
            &format!("plan:{}", p.key),
            "approved",
            Role::Approved,
        );
        let did = attestation::did_of_call(site, &req, false);
        if let Err(why) = attestation::before_verb(site, &did, PLAN_APPROVED) {
            return super::refuse(
                &why,
                Some("click it in the app, confirm it in a terminal, or answer yes in the chat"),
            );
        }
        Some((did, req))
    } else {
        None
    };
    if plan_record::append(p.record, p.text, p.action, &who, &extras).is_err() {
        return super::refuse(
            &format!(
                "record could not write {}/{}.md",
                site.name("plan-records"),
                p.key
            ),
            Some(&super::write_again(site)),
        );
    }
    let mut asks = None;
    if let Some((did, req)) = pending {
        match attestation::after_verb(site, did.clone(), req.clone()) {
            Ok(done) => attestation::tell(&done),
            Err(why) => {
                return super::refuse(
                    &why,
                    Some("the approval is saved; sign it with your own key, then run ns verify"),
                )
            }
        }
        let act = format!("the plan “{}” is approved as it stands", p.key);
        asks = attestation::ask_after(site, &did, &req, &act);
    }
    println!("ok record {} by {who} at revision {}", p.action, p.rev);
    if let Some(line) = asks {
        println!("{line}");
    }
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
        return super::refuse(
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
    let next = crate::record::shared_text::revised(site, &was.file, &was.text, &given);
    let Some(_held) = site.hold(SHORT_WAIT) else {
        return super::refuse(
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
    if let Err(e) = crate::shift::punch_file::change(&opened.file, &opened.text, &next) {
        return super::refuse(
            &format!("write {} could not be written: {e}", opened.file.display()),
            Some(&super::write_again(site)),
        );
    }
    // The plan's files keep one spelling of it, so the revision is that of what they hold now.
    match crate::shift::punch_file::read(&opened.file) {
        Ok(held) => println!("ok written revision {}", plan_record::revision(&held)),
        Err(e) => {
            return super::refuse(
                &format!(
                    "read {} is written and could not be read again: {e}",
                    opened.file.display()
                ),
                Some("read the plan's revision with ns plan-record before the next change"),
            )
        }
    }
    0
}
