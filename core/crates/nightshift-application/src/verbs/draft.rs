//! `ns draft`: the drafts and ideas staged for a later shift, one file each. Every change holds the
//! site lock and rebuilds the drafting table. Exit 0 done, 1 refused, 2 usage.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::tags_of;
use nightshift_domain::draft::{Draft, Kind, State};
use nightshift_domain::item_closing::Closing;
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::drafts::{self, Kept};
use nightshift_infra::filed_drafts;
use nightshift_infra::labels::{self, PRIORITIES, TAGS};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/draft.txt");

/// What can be done with drafts.
const ACTIONS: [&str; 9] = [
    "list",
    "show",
    "new",
    "set",
    "plan",
    "drop",
    Closing::AlreadyDone.key(),
    Closing::NotNeeded.key(),
    "reopen",
];

/// The repair of an id no draft has.
const BY_ID: &str = "give a draft's id, as the list of drafts shows it";

/// Why a call ended early: its usage, or a refusal with its repair.
enum Stop {
    Usage(String),
    Refused { what: String, repair: String },
}

fn usage<T>(why: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Usage(why.into()))
}

fn refuse(what: impl Into<String>, repair: impl Into<String>) -> Stop {
    Stop::Refused {
        what: what.into(),
        repair: repair.into(),
    }
}

/// A file that could not be written, or a lock that is held.
fn unwritten(site: &Site, why: String) -> Stop {
    refuse(why, super::write_again(site))
}

#[derive(Default)]
struct Args {
    action: String,
    id: String,
    project: Option<PathBuf>,
    title: Option<String>,
    kind: Option<String>,
    body: Option<String>,
    text: Option<String>,
    from: Option<String>,
    after: Option<String>,
    priority: Option<String>,
    tags: Option<String>,
    plan: String,
    reason: String,
    punch_list: bool,
    all: bool,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let word = args[i].as_str();
        match word {
            "--all" => a.all = true,
            "--json" => a.json = true,
            "--punch-list" => a.punch_list = true,
            w if !w.starts_with("--") && a.action.is_empty() => w.clone_into(&mut a.action),
            w if !w.starts_with("--") && a.id.is_empty() => w.clone_into(&mut a.id),
            w if !w.starts_with("--") => return usage(format!("unknown argument: {w}")),
            _ => {
                let Some(value) = args.get(i + 1) else {
                    return usage(format!("{word} needs a value"));
                };
                // Every field but the body is one line of its record.
                let line = value.replace(['\r', '\n'], " ").trim().to_owned();
                match word {
                    "--project" => a.project = Some(value.into()),
                    "--title" => a.title = Some(line),
                    "--kind" => a.kind = Some(line),
                    "--body" => a.body = Some(value.clone()),
                    "--text" => a.text = Some(value.clone()),
                    "--from" => a.from = Some(line),
                    "--after" => a.after = Some(line),
                    "--priority" => a.priority = Some(line),
                    "--tags" => a.tags = Some(line),
                    "--plan" => a.plan = line,
                    "--reason" => a.reason = line,
                    other => return usage(format!("unknown argument: {other}")),
                }
                i += 1;
            }
        }
        i += 1;
    }
    Ok(a)
}

fn site_of(a: &Args) -> Result<Site, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(what, repair)
    })?;
    let site = Site::open(&workspace, super::named_shift())
        .ok()
        .filter(|s| s.state().root().is_dir());
    let site = site.ok_or_else(|| {
        refuse(
            format!("no workspace at {}", project.display()),
            "run Setup in the project first",
        )
    })?;
    if drafts::folder(&site).is_none() {
        return Err(refuse(
            "this workspace keeps its drafts in the drafting table",
            "ns migrate-state --apply moves it to a layout with draft files",
        ));
    }
    Ok(site)
}

/// The body `--body` names: a file's text, or standard input for `-`.
fn body_of(from: &str) -> Result<String, Stop> {
    let mut text = String::new();
    let read = if from == "-" {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(from).map(|t| text = t)
    };
    read.map_err(|e| refuse(format!("{from} was not read: {e}"), "name a readable file"))?;
    Ok(text)
}

/// A body as its file holds it: plain line ends, and no blank lines around it.
fn tidy(text: &str) -> String {
    text.replace("\r\n", "\n").trim_matches('\n').to_owned()
}

/// The keys `said` names in `catalog`; one the draft has already stays.
fn keys(site: &Site, catalog: &str, said: &str, carried: &[String]) -> Result<Vec<String>, Stop> {
    labels::named(site, catalog, said, carried).map_err(|(what, repair)| refuse(what, repair))
}

/// Put the fields the call names into `draft`.
fn fill(site: &Site, a: &Args, draft: &mut Draft) -> Result<(), Stop> {
    if let Some(title) = &a.title {
        if title.is_empty() {
            return usage("--title needs words");
        }
        draft.title = drafts::told(site, title);
    }
    if let Some(kind) = &a.kind {
        draft.kind = Kind::parse(kind)
            .ok_or_else(|| Stop::Usage(format!("--kind is draft or idea, not {kind}")))?;
    }
    if a.body.is_some() && a.text.is_some() {
        return usage("pass --body or --text, not both");
    }
    if let Some(from) = &a.body {
        draft.body = drafts::told(site, &tidy(&body_of(from)?));
    }
    if let Some(text) = &a.text {
        draft.body = drafts::told(site, &tidy(text));
    }
    if let Some(from) = &a.from {
        from.clone_into(&mut draft.from);
    }
    if let Some(priority) = &a.priority {
        let named = keys(
            site,
            PRIORITIES,
            priority,
            std::slice::from_ref(&draft.priority),
        )?;
        if named.len() > 1 {
            return usage("a draft has one priority");
        }
        draft.priority = named.concat();
    }
    if let Some(tags) = &a.tags {
        draft.tags = keys(site, TAGS, tags, &draft.tags)?;
    }
    if let Some(after) = &a.after {
        let after = tags_of(after);
        drafts::check_after(site, &draft.id, &after).map_err(|why| refuse(why, BY_ID))?;
        draft.after = after;
    }
    Ok(())
}

fn found(site: &Site, id: &str) -> Result<Kept, Stop> {
    if id.is_empty() {
        return usage("an id is required");
    }
    drafts::named(site, id).map_err(|why| refuse(why, BY_ID))
}

fn line(kept: &Kept) -> String {
    let d = &kept.draft;
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        d.id,
        d.kind.word(),
        d.priority,
        d.state.word(),
        d.title,
        d.after.join(",")
    )
}

fn json(site: &Site, kept: &Kept) -> serde_json::Value {
    let d = &kept.draft;
    let from_workspace = |path: &Path| {
        let path = path.strip_prefix(site.workspace()).unwrap_or(path);
        path.to_string_lossy().replace('\\', "/")
    };
    let origin = filed_drafts::origin(site, kept).unwrap_or_else(|why| {
        eprintln!(
            "draft: the shift draft {} came from is unknown: {why}",
            d.id
        );
        None
    });
    serde_json::json!({
        "id": d.id, "kind": d.kind.word(), "state": d.state.word(), "title": d.title,
        "body": d.body, "priority": d.priority, "tags": d.tags, "after": d.after,
        "from": d.from, "created": d.created, "plan": d.plan, "closed": d.closed,
        "path": from_workspace(&kept.file),
        "archivedShift": origin.map(|o| from_workspace(&o.shift)),
    })
}

fn list(site: &Site, a: &Args) -> String {
    let mut listed = drafts::open(site);
    if a.all {
        listed.extend(
            drafts::all(site)
                .into_iter()
                .filter(|k| k.draft.state != State::Open),
        );
    }
    if a.json {
        let all: Vec<_> = listed.iter().map(|k| json(site, k)).collect();
        return format!("{}\n", serde_json::Value::Array(all));
    }
    listed.iter().map(|k| line(k) + "\n").collect()
}

/// One change, made while the site lock is held; the lines it says.
fn change(site: &Site, a: &Args) -> Result<String, Stop> {
    match a.action.as_str() {
        "new" => new(site, a),
        "set" => {
            let mut kept = found(site, &a.id)?;
            fill(site, a, &mut kept.draft)?;
            drafts::save(&kept).map_err(|why| unwritten(site, why))?;
            Ok(format!("ok set {}\n", a.id))
        }
        "plan" => plan(site, a),
        "drop" | "reopen" => settle(site, a),
        "" => usage(format!("name what to do: {}", ACTIONS.join(", "))),
        other => match Closing::of(other) {
            Some(closing) => close(site, a, closing),
            None => usage(super::no_action(other, &ACTIONS)),
        },
    }
}

fn new(site: &Site, a: &Args) -> Result<String, Stop> {
    if !a.id.is_empty() {
        return usage(format!("unknown argument: {}", a.id));
    }
    if a.title.is_none() {
        return usage("new needs --title");
    }
    let mut draft = Draft::default();
    fill(site, a, &mut draft)?;
    let kept = drafts::add(site, &draft).map_err(|why| unwritten(site, why))?;
    let path = kept
        .file
        .strip_prefix(site.workspace())
        .unwrap_or(&kept.file);
    Ok(format!("ok new {} {}\n", kept.draft.id, path.display()))
}

/// Puts the named drafts into a plan or the punch list in hand, in the order they are named; none
/// of them when one is in a plan already.
fn plan(site: &Site, a: &Args) -> Result<String, Stop> {
    if a.plan.is_empty() != a.punch_list {
        return usage("plan needs --plan NAME, or --punch-list");
    }
    let ids = tags_of(&a.id);
    if ids.is_empty() {
        return usage("an id is required");
    }
    let mut all = ids
        .iter()
        .map(|id| found(site, id))
        .collect::<Result<Vec<Kept>, Stop>>()?;
    if let Some(Kept { draft, .. }) = all.iter().find(|k| k.draft.state == State::Planned) {
        return Err(refuse(
            format!("{} is in {} already", draft.id, draft.plan),
            format!(
                "open that plan, or take the item out of it and run ns draft reopen {}",
                draft.id
            ),
        ));
    }
    if !a.punch_list {
        super::note_new_plan(site, &a.plan);
    }
    let mut said = String::new();
    for kept in &mut all {
        let (item, file) = if a.punch_list {
            punch_list(site, kept)?
        } else {
            drafts::plan_it(site, kept, &a.plan)
                .map_err(|why| refuse(why, "run ns plan-new --name and read the reason"))?
        };
        let _ = writeln!(said, "ok plan {} {item} {}", kept.draft.id, file.display());
    }
    Ok(said)
}

/// Drops a draft, with the reason when one is given, or puts it back among the ones that wait. One
/// whose item a plan still holds stays there, so the same work is never on both lists.
fn settle(site: &Site, a: &Args) -> Result<String, Stop> {
    let mut kept = found(site, &a.id)?;
    if a.action == "drop" {
        kept.draft.state = State::Dropped;
        kept.draft.closed = drafts::closed_at(&local_now(Precision::Minute), &a.reason);
    } else {
        in_no_plan(site, &kept, "put the draft back")?;
        kept.draft.state = State::Open;
        kept.draft.closed.clear();
        kept.draft.plan.clear();
    }
    drafts::save(&kept).map_err(|why| unwritten(site, why))?;
    Ok(format!("ok {} {}\n", a.action, a.id))
}

/// Refuse a draft whose item a plan still holds: `then` is what can be done once it is taken out.
fn in_no_plan(site: &Site, kept: &Kept, then: &str) -> Result<(), Stop> {
    match drafts::held_by(kept).map_err(|why| unwritten(site, why))? {
        None => Ok(()),
        Some(plan) => Err(refuse(
            format!("draft {} is still an item of {plan}", kept.draft.id),
            format!("take the item out of {plan} first, then {then}"),
        )),
    }
}

/// Closes a draft on the archived shift whose unfinished item it was, and moves it there.
fn close(site: &Site, a: &Args, closing: Closing) -> Result<String, Stop> {
    let kept = found(site, &a.id)?;
    let origin = filed_drafts::origin(site, &kept)
        .map_err(|why| unwritten(site, why))?
        .ok_or_else(|| {
            refuse(
                format!("draft {} came from no archived shift", a.id),
                format!(
                    "ns draft drop {} takes it off the list and keeps its file",
                    a.id
                ),
            )
        })?;
    in_no_plan(site, &kept, "close the draft")?;
    let file = filed_drafts::close(site, &kept, &origin, closing, &a.reason)
        .map_err(|why| unwritten(site, why))?;
    let path = file.strip_prefix(site.workspace()).unwrap_or(&file);
    Ok(format!("ok {} {} {}\n", a.action, a.id, path.display()))
}

/// Put a draft into the punch list of the shift in hand.
fn punch_list(site: &Site, kept: &mut Kept) -> Result<(String, PathBuf), Stop> {
    let file = site
        .path("punch-list")
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            refuse(
                "no shift in hand holds a punch list",
                "name a plan with --plan instead",
            )
        })?;
    let name = site
        .selected_shift()
        .map_or_else(|| "the punch list".to_owned(), |run| format!("shift {run}"));
    let id = drafts::put_in(site, kept, &file, &name).map_err(|why| unwritten(site, why))?;
    Ok((id, file))
}

fn work(args: &[String]) -> Result<String, Stop> {
    let a = parse(args)?;
    if matches!(a.action.as_str(), "list" | "show") {
        let site = site_of(&a)?;
        drafts::settle(&site).map_err(|why| unwritten(&site, why))?;
        if a.action == "list" {
            return Ok(list(&site, &a));
        }
        let kept = found(&site, &a.id)?;
        return Ok(if a.json {
            format!("{}\n", json(&site, &kept))
        } else {
            kept.draft.text()
        });
    }
    let site = site_of(&a)?;
    let _held = drafts::hold(&site).map_err(|why| unwritten(&site, why))?;
    // What a person typed in the table is written first, so a change never goes before it.
    drafts::build_held(&site).map_err(|why| unwritten(&site, why))?;
    let said = change(&site, &a)?;
    drafts::build_held(&site).map_err(|why| {
        refuse(
            format!("the draft is saved, but the drafting table was not rebuilt: {why}"),
            "run ns pages",
        )
    })?;
    Ok(said)
}

/// `ns draft`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
        return 2;
    }
    match work(args) {
        Ok(said) => {
            print!("{said}");
            0
        }
        Err(Stop::Usage(why)) => {
            eprintln!("draft: {why}");
            2
        }
        Err(Stop::Refused { what, repair }) => {
            super::refuse(&format!("draft {what}"), Some(&repair))
        }
    }
}
