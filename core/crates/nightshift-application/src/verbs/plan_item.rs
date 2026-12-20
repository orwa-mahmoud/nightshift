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

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::slug;
use nightshift_domain::plan::{insert_items, split_items, Split};
use nightshift_domain::punch::{item_ids, shift_name};
use nightshift_infra::lock::PidLock;
use nightshift_infra::plans::{start, Source};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;

const LOCK_TRIES: u32 = 20;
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
                eprintln!("plan-item: {message}");
            }
            if let Some(what) = what {
                eprintln!("plan-item: {what}");
            }
            code
        }
    }
}

/// The shift whose live punch list carries the plan name `key`, or `workspace` when the one punch
/// list does; `None` when the name is no live punch list.
fn live_run(site: &Site, key: &str) -> Option<String> {
    let names = |s: &Site| {
        s.path("punch-list")
            .filter(|p| is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok())
            .is_some_and(|t| slug(&shift_name(&t)) == key)
    };
    if site.keeps_shifts() {
        return nightshift_domain::layout::shifts(site.state())
            .into_iter()
            .find(|r| {
                let run = site.for_shift(r);
                run.is_live() && names(&run)
            });
    }
    (site.is_live() && names(site)).then(|| "workspace".to_owned())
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

fn not_plain(path: &Path) -> bool {
    path.is_symlink() || (path.exists() && !path.is_file())
}

fn write(path: &Path, text: &str, what: &str) -> Result<(), Die> {
    nightshift_infra::write::replace(path, text).map_err(|_| die(1, what.to_owned()))
}

/// The two plans an item moves between, resolved in the workspace's plans folder.
struct Plans {
    site: Site,
    folder: String,
    from_key: String,
    to_key: String,
    src: PathBuf,
    dst: PathBuf,
    src_rel: String,
    dst_rel: String,
}

fn resolve(a: &Args) -> Result<Plans, Die> {
    let workspace = workspace_root(Path::new(&a.project))
        .map_err(|_| die(1, format!("no workspace at {}", a.project)))?;
    let ns = workspace.join(nightshift_domain::layout::STATE_FOLDER);
    if !ns.is_dir() || ns.is_symlink() {
        return Err(die(
            1,
            format!(
                "no .nightshift/ at {} - run Setup first",
                workspace.display()
            ),
        ));
    }
    // A live shift is found among every shift, whichever one the caller names.
    let site = Site::open(&workspace, None)
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    let dir = nightshift_infra::plans::root(&site).ok_or_else(|| {
        die(2, "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply")
    })?;
    let plans = site.name("plans");
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(die(2, format!("{plans} is not a folder")));
    }
    let key = |name: &str| {
        let k = slug(name);
        if k.is_empty() {
            Err(die(
                1,
                format!("{name} has no letters or digits to name a file by"),
            ))
        } else {
            Ok(k)
        }
    };
    let (from_key, to_key) = (key(&a.from)?, key(&a.to)?);
    if from_key == to_key {
        return Err(hint(
            2,
            format!("the item is already in {}", a.from),
            "pass a different plan",
        ));
    }
    let list = |name: &str, key: &str| {
        nightshift_infra::plans::list_of(&site, name)
            .or_else(|| nightshift_infra::plans::path_in(&site, "plan-list", key))
            .unwrap_or_else(|| dir.join(key).join("punch-list.md"))
    };
    let (src, dst) = (list(&a.from, &from_key), list(&a.to, &to_key));
    let shown = |f: &Path| {
        f.strip_prefix(site.state().root()).map_or_else(
            |_| f.display().to_string(),
            |r| format!(".nightshift/{}", r.to_string_lossy().replace('\\', "/")),
        )
    };
    Ok(Plans {
        src_rel: shown(&src),
        dst_rel: shown(&dst),
        src,
        dst,
        site,
        folder: plans,
        from_key,
        to_key,
    })
}

/// The source plan's text and the item's block, refused for a plan that is not there, an item
/// it does not hold, or a ticked one.
fn source(p: &Plans, a: &Args) -> Result<(String, String), Die> {
    if not_plain(&p.src) {
        return Err(die(2, format!("{} is not a plain file", p.src_rel)));
    }
    if !p.src.is_file() {
        if let Some(live) = live_run(&p.site, &p.from_key) {
            return Err(refuse_live(&a.from, &live));
        }
        return Err(hint(
            2,
            format!("no plan named {} in {}", a.from, p.folder),
            "list the waiting plans with ns plan-enter",
        ));
    }
    let text =
        fs::read_to_string(&p.src).map_err(|_| die(1, format!("could not read {}", p.src_rel)))?;
    let block = split_items(&text, Split::One(&a.id));
    if block.is_empty() {
        return Err(die(2, format!("no item {} in {}", a.id, p.src_rel)));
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

/// The target plan's text, the plan started as plan-new starts one when it is not there.
fn target(p: &Plans, a: &Args) -> Result<String, Die> {
    if not_plain(&p.dst) {
        return Err(die(2, format!("{} is not a plain file", p.dst_rel)));
    }
    if !p.dst.is_file() {
        if let Some(live) = live_run(&p.site, &p.to_key) {
            return Err(refuse_live(&a.to, &live));
        }
        if let Err((code, message)) = start(&p.site, &Source::Name(&a.to)) {
            // plan-new's own refusal, as plan-new words it.
            eprintln!("plan-new: {message}");
            return Err(Die(code, String::new(), None));
        }
        if !is_plain_file(&p.dst) {
            return Err(die(1, format!("could not write {}", p.dst_rel)));
        }
    }
    fs::read_to_string(&p.dst).map_err(|_| die(1, format!("could not read {}", p.dst_rel)))
}

fn move_item(a: &Args) -> Result<String, Die> {
    let p = resolve(a)?;
    let _held = p
        .site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| die(1, "the lock is busy"))?;
    let (src_text, mut block) = source(&p, a)?;
    let dst_text = target(&p, a)?;
    let there = split_items(&dst_text, Split::One(&a.id));
    if !a.copy && !there.is_empty() && there != block {
        return Err(hint(
            2,
            format!("{} already has item {}", p.dst_rel, a.id),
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
        new = nightshift_infra::ids::fresh(&p.site, &taken)
            .ok_or_else(|| die(1, "could not give the copy an id"))?;
        block =
            renumber(&block, &a.id, &new).ok_or_else(|| die(1, "could not give the copy an id"))?;
    }
    if !skip {
        let next = insert_items(&dst_text, &format!("\n{block}"));
        if next.is_empty() {
            return Err(die(1, format!("could not write {}", p.dst_rel)));
        }
        write(&p.dst, &next, &format!("could not write {}", p.dst_rel))?;
    }
    if a.copy {
        return Ok(format!("copied {} {new} {}", a.id, p.dst_rel));
    }
    let both = || {
        hint(
            1,
            format!("could not update {}; {} is in both plans", p.src_rel, a.id),
            "run the move again",
        )
    };
    let rest = split_items(&src_text, Split::Without(&a.id));
    if rest.is_empty() {
        return Err(both());
    }
    nightshift_infra::write::replace(&p.src, &rest).map_err(|_| both())?;
    if let Err(why) = nightshift_infra::trail::refresh_held(&p.site, &[]) {
        eprintln!(
            "plan-item: the item moved, but links to it were not updated; run ns pages: {why}"
        );
    }
    Ok(format!("moved {} {}", a.id, p.dst_rel))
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
