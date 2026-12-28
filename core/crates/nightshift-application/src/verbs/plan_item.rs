//! `ns plan-item --project DIR <id> --from PLAN --to PLAN [--copy]`: move or copy one item from
//! one plan into another.
//!
//! The item is its box line and the lines under it, inserted at the end of the target plan's
//! `## Items` section; a target that does not exist is started as plan-new starts one. A copy
//! leaves the source untouched and gives the new item a fresh id. A move writes the target first
//! and the source second, both under the site lock, so a failure leaves the item in the source.
//! A ticked item stays in its plan, and a name that is a live shift's punch list is left alone.
//! Prints `moved <id> <path>` or `copied <id> <new-id> <path>`. Exit 0 done, 1 usage, resolve or
//! write, 2 refused.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::planning::plans::{find, no_plan, start, taking, was, Source};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::system::lock::SHORT_WAIT;
use nightshift_domain::naming::{same_title, slug};
use nightshift_domain::plan::{insert_items, split_items, Split};
use nightshift_domain::punch::{item_ids, no_item, shift_name};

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
    for (value, flag) in [
        (&a.project, "--project"),
        (&a.id, "an item id"),
        (&a.from, "--from"),
        (&a.to, "--to"),
    ] {
        if value.is_empty() {
            return Err(die(1, format!("{flag} is required")));
        }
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
    match parse(args).and_then(|a| move_item(&a)) {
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

/// The live shift the plan `name` became, or `workspace` when the one punch list is that plan's;
/// `None` when the name is no live punch list.
fn live_run(site: &Site, name: &str) -> Option<String> {
    let title = |s: &Site| {
        s.path("punch-list")
            .filter(|p| s.is_live() && is_plain_file(p))
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .map(|t| shift_name(&t))
    };
    if site.keeps_shifts() {
        return nightshift_domain::layout::shifts(site.state())
            .into_iter()
            .find(|r| title(&site.for_shift(r)).is_some_and(|t| was(site, r, &t, name).is_some()));
    }
    title(site)
        .is_some_and(|t| same_title(&t, name) || slug(&t) == name)
        .then(|| "workspace".to_owned())
}

fn refuse_live(name: &str, live: &str) -> Die {
    if live == "workspace" {
        return hint(
            2,
            format!("{name} is the live punch list"),
            "stop the shift with ns stop-shift, then move the item",
        );
    }
    hint(
        2,
        format!("{name} is the punch list of the live shift {live}"),
        format!("stop it with ns stop-shift --shift {live}, then move the item"),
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
    // A live shift is found among every shift, whichever one the caller names.
    let site = Site::open(&workspace, None)
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    let dir = crate::planning::plans::root(&site).ok_or_else(|| {
        die(2, "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply")
    })?;
    let plans = site.name("plans");
    if dir.is_link() || (dir.is_there() && !dir.holds_folder()) {
        return Err(die(2, format!("{plans} is not a folder")));
    }
    let Some(from) = find(&site, &a.from) else {
        if let Some(live) = live_run(&site, &a.from) {
            return Err(refuse_live(&a.from, &live));
        }
        return Err(die(2, no_plan(&site, &a.from)));
    };
    let to = taking(&site, &a.to);
    if to.as_ref() == Some(&from) {
        return Err(hint(
            2,
            format!("the item is already in {}", a.from),
            "pass a different plan",
        ));
    }
    Ok(Plans {
        src: from.list(&site),
        dst: to.map(|w| w.list(&site)),
        site,
    })
}

/// The source plan's text and the item's block, refused for an item it does not hold, or a ticked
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
    if first.starts_with("- [x]") || first.starts_with("- [X]") {
        return Err(hint(
            2,
            format!("{} is ticked in {}", a.id, a.from),
            "untick it, then move it, or leave it in the plan",
        ));
    }
    Ok((text, block))
}

/// The target plan's file and text, the plan started as plan-new starts one when it is not there.
fn target(p: &Plans, a: &Args) -> Result<(PathBuf, String), Die> {
    let file = if let Some(file) = &p.dst {
        file.clone()
    } else {
        if let Some(live) = live_run(&p.site, &a.to) {
            return Err(refuse_live(&a.to, &live));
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
    let _held = p
        .site
        .hold(SHORT_WAIT)
        .ok_or_else(|| die(1, "the lock is busy"))?;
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
    Ok(format!("moved {} {}", a.id, dst_rel))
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
