//! `ns plan-item`: move or copy one item from one plan into another, keep it as a draft, or write
//! an item's parts.
//!
//! Move: `--project DIR <id> --from PLAN --to PLAN [--copy]`. The item is its box line and the
//! lines under it, inserted at the end of the target plan's `## Items` section; a target that
//! does not exist is started as plan-new starts one. A copy leaves the source untouched and
//! gives the new item a fresh id. A move writes the target first and the source second, both
//! under the site lock, so a failure leaves the item in the source. A ticked item stays in its
//! plan. `--from` may name a shift that runs or is paused; `--to` still refuses one.
//! `--draft` keeps the item as a draft and takes it off the source. A move or a draft from a
//! shift that runs or is paused is refused while someone works the item.
//!
//! Write: `--project DIR --plan PLAN` with `--add --title TITLE`, or with `<id>` to change one.
//! The parts are those of a plan edit. `--plan` may name a shift that runs or is paused.
//! Prints `moved <id> <path>`, `copied <id> <new-id> <path>`, `added <id>` or `changed <id>`.
//! Exit 0 done, 1 usage, resolve or write, 2 refused.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::planning::plans::{find, no_plan, start, taking, was, Source};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::shift::list_history;
use crate::system::lock::SHORT_WAIT;
use nightshift_domain::agent_line;
use nightshift_domain::carry;
use nightshift_domain::draft::Draft;
use nightshift_domain::list_note::WentTo;
use nightshift_domain::naming::{same_title, slug};
use nightshift_domain::plan::{insert_items, split_items, Split};
use nightshift_domain::punch::{item_ids, no_item, shift_name, ItemState};
use serde_json::{json, Map, Value};

use crate::app::plans::PlansError;

const USAGE: &str = include_str!("../../usage/plan-item.txt");

/// A refusal: its exit status, what failed, and what to do.
struct Die(u8, String, Option<String>);

fn die(code: u8, message: impl Into<String>) -> Die {
    Die(code, message.into(), None)
}

fn hint(code: u8, message: impl Into<String>, what: impl Into<String>) -> Die {
    Die(code, message.into(), Some(what.into()))
}

#[derive(Default)]
struct Args {
    project: String,
    id: String,
    from: String,
    to: String,
    copy: bool,
    draft: bool,
    take_off: bool,
}

fn parse(args: &[String]) -> Result<Args, Die> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--from" | "--to" => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| die(1, format!("{arg} needs a value")))?;
                match arg {
                    "--project" => a.project = value,
                    "--from" => a.from = value,
                    _ => a.to = value,
                }
                i += 2;
                continue;
            }
            "--copy" => a.copy = true,
            "--draft" => a.draft = true,
            "--take-off" => a.take_off = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(Die(1, String::new(), None));
            }
            _ if arg.starts_with('-') => return Err(die(1, format!("unknown argument: {arg}"))),
            _ if !a.id.is_empty() => return Err(die(1, format!("unknown argument: {arg}"))),
            _ => arg.clone_into(&mut a.id),
        }
        i += 1;
    }
    checked(a)
}

/// `a` when it names an item, where it is and where it goes, and nothing that does not fit together.
fn checked(mut a: Args) -> Result<Args, Die> {
    for (value, flag) in [
        (&a.project, "--project"),
        (&a.id, "an item id"),
        (&a.from, "--from"),
    ] {
        if value.is_empty() {
            return Err(die(1, format!("{flag} is required")));
        }
    }
    if a.draft {
        if a.copy {
            return Err(die(1, "--draft keeps the item; it does not copy it"));
        }
        if !a.to.is_empty() {
            return Err(die(1, "--draft takes no --to"));
        }
    } else if a.to.is_empty() {
        return Err(die(1, "--to is required"));
    }
    let clean = |s: &str| s.replace(['\r', '\n'], "");
    a.id = clean(&a.id);
    a.from = clean(&a.from);
    a.to = clean(&a.to);
    if a.id.is_empty()
        || !a
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err(die(1, "the id is letters and digits"));
    }
    Ok(a)
}

/// `ns plan-item`.
pub fn run(args: &[String]) -> u8 {
    let done = if writes_item(args) {
        parse_write(args).and_then(|a| write_item(&a))
    } else {
        parse(args).and_then(|a| move_item(&a))
    };
    match done {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(Die(code, message, what)) => {
            if !message.is_empty() {
                eprintln!("refuse plan-item {message}");
            }
            if let Some(what) = what {
                eprintln!("plan-item: {what}");
            }
            code
        }
    }
}

/// Whether the arguments write an item's parts, rather than move or copy it.
fn writes_item(args: &[String]) -> bool {
    args.iter().any(|a| a == "--plan" || a == "--add")
        && !args.iter().any(|a| {
            a == "--from" || a == "--to" || a == "--copy" || a == "--draft" || a == "--take-off"
        })
}

/// The parts a write can name, each a flag with a value.
const PART_FLAGS: [&str; 11] = [
    "--title",
    "--what",
    "--verify",
    "--evidence",
    "--shows",
    "--commit",
    "--touches",
    "--budget",
    "--limits",
    "--receipt",
    "--priority",
];

struct WriteArgs {
    project: String,
    plan: String,
    id: String,
    add: bool,
    place: Option<u64>,
    parts: Map<String, Value>,
}

fn parse_write(args: &[String]) -> Result<WriteArgs, Die> {
    let mut a = WriteArgs {
        project: String::new(),
        plan: String::new(),
        id: String::new(),
        add: false,
        place: None,
        parts: Map::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--plan" | "--place" => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| die(1, format!("{arg} needs a value")))?;
                match arg {
                    "--project" => a.project = value,
                    "--plan" => a.plan = value,
                    _ => {
                        a.place = Some(
                            value
                                .parse()
                                .ok()
                                .filter(|n| *n > 0)
                                .ok_or_else(|| die(1, "--place is a place from 1"))?,
                        );
                    }
                }
                i += 2;
                continue;
            }
            "--add" => a.add = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(Die(1, String::new(), None));
            }
            flag if PART_FLAGS.contains(&flag) => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| die(1, format!("{flag} needs a value")))?;
                let key = flag.trim_start_matches('-');
                a.parts.insert(key.to_owned(), part_value(key, &value)?);
                i += 2;
                continue;
            }
            _ if arg.starts_with('-') => return Err(die(1, format!("unknown argument: {arg}"))),
            _ if !a.id.is_empty() => return Err(die(1, format!("unknown argument: {arg}"))),
            _ => arg.clone_into(&mut a.id),
        }
        i += 1;
    }
    if a.project.is_empty() {
        return Err(die(1, "--project is required"));
    }
    if a.plan.is_empty() {
        return Err(die(1, "--plan is required"));
    }
    if a.add {
        if a.parts
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|t| t.trim().is_empty())
        {
            return Err(die(1, "--title is required"));
        }
    } else if a.id.is_empty() {
        return Err(die(1, "an item id is required"));
    }
    Ok(a)
}

/// One part as the plan edit takes it: JSON for `shows` and `limits`, `none` to take those off,
/// and the words themselves for every other part.
fn part_value(key: &str, value: &str) -> Result<Value, Die> {
    if key == "shows" || key == "limits" {
        if value.is_empty() || value == "none" {
            return Ok(Value::Null);
        }
        return serde_json::from_str(value).map_err(|_| die(1, format!("--{key} is JSON")));
    }
    Ok(Value::String(value.to_owned()))
}

fn write_item(a: &WriteArgs) -> Result<String, Die> {
    let workspace = workspace_root(Path::new(&a.project)).map_err(|e| die(1, e.to_string()))?;
    let site = Site::open(&workspace, None)
        .map(|site| site.of_project())
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    let mut body = a.parts.clone();
    if a.add {
        body.insert("op".into(), json!("add"));
        if let Some(place) = a.place {
            body.insert("place".into(), json!(place));
        }
    } else {
        body.insert("op".into(), json!("change"));
        body.insert("item".into(), json!(a.id));
    }
    if let Some(plan) = find(&site, &a.plan) {
        return written(
            crate::app::plan_edits::edit(&workspace, &plan.key, &Value::Object(body)),
            a,
        );
    }
    if let Some(shift) = started_run(&site, &a.plan) {
        let one = if shift == "workspace" {
            site.clone()
        } else {
            site.for_shift(&shift)
        };
        let who = list_history::who_writes(&one);
        return written(
            crate::app::shift_edits::edit(&workspace, &shift, &Value::Object(body), &who).map(
                |item| crate::app::plan_edits::Edited {
                    plan: nightshift_domain::plan_records::plan(&shift, "", None),
                    item,
                },
            ),
            a,
        );
    }
    if let Some(ended) = ended_run(&site, &a.plan) {
        return Err(refuse_started(&a.plan, &ended));
    }
    Err(die(2, no_plan(&site, &a.plan)))
}

fn written(
    done: Result<crate::app::plan_edits::Edited, PlansError>,
    a: &WriteArgs,
) -> Result<String, Die> {
    match done {
        Ok(done) => {
            let id = done.item.unwrap_or_else(|| a.id.clone());
            Ok(if a.add {
                format!("added {id}")
            } else {
                format!("changed {id}")
            })
        }
        Err(PlansError::NotFound) => Err(die(2, "no such plan or item")),
        Err(PlansError::Invalid) => Err(die(1, "the parts cannot be written as given")),
        Err(PlansError::Refused(Some(why))) => Err(die(2, why)),
        Err(PlansError::Refused(None)) => Err(die(2, "the plan refused the change")),
        Err(PlansError::Changed(now)) => Err(die(2, format!("the item now says: {now}"))),
        Err(PlansError::NoCopy(_)) => Err(die(1, "no Nightshift copy can write the plan")),
        Err(PlansError::NotSaved(why) | PlansError::Unreadable(why)) => Err(die(1, why)),
        Err(PlansError::Answered(_)) => Err(die(1, "the plan could not be written")),
    }
}

/// The shift that has started and not ended, running or paused, which `name` is the folder or the
/// plan of; `None` when there is none.
pub(super) fn started_run(site: &Site, name: &str) -> Option<String> {
    named_run(site, name, false)
}

/// The ended shift `name` names, when it does.
fn ended_run(site: &Site, name: &str) -> Option<String> {
    named_run(site, name, true)
}

fn named_run(site: &Site, name: &str, ended: bool) -> Option<String> {
    let title = |s: &Site| {
        let over = s.path("ended").is_some_and(|e| is_plain_file(&e));
        if over != ended {
            return None;
        }
        s.path("punch-list")
            .filter(|p| is_plain_file(p))
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .map(|t| shift_name(&t))
    };
    if site.keeps_shifts() {
        return nightshift_domain::layout::shifts(site.state())
            .into_iter()
            .find(|r| {
                title(&site.for_shift(r))
                    .is_some_and(|t| *r == name || was(site, r, &t, name).is_some())
            });
    }
    title(site)
        .is_some_and(|t| same_title(&t, name) || slug(&t) == name)
        .then(|| "workspace".to_owned())
}

fn refuse_started(name: &str, shift: &str) -> Die {
    if shift == "workspace" {
        return hint(
            2,
            format!("{name} is the punch list of a shift that has started"),
            "stop the shift with ns stop-shift, then move the item onto a waiting plan",
        );
    }
    hint(
        2,
        format!("{name} is the punch list of the shift {shift}"),
        format!(
            "move the item with ns plan-item --from {shift}, or wait until that shift has ended"
        ),
    )
}

fn write(path: &Path, before: &str, text: &str, what: &str) -> Result<(), Die> {
    crate::shift::punch_file::change(path, before, text).map_err(|_| die(1, what.to_owned()))
}

/// The two plans an item moves between: the source, and the target when it is there already.
struct Plans {
    site: Site,
    src: PathBuf,
    dst: Option<PathBuf>,
    /// The started shift the source is, when it is one.
    src_shift: Option<String>,
}

impl Plans {
    /// A plan's file as a message names it.
    fn shown(&self, file: &Path) -> String {
        super::shown(&self.site, file)
    }
}

fn resolve(a: &Args) -> Result<Plans, Die> {
    let workspace = workspace_root(Path::new(&a.project)).map_err(|e| die(1, e.to_string()))?;
    let ns = records_folder(&workspace);
    if !ns.holds_folder() || ns.is_link() {
        return Err(die(
            1,
            format!("{} - run Setup first", no_records(&workspace)),
        ));
    }
    // A started shift is found among every shift, whichever one the caller names.
    let site = Site::open(&workspace, None)
        .map(|site| site.of_project())
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    let dir = crate::planning::plans::root(&site).ok_or_else(|| {
        die(2, "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply")
    })?;
    let plans = site.name("plans");
    if dir.is_link() || (dir.is_there() && !dir.holds_folder()) {
        return Err(die(2, format!("{plans} is not a folder")));
    }
    let (src, src_shift) = if let Some(from) = find(&site, &a.from) {
        (from.list(&site), None)
    } else if let Some(shift) = started_run(&site, &a.from) {
        let list = site
            .for_shift(&shift)
            .path("punch-list")
            .ok_or_else(|| die(2, no_plan(&site, &a.from)))?;
        (list, Some(shift))
    } else if let Some(ended) = ended_run(&site, &a.from) {
        return Err(refuse_started(&a.from, &ended));
    } else {
        return Err(die(2, no_plan(&site, &a.from)));
    };
    if a.draft {
        return Ok(Plans {
            src,
            dst: None,
            src_shift,
            site,
        });
    }
    let to = taking(&site, &a.to);
    if to.as_ref().is_some_and(|w| w.list(&site) == src) {
        return Err(hint(
            2,
            format!("the item is already in {}", a.from),
            "pass a different plan",
        ));
    }
    Ok(Plans {
        src,
        dst: to.map(|w| w.list(&site)),
        src_shift,
        site,
    })
}

/// The source plan's text and the item's block, refused for an item it does not hold, or a done
/// one.
fn source(p: &Plans, a: &Args) -> Result<(String, String), Die> {
    let shown = p.shown(&p.src);
    let text = crate::shift::punch_file::read(&p.src)
        .map_err(|_| die(1, format!("could not read {shown}")))?;
    let block = split_items(&text, Split::One(&a.id));
    if block.is_empty() {
        return Err(die(2, no_item(&text, &a.id)));
    }
    let first = block.lines().next().unwrap_or("").trim_end_matches('\r');
    let under: Vec<&str> = block.lines().skip(1).collect();
    if first.starts_with("- [x]")
        || first.starts_with("- [X]")
        || first.starts_with("- [-]")
        || nightshift_domain::item_closing::in_body(&under).is_some()
    {
        return Err(hint(
            2,
            format!("{} is done in {}", a.id, a.from),
            "a done item keeps its record; leave it where it is",
        ));
    }
    Ok((text, block))
}

/// The target plan's file and text, the plan started as plan-new starts one when it is not there.
fn target(p: &Plans, a: &Args) -> Result<(PathBuf, String), Die> {
    let file = if let Some(file) = &p.dst {
        file.clone()
    } else {
        if let Some(started) = started_run(&p.site, &a.to) {
            return Err(refuse_started(&a.to, &started));
        }
        super::note_new_plan(&p.site, &a.to);
        start(&p.site, &Source::Name(&a.to))
            .map_err(|(code, message)| Die(code, message, None))?
            .file()
            .to_path_buf()
    };
    let text = crate::shift::punch_file::read(&file)
        .map_err(|_| die(1, format!("could not read {}", p.shown(&file))))?;
    Ok((file, text))
}

fn move_item(a: &Args) -> Result<String, Die> {
    let p = resolve(a)?;
    off_the_shift(&p, a)?;
    let _held = p
        .site
        .hold(SHORT_WAIT)
        .ok_or_else(|| die(1, "the lock is busy"))?;
    held_still(&p, a)?;
    let tell = coordinator_held(&p, a)?;
    if a.draft {
        let done = keep_draft(&p, a)?;
        tell_taken(&p, a, tell);
        return Ok(done);
    }
    let (src_text, mut block) = source(&p, a)?;
    let (dst, dst_text) = target(&p, a)?;
    let (src_rel, dst_rel) = (p.shown(&p.src), p.shown(&dst));
    let there = split_items(&dst_text, Split::One(&a.id));
    if !a.copy && !there.is_empty() && there != block {
        return Err(hint(
            2,
            format!("{} already has item {}", dst_rel, a.id),
            "copy it with --copy so the new item gets its own id",
        ));
    }
    // A move that already reached the target and stopped before the source finishes the source.
    let skip = !a.copy && !there.is_empty();
    let mut new = String::new();
    if a.copy {
        let taken: Vec<String> = item_ids(&src_text)
            .into_iter()
            .chain(item_ids(&dst_text))
            .collect();
        new = crate::record::ids::fresh(&p.site, &taken)
            .ok_or_else(|| die(1, "could not give the copy an id"))?;
        block =
            renumber(&block, &a.id, &new).ok_or_else(|| die(1, "could not give the copy an id"))?;
    }
    if !skip {
        let next = insert_items(&dst_text, &format!("\n{block}"));
        if next.is_empty() {
            return Err(die(1, format!("could not write {dst_rel}")));
        }
        write(
            &dst,
            &dst_text,
            &next,
            &format!("could not write {dst_rel}"),
        )?;
    }
    if a.copy {
        return Ok(format!("copied {} {new} {}", a.id, dst_rel));
    }
    let both = || {
        hint(
            1,
            format!("could not update {}; {} is in both plans", src_rel, a.id),
            "run the move again",
        )
    };
    let rest = split_items(&src_text, Split::Without(&a.id));
    if rest.is_empty() {
        return Err(both());
    }
    crate::shift::punch_file::change(&p.src, &src_text, &rest).map_err(|_| both())?;
    let to = Some(shift_name(&dst_text))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| a.to.clone());
    let followed = crate::planning::drafts::item_moved(&p.site, &a.id, &dst, &to)
        .and_then(|()| crate::record::trail::refresh_held(&p.site, &[]));
    if let Err(why) = followed {
        eprintln!(
            "plan-item: the item moved, but links to it were not updated; run ns pages: {why}"
        );
    }
    note_left(&p, &a.id, "plan", &plan_key(&p, &dst, &a.to), &to)?;
    tell_taken(&p, a, tell);
    Ok(format!("moved {} {}", a.id, dst_rel))
}

fn keep_draft(p: &Plans, a: &Args) -> Result<String, Die> {
    let (src_text, block) = source(p, a)?;
    let held = carry::blocks(&src_text)
        .into_iter()
        .find(|b| b.id == a.id)
        .ok_or_else(|| die(2, no_item(&src_text, &a.id)))?;
    if held.state != ItemState::Open || held.closing().is_some() {
        return Err(hint(
            2,
            format!("{} is done in {}", a.id, a.from),
            "a done item keeps its record; leave it where it is",
        ));
    }
    let mut draft = Draft::of_entry(&block).ok_or_else(|| die(2, no_item(&src_text, &a.id)))?;
    draft.from.clone_from(&a.from);
    let kept = crate::planning::drafts::give_back(&p.site, &a.id, &draft).map_err(|e| die(1, e))?;
    let rest = split_items(&src_text, Split::Without(&a.id));
    if rest.is_empty() {
        return Err(die(1, "the item could not be taken off the list"));
    }
    crate::shift::punch_file::change(&p.src, &src_text, &rest)
        .map_err(|_| die(1, format!("could not update {}", p.shown(&p.src))))?;
    note_left(p, &a.id, "draft", &kept.draft.id, &kept.draft.title)?;
    Ok(format!("moved {} {}", a.id, p.shown(&kept.file)))
}

fn plan_key(p: &Plans, file: &Path, named: &str) -> String {
    crate::planning::plans::waiting(&p.site)
        .into_iter()
        .find(|w| w.list(&p.site) == file)
        .map_or_else(|| named.to_owned(), |w| w.key)
}

fn note_left(p: &Plans, id: &str, kind: &str, dest_id: &str, name: &str) -> Result<(), Die> {
    let Some(shift) = &p.src_shift else {
        return Ok(());
    };
    let one = if shift == "workspace" {
        p.site.clone()
    } else {
        p.site.for_shift(shift)
    };
    let who = list_history::who_writes(&one);
    let went = WentTo {
        kind: kind.to_owned(),
        id: dest_id.to_owned(),
        name: name.to_owned(),
    };
    list_history::note_as(&one, &who, &[(id.to_owned(), went)])
        .map(|_| ())
        .map_err(|e| die(1, e))
}

/// The shift `p` takes the item from, when it is one that runs or is paused.
fn live_shift(
    p: &Plans,
) -> Result<Option<(crate::app::shifts::Shift, Vec<crate::app::shifts::Shift>)>, Die> {
    let Some(shift) = &p.src_shift else {
        return Ok(None);
    };
    crate::app::shifts::one(p.site.workspace(), shift)
        .map(Some)
        .map_err(|_| die(2, "no such shift"))
}

/// Before the lock: refuse a held item, or take its holders off when `--take-off` is set.
fn off_the_shift(p: &Plans, a: &Args) -> Result<(), Die> {
    if a.copy {
        return Ok(());
    }
    let Some((shift, agents)) = live_shift(p)? else {
        return Ok(());
    };
    let who = crate::app::shift_edits::holders(p.site.workspace(), &shift, &agents, &a.id);
    if who.is_empty() {
        return Ok(());
    }
    if !a.take_off {
        return Err(hint(
            2,
            format!("{} works on this item", who.join(", ")),
            "take them off from the shift's page, or wait until they leave",
        ));
    }
    crate::app::shift_edits::take_off(p.site.workspace(), &shift, &agents, &a.id, true).map_err(
        |e| match e {
            crate::app::plans::PlansError::Refused(Some(why)) => die(2, why),
            crate::app::plans::PlansError::Refused(None) => {
                die(2, "the item could not be taken off")
            }
            crate::app::plans::PlansError::NotSaved(why)
            | crate::app::plans::PlansError::Unreadable(why) => die(1, why),
            _ => die(2, "the item could not be taken off"),
        },
    )
}

/// Under the lock: a holder that is still there refuses the move.
fn held_still(p: &Plans, a: &Args) -> Result<(), Die> {
    if a.copy {
        return Ok(());
    }
    let Some((shift, agents)) = live_shift(p)? else {
        return Ok(());
    };
    let who = crate::app::shift_edits::holders(p.site.workspace(), &shift, &agents, &a.id);
    if who.is_empty() {
        return Ok(());
    }
    if a.take_off && who.iter().all(|w| w == agent_line::COORDINATOR) {
        return Ok(());
    }
    Err(hint(
        2,
        format!("{} works on this item", who.join(", ")),
        "take them off from the shift's page, or wait until they leave",
    ))
}

/// Whether the Coordinator works the item, so it is told after the list is written.
fn coordinator_held(p: &Plans, a: &Args) -> Result<bool, Die> {
    if a.copy || !a.take_off {
        return Ok(false);
    }
    let Some((shift, agents)) = live_shift(p)? else {
        return Ok(false);
    };
    Ok(
        crate::app::shift_edits::holders(p.site.workspace(), &shift, &agents, &a.id)
            .iter()
            .any(|w| w == agent_line::COORDINATOR),
    )
}

/// Tell the Coordinator, at its next step, that the owner moved or kept as a draft the item it
/// worked on.
fn tell_taken(p: &Plans, a: &Args, tell: bool) {
    let Some(shift) = p.src_shift.as_ref().filter(|_| tell) else {
        return;
    };
    let one = if shift == "workspace" {
        p.site.clone()
    } else {
        p.site.for_shift(shift)
    };
    crate::host::pulse::taken::keep(&one, &a.id, false);
}

/// The block with its first `id: <old>` turned to `id: <new>`; `None` when it carries none.
fn renumber(block: &str, old: &str, new: &str) -> Option<String> {
    let mut out = String::new();
    let mut done = false;
    for line in block.split_inclusive('\n') {
        let hit = (!done)
            .then(|| {
                line.match_indices("id:").find_map(|(at, _)| {
                    let rest = &line[at + 3..];
                    let gap = rest.len() - rest.trim_start().len();
                    rest[gap..]
                        .starts_with(old)
                        .then_some((at, at + 3 + gap + old.len()))
                })
            })
            .flatten();
        match hit {
            Some((at, end)) => {
                out.push_str(&line[..at]);
                out.push_str("id: ");
                out.push_str(new);
                out.push_str(&line[end..]);
                done = true;
            }
            None => out.push_str(line),
        }
    }
    done.then_some(out)
}
