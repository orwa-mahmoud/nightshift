//! `ns review`: comment on an item's receipt, answer a comment, accept the item or send it back.
//! Every change is one rewrite of the item's review record under the site lock; the receipt is
//! never touched. Sending an item back opens a linked revision as a new open item where the
//! person chose. Exit 0 done, 1 refused, 2 usage.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::attestation;
use crate::crew::reviews;
use crate::planning::drafts;
use crate::project::paths::relative;
use crate::project::person;
use crate::project::site::Site;
use crate::project::workspace::{check_writable, workspace_root};
use crate::record::ids;
use crate::shift::punch_file;
use crate::system::clock::{local_now, Precision};
use crate::system::lock::SHORT_WAIT;
use crate::system::write;
use nightshift_domain::attestation::{Role, REVIEW_ACCEPT, REVIEW_SEND_BACK};
use nightshift_domain::draft::Draft;
use nightshift_domain::fits;
use nightshift_domain::person::Actor;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::review::{self, Comment, Kind, Reply, Review, Verdict};
use nightshift_domain::{done_criteria, plan};

use super::review_findings;

use super::stop::{refuse, tell, usage, Exits, Stop};

const EXITS: Exits = Exits {
    usage: 2,
    refused: 1,
};
const USAGE: &str = include_str!("../../usage/review.txt");
/// What can be done with an item's review.
const ACTIONS: [&str; 8] = [
    "comment",
    "reply",
    "accept",
    "send-back",
    "show",
    review_findings::FINDING,
    review_findings::FINISH,
    review_findings::SET_ASIDE,
];

#[derive(Default)]
struct Args {
    action: String,
    project: Option<PathBuf>,
    run: String,
    item: String,
    kind: String,
    on: String,
    text: String,
    by: String,
    comment: String,
    commit: String,
    reason: String,
    to: String,
    plan: String,
    place: Option<usize>,
}

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "-h" | "--help") {
            print!("{USAGE}");
            return Err(usage(""));
        }
        if !arg.starts_with("--") {
            if !a.action.is_empty() {
                return Err(usage(format!("unknown argument: {arg}")));
            }
            arg.clone_into(&mut a.action);
            i += 1;
            continue;
        }
        let value = args
            .get(i + 1)
            .cloned()
            .ok_or_else(|| usage(format!("{arg} needs a value")))?;
        match arg {
            "--project" => a.project = Some(value.into()),
            "--shift" => a.run = value,
            "--item" => a.item = value,
            "--kind" => a.kind = value,
            "--on" => a.on = value,
            "--text" => a.text = value,
            "--by" => a.by = value,
            "--comment" => a.comment = value,
            "--commit" => a.commit = value,
            "--reason" => a.reason = value,
            "--to" => a.to = value,
            "--plan" => a.plan = value,
            "--place" => {
                a.place = Some(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|p| *p > 0)
                        .ok_or_else(|| usage("--place counts from 1"))?,
                );
            }
            other => return Err(usage(format!("unknown argument: {other}"))),
        }
        i += 2;
    }
    if a.run.is_empty() || a.item.is_empty() {
        return Err(usage("--shift and --item are required"));
    }
    Ok(a)
}

/// The item a review is about: its shift's site, its label, and where its record is.
struct Item {
    site: Site,
    label: String,
    state: ItemState,
    punch: String,
    receipt: PathBuf,
    record: PathBuf,
}

fn item(a: &Args) -> Result<Item, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(what, repair)
    })?;
    let site = Site::choose(&workspace, Some(a.run.clone())).map_err(|e| {
        refuse(
            format!("shift {e}"),
            "name a shift of this project with --shift",
        )
    })?;
    let run = site.selected_shift().unwrap_or_default();
    let punch = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .ok_or_else(|| {
            refuse(
                format!("shift {run} has no punch list"),
                "name a shift of this project with --shift",
            )
        })?;
    let found = punch::items(&punch)
        .into_iter()
        .find(|i| i.id == a.item)
        .ok_or_else(|| {
            refuse(
                format!("item {}", punch::no_item(&punch, &a.item)),
                "name the item by the id on its line",
            )
        })?;
    let base = crate::receipt::receipts::base(&site, &found.label, Some(&found.id));
    Ok(Item {
        receipt: crate::receipt::receipts::dir(&site).join(format!("{base}.md")),
        record: reviews::file(&site, &base),
        label: found.label,
        state: found.state,
        punch,
        site,
    })
}

fn who(a: &Args, site: &Site) -> Result<Actor, Stop> {
    person::acting(site, a.by.trim()).map_err(|n| refuse(n.what(), n.repair()))
}

/// `text` with `add` placed before its `place`-th top-level item (counted from 1) after the line
/// `after`, or at the end of that part when it holds fewer.
fn placed(text: &str, after: impl Fn(&str) -> bool, add: &str, place: usize) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = lines.iter().position(|l| after(l.trim_end()))? + 1;
    let end = lines[start..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |n| start + n);
    let at = lines[start..end]
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("- ["))
        .nth(place - 1)
        .map_or_else(
            || {
                // After the last line of the part that holds anything.
                lines[start..end]
                    .iter()
                    .rposition(|l| !l.trim().is_empty())
                    .map_or(start, |n| start + n + 1)
            },
            |(n, _)| start + n,
        );
    let mut out: String = lines[..at].concat();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if at == start && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(add);
    out.push_str(&lines[at..].concat());
    Some(out)
}

fn is_items(line: &str) -> bool {
    line.strip_prefix("## Items")
        .is_some_and(|rest| rest.trim().is_empty())
}

/// Where a revision goes: the file, what to call the place, and the text with the item in it.
fn destination(a: &Args, it: &Item) -> Result<(PathBuf, String), Stop> {
    match a.to.as_str() {
        "" | "next" => {
            let file = Site::open(it.site.workspace(), None)
                .ok()
                .and_then(|s| s.path("drafting-table"))
                .ok_or_else(|| {
                    refuse(
                        "layout this workspace keeps no drafting table",
                        "send it to a plan with --to plan --plan NAME",
                    )
                })?;
            Ok((file, "the next shift".to_owned()))
        }
        "plan" => {
            if a.plan.trim().is_empty() {
                return Err(usage("--to plan needs --plan"));
            }
            super::note_new_plan(&it.site, &a.plan);
            let started =
                crate::planning::plans::start_named(&it.site, &a.plan).map_err(|why| {
                    refuse(
                        format!("plan {} cannot take the item: {why}", a.plan),
                        "run ns plan-new --name and read the reason",
                    )
                })?;
            Ok((started.file().to_path_buf(), format!("plan {}", a.plan)))
        }
        "now" => {
            let on = it.site.path("armed").is_some_and(|f| f.holds_file())
                && !it.site.path("ended").is_some_and(|f| f.holds_file());
            if !on {
                return Err(refuse(
                    format!("shift {} is not running", a.run),
                    "send it to the next shift (--to next) or to a plan",
                ));
            }
            let file = it
                .site
                .path("punch-list")
                .ok_or_else(|| usage("the shift has no punch list"))?;
            Ok((file, "the running shift".to_owned()))
        }
        other => Err(usage(format!("--to is next, plan or now, not {other}"))),
    }
}

/// The refusal of a comment nobody made, with the ones there are.
fn no_comment(said: &str, made: &[Comment]) -> Stop {
    let made = made.iter().map(|c| fits::titled(&c.id, &c.text));
    refuse(
        format!("comment {}", fits::COMMENT.refusal(said, made)),
        "name the comment by its id with --comment",
    )
}

/// The finished item a revision came from, linked from a file of the folder `from`.
fn origin(a: &Args, it: &Item, from: &Path) -> String {
    let link = relative(
        &from.display().to_string(),
        &it.receipt.display().to_string(),
    );
    format!("[item {} of shift {}]({link})", a.item, a.run)
}

/// Stage the revision of a finished item as a draft for a later shift.
fn draft(a: &Args, it: &Item, by: &Actor, folder: &Path) -> Result<(String, String), Stop> {
    let unwritten =
        |why: String| refuse(format!("draft {why}"), check_writable(it.site.workspace()));
    let criteria = done_criteria::of_label(&it.punch, &it.label);
    let origin = origin(a, it, folder);
    let entry = review::revision_item("", &it.label, &origin, by, &a.reason, &criteria);
    let draft = Draft::of_entry(entry.trim())
        .ok_or_else(|| refuse("item its title is empty", "name the item in the punch list"))?;
    let kept = drafts::add(
        &it.site,
        &Draft {
            from: origin,
            ..draft
        },
    )
    .map_err(unwritten)?;
    drafts::build_held(&it.site).map_err(unwritten)?;
    Ok((kept.draft.id, "the next shift".to_owned()))
}

/// The refusal of a change to `file`, which is there and cannot be read.
fn unreadable(file: &Path, e: &std::io::Error) -> Stop {
    let (what, repair) = super::unreadable(file, e);
    refuse(what, repair)
}

/// Open the revision of a finished item where the person chose, and return its id and place.
fn revise(a: &Args, it: &Item, by: &Actor) -> Result<(String, String), Stop> {
    if matches!(a.to.as_str(), "" | "next") {
        if let Some(folder) = drafts::folder(&it.site) {
            return draft(a, it, by, &folder);
        }
    }
    let (file, place_name) = destination(a, it)?;
    let into_list = matches!(a.to.as_str(), "plan" | "now");
    let text = if into_list {
        punch_file::read(&file)
    } else {
        write::text_to_change(&file)
    }
    .map_err(|e| unreadable(&file, &e))?;
    let taken = punch::item_ids(&text);
    let id = ids::fresh(&it.site, &taken)
        .ok_or_else(|| refuse("id no free item id", "run this again"))?;
    let origin = origin(a, it, file.parent().unwrap_or(&file));
    let criteria = done_criteria::of_label(&it.punch, &it.label);
    let add = review::revision_item(&id, &it.label, &origin, by, &a.reason, &criteria);
    let next = match a.to.as_str() {
        "plan" => match a.place {
            Some(place) => placed(&text, is_items, &add, place),
            None => Some(plan::insert_items(&text, &add)),
        },
        "now" => {
            // Before the first item still open, so the shift takes it next.
            let open_before = punch::items(&text)
                .iter()
                .enumerate()
                .position(|(nth, i)| punch::item_is_open_work(&text, nth, i))
                .map_or(usize::MAX, |n| n + 1);
            placed(&text, is_items, &add, open_before)
        }
        _ => {
            let table = if text.is_empty() {
                "# Drafting Table\n\n---\n".to_owned()
            } else {
                text.clone()
            };
            placed(&table, |l| l == "---", &add, 1)
                .or_else(|| Some(format!("{table}\n---\n\n{add}")))
        }
    }
    .ok_or_else(|| {
        refuse(
            format!("file {} has no place for an item", file.display()),
            "send it to another plan",
        )
    })?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            refuse(
                format!("folder {} was not made: {e}", parent.display()),
                check_writable(it.site.workspace()),
            )
        })?;
    }
    if into_list {
        punch_file::change(&file, &text, &next)
    } else {
        write::replace(&file, &next)
    }
    .map_err(|e| {
        refuse(
            format!("file {} was not written: {e}", file.display()),
            check_writable(it.site.workspace()),
        )
    })?;
    Ok((id, place_name))
}

/// The signature an accepted or sent-back item asks for, begun before anything is written.
fn signed(
    a: &Args,
    it: &Item,
) -> Result<Option<(attestation::Did, attestation::ActionRequest)>, Stop> {
    Ok(match a.action.as_str() {
        "accept" | "send-back" => {
            let (action, outcome, role) = if a.action == "accept" {
                (REVIEW_ACCEPT, "accepted", Role::Approved)
            } else {
                (REVIEW_SEND_BACK, "sent back", Role::Executed)
            };
            let req = attestation::request(action, &format!("item:{}", a.item), outcome, role);
            let did = attestation::did_of_call(&it.site, &req, false);
            attestation::before_verb(&it.site, &did, action).map_err(|why| {
                refuse(
                    why,
                    "click it in the app, confirm it in a terminal, or answer yes in the chat",
                )
            })?;
            Some((did, req))
        }
        _ => None,
    })
}

/// Write what the command asks for into `record`, and say what was done.
fn write_down(a: &Args, it: &Item, record: &mut Review, now: String) -> Result<String, Stop> {
    Ok(match a.action.as_str() {
        "comment" => {
            let kind =
                Kind::parse(&a.kind).ok_or_else(|| usage("--kind is note, question or request"))?;
            if a.text.trim().is_empty() {
                return Err(usage("--text is required"));
            }
            let taken: Vec<String> = record.comments.iter().map(|c| c.id.clone()).collect();
            let id = ids::fresh(&it.site, &taken)
                .ok_or_else(|| refuse("id no free comment id", "run this again"))?;
            record.comments.push(Comment {
                id: id.clone(),
                kind,
                by: who(a, &it.site)?,
                at: now,
                on: a.on.clone(),
                text: a.text.clone(),
                replies: Vec::new(),
            });
            format!("ok comment {id} {}\n", kind.word())
        }
        "reply" => {
            if a.text.trim().is_empty() {
                return Err(usage("--text is required"));
            }
            let answered = record
                .comments
                .iter()
                .position(|c| c.id == a.comment)
                .ok_or_else(|| no_comment(&a.comment, &record.comments))?;
            record.comments[answered].replies.push(Reply {
                at: now,
                commit: a.commit.clone(),
                text: a.text.clone(),
            });
            format!("ok reply {}\n", a.comment)
        }
        "accept" => {
            record.verdicts.push(Verdict::Accepted {
                by: who(a, &it.site)?,
                at: now,
            });
            format!("ok accepted {}\n", a.item)
        }
        "send-back" => {
            let by = who(a, &it.site)?;
            let (revision, to) = revise(a, it, &by)?;
            record.verdicts.push(Verdict::SentBack {
                by,
                at: now,
                reason: a.reason.clone(),
                to: to.clone(),
                revision: revision.clone(),
            });
            format!("ok sent-back {} {revision} {to}\n", a.item)
        }
        "" => return Err(usage(format!("name what to do: {}", ACTIONS.join(", ")))),
        other => return Err(usage(super::no_action(other, &ACTIONS))),
    })
}

fn work(a: &Args) -> Result<String, Stop> {
    let it = item(a)?;
    if a.action == "show" {
        let record = reviews::load(&it.record);
        return Ok(review::render(&it.label, &record));
    }
    let lock = it
        .site
        .hold(SHORT_WAIT)
        .ok_or_else(|| refuse("lock the lock is busy", "wait, then run ns review again"))?;
    let mut record = reviews::read(&it.record).map_err(|e| unreadable(&it.record, &e))?;
    let now = local_now(Precision::Minute);
    if matches!(a.action.as_str(), "accept" | "send-back") && it.state != ItemState::Ticked {
        return Err(refuse(
            format!("item {} is not finished", a.item),
            "accept or send back an item once its box is ticked",
        ));
    }
    if a.action == "send-back" && a.reason.trim().is_empty() {
        return Err(usage("send-back needs --reason"));
    }
    let pending = signed(a, &it)?;
    let mut said = write_down(a, &it, &mut record, now)?;
    reviews::save(&it.record, &it.label, &record).map_err(|e| {
        refuse(
            format!("record {} was not written: {e}", it.record.display()),
            check_writable(it.site.workspace()),
        )
    })?;
    drop(lock);
    if let Some((did, req)) = pending {
        match attestation::after_verb(&it.site, did.clone(), req.clone()) {
            Ok(done) => attestation::tell(&done),
            Err(why) => {
                return Err(refuse(
                    why,
                    "the review is saved; sign it with your own key, then run ns verify",
                ))
            }
        }
        let act = format!("the work of “{}” is {}", it.label, req.outcome);
        if let Some(line) = attestation::ask_after(&it.site, &did, &req, &act) {
            said.push_str(&line);
            said.push('\n');
        }
    }
    Ok(said)
}

/// `ns review`.
pub fn run(args: &[String]) -> u8 {
    if review_findings::is_one(args) {
        return review_findings::run(args);
    }
    match parse(args).and_then(|a| work(&a)) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(stop) => tell(&stop, "review", &EXITS),
    }
}
