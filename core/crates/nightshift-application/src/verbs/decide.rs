//! `ns decide`: answer one parked decision. Sets its status, who answered and when, appends the
//! note under a new `## Answer`, and for a follow-up adds one open item to the named plan, linked
//! both ways. The pages that list decisions are rebuilt after. With `--submission`, the first
//! answer is the answer: the same submission sent again changes nothing, and any other is told who
//! answered. An answer that comes after a live card's default shipped is recorded as a follow-up,
//! and an answer to a live card reaches the shift as a message. `wait` returns once the decision
//! is answered.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::ask::{self, Card};
use nightshift_domain::{decision, naming, plan, punch, record};
use nightshift_infra::clock::{epoch_now, local_now, Precision};
use nightshift_infra::labels::{Labels, PRIORITIES, TAGS};
use nightshift_infra::lock::PidLock;
use nightshift_infra::paths::relative;
use nightshift_infra::plans::start_named;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{decision_pages, ids, write};

const USAGE: &str = include_str!("../../usage/decide.txt");

fn usage_error(message: &str) -> u8 {
    eprintln!("decide: {message}");
    2
}

/// Every refusal of `ns decide` names its repair.
fn refuse(what: &str, repair: &str) -> u8 {
    super::refuse(what, Some(repair))
}

/// The exit status of an answer that lost to an earlier one.
const ANSWERED: u8 = 3;
/// How long `wait` watches for an answer when no time is named, and how often it looks.
const WAIT_SECONDS: u64 = 540;
const WAIT_STEP: std::time::Duration = std::time::Duration::from_secs(2);

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], "")
}

#[derive(Default)]
struct Call {
    project: PathBuf,
    id: String,
    answer: String,
    by: String,
    note: String,
    plan: String,
    submission: String,
    seconds: u64,
    priority: Option<String>,
    tags: Option<String>,
}

fn parse(args: &[String]) -> Result<Call, u8> {
    let mut c = Call {
        project: super::host_project(),
        seconds: WAIT_SECONDS,
        ..Call::default()
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--by" | "--note" | "--plan" | "--submission" | "--seconds"
            | "--priority" | "--tags" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(usage_error(&format!("{arg} needs a value")));
                };
                match arg {
                    "--project" => c.project = value.into(),
                    "--by" => value.clone_into(&mut c.by),
                    "--note" => value.clone_into(&mut c.note),
                    "--priority" => c.priority = Some(one_line(value)),
                    "--tags" => c.tags = Some(one_line(value)),
                    "--submission" => value.clone_into(&mut c.submission),
                    "--seconds" => match value.parse() {
                        Ok(seconds) => c.seconds = seconds,
                        Err(_) => return Err(usage_error("--seconds takes whole seconds")),
                    },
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
    for field in [
        &mut c.id,
        &mut c.answer,
        &mut c.note,
        &mut c.plan,
        &mut c.submission,
    ] {
        *field = one_line(field);
    }
    Ok(c)
}

fn status_of(answer: &str) -> Option<&'static str> {
    match answer {
        "approve" => Some("approved"),
        "reject" => Some("rejected"),
        "ignore" => Some("ignored"),
        "answer" => Some("answered"),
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
    if c.answer == "wait" {
        return wait(&c);
    }
    if c.answer == "label" {
        return label(&c);
    }
    let status = match asked(&c) {
        Ok(status) => status,
        Err(code) => return code,
    };
    let (site, ns, by) = match resolve(&c) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let Some(held) = site
        .path("lock")
        .and_then(|lock| PidLock::acquire(&lock, 10))
    else {
        return refuse("the lock is busy", "wait, then run ns decide again");
    };
    let Some(file) = find(&ns, &c.id) else {
        return refuse(
            &format!("no decision {}", c.id),
            &format!("open decisions:{}", open_ids(&ns)),
        );
    };
    let text = fs::read_to_string(&file).unwrap_or_default();
    if let Some(code) = settled(&text, &c) {
        return code;
    }
    let card = Card::of(&text);
    let late = card.is_some_and(|card| card.default_shipped(epoch_now()));
    let title = title_of(&text, &c.id);
    let link = match follow_up_link(&c, &site, &file, &title) {
        Ok(link) => link,
        Err(code) => return code,
    };
    let given = Given {
        status,
        by: &by,
        note: &c.note,
        link: &link,
        submission: &c.submission,
        late,
    };
    if answer(&file, &given).is_err() {
        return refuse(
            &format!("decision {} was not updated", c.id),
            "check that .nightshift/ is writable, then run this again",
        );
    }
    drop(held);
    let pages_site = pages_site(site, &ns, &file);
    // An answer given in the app to a live card reaches the shift as the owner's message does.
    if card.is_some() && !c.submission.is_empty() {
        let message = ask::answer_message(&title, &c.id, status, &c.note, late);
        if let Err(e) = nightshift_infra::messages::append(
            &pages_site,
            nightshift_infra::messages::Author::Owner,
            &message,
        ) {
            eprintln!("decide: the answer is saved, but the shift was not sent it: {e}");
        }
    }
    if decision_pages::build(&pages_site).is_err() {
        return refuse(
            "the answer is saved, but the decision pages were not rewritten",
            "run ns pages",
        );
    }
    println!("ok answer {status} {} by {by}", c.id);
    0
}

/// The decision's title as people read it, or its id when its record has none.
fn title_of(text: &str, id: &str) -> String {
    Some(decision::shown_title(text))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| id.to_owned())
}

/// Set the decision's priority or its tags, answered or not; an empty value takes them off.
fn label(c: &Call) -> u8 {
    if c.priority.is_none() && c.tags.is_none() {
        return usage_error("label needs --priority or --tags");
    }
    let (site, ns, _) = match resolve(&Call {
        by: "label".to_owned(),
        project: c.project.clone(),
        id: c.id.clone(),
        ..Call::default()
    }) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let Some(held) = site
        .path("lock")
        .and_then(|lock| PidLock::acquire(&lock, 10))
    else {
        return refuse("the lock is busy", "wait, then run ns decide again");
    };
    let Some(file) = find(&ns, &c.id) else {
        return refuse(
            &format!("no decision {}", c.id),
            &format!("open decisions:{}", open_ids(&ns)),
        );
    };
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    for (field, catalog, said) in [
        (decision::PRIORITY, PRIORITIES, &c.priority),
        (decision::TAGS, TAGS, &c.tags),
    ] {
        let Some(said) = said else { continue };
        let keys = match keys_of(&site, catalog, said) {
            Ok(keys) => keys,
            Err(code) => return code,
        };
        if field == decision::PRIORITY && keys.len() > 1 {
            return usage_error("a decision has one priority");
        }
        let Some(set) = record::set(&text, field, &keys.join(", ")) else {
            return refuse(
                &format!("decision {} has no header to write", c.id),
                "open its file and check the lines between the first two ---",
            );
        };
        text = set;
    }
    if write::replace(&file, &text).is_err() {
        return refuse(
            &format!("decision {} was not updated", c.id),
            "check that .nightshift/ is writable, then run this again",
        );
    }
    drop(held);
    if decision_pages::build(&pages_site(site, &ns, &file)).is_err() {
        return refuse(
            "the labels are saved, but the decision pages were not rewritten",
            "run ns pages",
        );
    }
    println!("ok label {}", c.id);
    0
}

/// The keys `said` names in `catalog`, or the refusal that lists what it holds.
fn keys_of(site: &Site, catalog: &str, said: &str) -> Result<Vec<String>, u8> {
    let labels = Labels::of(Some(site), catalog);
    decision::tags_of(said)
        .iter()
        .map(|one| {
            labels.key_of(one).map(str::to_owned).ok_or_else(|| {
                refuse(
                    &format!("{one} is none of the {catalog}"),
                    &format!("use one of: {}", labels.offered().join(", ")),
                )
            })
        })
        .collect()
}

/// The link to the plan item a follow-up answer adds, or none for any other answer; a plan that
/// does not take the item is refused.
fn follow_up_link(c: &Call, site: &Site, file: &Path, title: &str) -> Result<String, u8> {
    if c.answer != "follow-up" {
        return Ok(String::new());
    }
    follow(site, file, title, &c.id, &c.plan).map_err(|()| {
        refuse(
            &format!("plan {} did not take the item", c.plan),
            "run ns plan-new --name and read the reason",
        )
    })
}

/// The site whose pages show the decision at `file`: its run's, or the project's for a decision
/// of the project inbox, which is not under a run and would name the wrong folder.
fn pages_site(site: Site, ns: &Path, file: &Path) -> Site {
    let run = file
        .strip_prefix(ns.join("runs"))
        .ok()
        .and_then(|r| r.components().next())
        .map(|r| r.as_os_str().to_string_lossy().into_owned());
    match run {
        Some(run) => site.for_run(&run),
        None => site,
    }
}

/// The status the call's answer gives a decision, or the usage error already printed.
fn asked(c: &Call) -> Result<&'static str, u8> {
    let Some(status) = status_of(&c.answer) else {
        return Err(usage_error(
            "the answer is approve, reject, answer, follow-up, ignore, wait or label",
        ));
    };
    if c.answer == "answer" && c.note.trim().is_empty() {
        return Err(usage_error("answer needs --note"));
    }
    if c.submission.contains(char::is_whitespace) {
        return Err(usage_error("--submission takes an id with no spaces"));
    }
    if c.answer == "follow-up" && c.plan.trim().is_empty() {
        return Err(usage_error("follow-up needs --plan"));
    }
    Ok(status)
}

/// How a submission to a decision that already holds one ends: acknowledged again when it is the
/// one that answered, refused with who answered when it is another. `None` for a decision still
/// open, and for an answer that names no submission, which answers again as it always has.
fn settled(text: &str, c: &Call) -> Option<u8> {
    if c.submission.is_empty() {
        return None;
    }
    let (was, who) = (record::get(text, "status"), record::get(text, "by"));
    if record::get(text, ask::SUBMISSION) == c.submission {
        // The same submission again, after a lost acknowledgement: it already took effect.
        println!("ok answer {was} {} by {who}", c.id);
        return Some(0);
    }
    if decision::State::of(&was).is_open() {
        return None;
    }
    println!("refuse answered {was} by {who}");
    println!("repair the decision already has an answer; open it to read it");
    Some(ANSWERED)
}

/// The site, its state folder and the name to put on the answer, or the refusal already printed.
fn resolve(c: &Call) -> Result<(Site, PathBuf, String), u8> {
    let Ok(workspace) = workspace_root(&c.project) else {
        return Err(refuse(
            &format!("workspace no workspace at {}", c.project.display()),
            "run Setup in the project first",
        ));
    };
    let ns = workspace.join(nightshift_domain::layout::STATE_FOLDER);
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
        nightshift_infra::git::user_name(&site)
    } else {
        c.by.clone()
    };
    let by = one_line(&by);
    if by.trim().is_empty() {
        return Err(refuse(
            "name no --by and no Git user name",
            "set the name to put on the answer with git config --global user.name \"Your Name\", or pass --by",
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
        let mut v: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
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
        });
        v.sort();
        v
    };
    let mut runs: Vec<PathBuf> = fs::read_dir(ns.join("runs"))
        .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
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

/// One answer as it is written into a decision file.
struct Given<'a> {
    status: &'a str,
    by: &'a str,
    note: &'a str,
    link: &'a str,
    /// The id of the submission that carries it; empty for an answer given at the command line.
    submission: &'a str,
    /// Whether it came after a live card's default shipped.
    late: bool,
}

fn answer(file: &Path, given: &Given<'_>) -> Result<(), ()> {
    let Given {
        status,
        by,
        note,
        link,
        ..
    } = *given;
    let mut text = fs::read_to_string(file).map_err(|_| ())?;
    let mut fields = vec![
        ("status", status.to_owned()),
        ("by", by.to_owned()),
        ("answered", local_now(Precision::Minute)),
    ];
    if !given.submission.is_empty() {
        fields.push((ask::SUBMISSION, given.submission.to_owned()));
    }
    if given.late {
        fields.push((ask::FOLLOW_UP, "after the default was applied".to_owned()));
    }
    for (key, value) in fields {
        text = record::set(&text, key, &value).ok_or(())?;
    }
    for part in ["\n## Answer\n\n", status, " by ", by, "\n"] {
        text.push_str(part);
    }
    if given.late {
        text.push_str("\nThis answer came after the default was applied: a follow-up.\n");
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
    let dir = |p: &Path| p.parent().map_or_default(|d| d.display().to_string());
    let href = relative(&dir(&plan_file), &file.display().to_string());
    let back = relative(&dir(file), &plan_file.display().to_string());
    if href.is_empty() || back.is_empty() {
        return Err(());
    }
    let pad = format!("\n- [ ] **{title}** <!-- id: {item} -->\n  - [{id}]({href})\n");
    write::replace(&plan_file, &plan::insert_items(&text, &pad)).map_err(|_| ())?;
    Ok(format!("[{name}]({back}#{item})"))
}

/// `ns decide <id> wait`: return once the decision has an answer, or after `--seconds`, saying
/// which. The answer, when there is one, is printed with its note.
fn wait(c: &Call) -> u8 {
    let (_site, ns, _) = match resolve(&Call {
        by: "wait".to_owned(),
        project: c.project.clone(),
        id: c.id.clone(),
        ..Call::default()
    }) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let Some(file) = find(&ns, &c.id) else {
        return refuse(
            &format!("no decision {}", c.id),
            &format!("open decisions:{}", open_ids(&ns)),
        );
    };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(c.seconds);
    loop {
        let text = fs::read_to_string(&file).unwrap_or_default();
        let status = record::get(&text, "status");
        if !decision::State::of(&status).is_open() {
            println!(
                "ok answer {status} {} by {}",
                c.id,
                record::get(&text, "by")
            );
            let body = record::body(&text);
            if let Some((_, said)) = body.rsplit_once("\n## Answer\n") {
                println!("{}", said.trim());
            }
            return 0;
        }
        if std::time::Instant::now() >= until {
            println!("ok waiting {}", c.id);
            return 0;
        }
        std::thread::sleep(WAIT_STEP);
    }
}
