//! `ns plan rename|duplicate|delete PLAN`: what a person does with a whole plan that waits its turn.
//! Exit 0 done, 1 usage, resolve or write, 2 refused.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::planning::drafts;
use crate::planning::plan_choice;
use crate::planning::plans::{self, Waiting};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::workspace_root;
use crate::record::ids;
use crate::record::trail;
use crate::system::lock::SHORT_WAIT;
use crate::system::write;
use nightshift_domain::carry;
use nightshift_domain::draft::Draft;
use nightshift_domain::punch::{item_ids, titled, ItemState};

const USAGE: &str = include_str!("../../usage/plan.txt");
/// What can be done with a waiting plan.
const ACTIONS: [&str; 3] = ["rename", "duplicate", "delete"];

/// A refusal: its exit status and what stood in the way.
type Refusal = (u8, String);

#[derive(Default)]
struct Args {
    action: String,
    plan: String,
    to: String,
    drafts: bool,
    project: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--drafts" => a.drafts = true,
            flag @ ("--project" | "--to") => {
                let value = words.next().ok_or(format!("{flag} needs a value"))?;
                if flag == "--to" {
                    a.to = nightshift_domain::line_ends::one_line(value);
                } else {
                    a.project = Some(value.into());
                }
            }
            w if w.starts_with("--") => return Err(format!("unknown argument: {w}")),
            w if a.action.is_empty() => w.clone_into(&mut a.action),
            w if a.plan.is_empty() => w.clone_into(&mut a.plan),
            w => return Err(format!("unknown argument: {w}")),
        }
    }
    match a.action.as_str() {
        "rename" | "duplicate" if a.to.is_empty() => Err(format!("{} needs --to NAME", a.action)),
        "rename" | "duplicate" | "delete" if a.plan.is_empty() => {
            Err(format!("name the plan to {}", a.action))
        }
        "rename" | "duplicate" | "delete" => Ok(a),
        "" => Err(format!("name what to do: {}", ACTIONS.join(", "))),
        other => Err(super::no_action(other, &ACTIONS)),
    }
}

/// `ns plan`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return 1;
    }
    let done = parse(args).map_err(|why| (1, why)).and_then(|a| act(&a));
    match done {
        Ok(said) => {
            println!("{said}");
            0
        }
        Err((code, why)) => {
            eprintln!("refuse plan {why}");
            code
        }
    }
}

fn act(a: &Args) -> Result<String, Refusal> {
    let project = a.project.clone().unwrap_or_else(super::default_project);
    let workspace = workspace_root(&project).map_err(|e| (1, e.to_string()))?;
    let site = Site::open(&workspace, None)
        .map(|site| site.of_project())
        .ok()
        .filter(|s| s.state().root().holds_folder())
        .ok_or_else(|| (1, format!("no workspace at {}", project.display())))?;
    let _held = site
        .hold(SHORT_WAIT)
        .ok_or_else(|| (1, "the lock is busy".to_owned()))?;
    // What cannot be undone happens only to a plan named as it is now.
    let named = if a.action == "delete" {
        plans::exact
    } else {
        plans::find
    };
    let plan = named(&site, &a.plan).ok_or_else(|| (2, plans::no_plan(&site, &a.plan)))?;
    match a.action.as_str() {
        "rename" => rename(&site, &plan, &a.to),
        "duplicate" => duplicate(&site, &plan, &a.to),
        _ => delete(&site, &plan, a.drafts),
    }
}

fn shown(site: &Site, plan: &Waiting) -> String {
    super::shown(site, &plan.list(site))
}

fn text_of(site: &Site, plan: &Waiting) -> Result<String, Refusal> {
    crate::shift::punch_file::read(&plan.list(site))
        .map_err(|e| (1, format!("reading {}: {e}", shown(site, plan))))
}

/// The folder's name for a plan to be titled `name`, which no other plan may be called.
fn free_key(site: &Site, plan: Option<&Waiting>, name: &str) -> Result<String, Refusal> {
    if plans::titled(site, name).is_some_and(|w| plan.is_none_or(|p| p.key != w.key)) {
        return Err((2, format!("another plan is called {name}")));
    }
    plans::free_key(site, name, plan).ok_or_else(|| {
        (
            1,
            format!("{name} has no letters or digits to name a folder by"),
        )
    })
}

/// The project's schedules that start the plan, each with its file and text.
fn schedules(site: &Site, plan: &Waiting) -> Vec<(PathBuf, String)> {
    let names = |said: &str| plans::find(site, said).is_some_and(|w| w.key == plan.key);
    let files = site
        .path("schedules")
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| is_plain_file(p) && p.extension().is_some_and(|x| x == "md"));
    files
        .filter_map(|file| Some((fs::read_to_string(&file).ok()?, file)))
        .filter(|(text, _)| {
            let said = nightshift_domain::record::get(text, "plan");
            !said.is_empty() && names(&said)
        })
        .map(|(text, file)| (file, text))
        .collect()
}

fn rename(site: &Site, plan: &Waiting, name: &str) -> Result<String, Refusal> {
    free_key(site, Some(plan), name)?;
    let failed = |what: &str, e: &dyn std::fmt::Display| (1, format!("{what}: {e}"));
    let text = text_of(site, plan)?;
    let starting = schedules(site, plan);
    plan.ensure_identity(site)
        .map_err(|e| failed("its identity was not written", &e))?;
    crate::shift::punch_file::change(&plan.list(site), &text, &titled(&text, name))
        .map_err(|e| failed("its title was not written", &e))?;
    let now = plans::follow_title(site, plan)
        .map_err(|e| failed("its title changed, and its folder kept its name", &e))?;
    for (file, text) in starting {
        let next = nightshift_domain::record::set(&text, "plan", name);
        let written = next.map(|next| write::replace(&file, &next));
        if !matches!(written, Some(Ok(()))) {
            eprintln!(
                "plan: the schedule {} still names the plan's earlier name; change it with ns schedule change",
                file.display()
            );
        }
    }
    if now.key != plan.key {
        refresh(site, &[(plan.folder(site), now.folder(site))]);
    }
    Ok(format!("renamed {}", shown(site, &now)))
}

fn refresh(site: &Site, moves: &[(String, String)]) {
    if let Err(why) = trail::refresh_held(site, moves) {
        eprintln!("plan: links to the plan were not updated; run ns pages: {why}");
    }
}

fn duplicate(site: &Site, plan: &Waiting, name: &str) -> Result<String, Refusal> {
    let key = free_key(site, None, name)?;
    let mut text = titled(&text_of(site, plan)?, name);
    let mut taken = item_ids(&text);
    for id in item_ids(&text) {
        let fresh = ids::fresh(site, &taken)
            .ok_or_else(|| (1, "could not give an item of the copy an id".to_owned()))?;
        text = text.replace(
            &format!("<!-- id: {id} -->"),
            &format!("<!-- id: {fresh} -->"),
        );
        taken.push(fresh);
    }
    let source = plan.identity(site).map(|i| i.id);
    let made = plans::create(site, &key, &text, source)
        .map_err(|e| (1, format!("the copy was not written: {e}")))?;
    // Its settings, and the contract and item template it took, go with it.
    let rules = |key: &str| plan_choice::rules_file(site, key);
    if let (Some(from), Some(to)) = (
        rules(&plan.key).filter(|f| f.holds_file()),
        rules(&made.key),
    ) {
        fs::copy(from, to)
            .map_err(|e| (1, format!("the copy's settings were not written: {e}")))?;
    }
    crate::rules::profile::copy_between(&plan.dir, &made.dir)
        .map_err(|e| (1, format!("the copy's profile was not written: {e}")))?;
    Ok(format!("duplicated {}", shown(site, &made)))
}

/// Each open item of the plan as a draft, the one it was made from where there is one, its links
/// still reaching what they named.
fn keep_items(site: &Site, plan: &Waiting, title: &str) -> Result<Vec<String>, Refusal> {
    let into =
        drafts::folder(site).ok_or_else(|| (2, "this project keeps no drafts".to_owned()))?;
    let mut lines = Vec::new();
    for block in carry::blocks(&text_of(site, plan)?) {
        if block.state != ItemState::Open || block.closing().is_some() {
            continue;
        }
        let Some(mut draft) = Draft::of_entry(&block.text) else {
            continue;
        };
        draft.body = trail::moved(site, &draft.body, &plan.dir, &into);
        draft.from = format!("the plan {title}, which was deleted");
        let kept = drafts::give_back(site, &block.id, &draft).map_err(|why| {
            (
                1,
                format!("{} was not kept, and the plan stays: {why}", draft.title),
            )
        })?;
        lines.push(format!("draft {} {}", kept.draft.id, kept.draft.title));
    }
    Ok(lines)
}

fn delete(site: &Site, plan: &Waiting, keep: bool) -> Result<String, Refusal> {
    if let Some((_, text)) = schedules(site, plan).first() {
        let schedule = nightshift_domain::record::get(text, "name");
        return Err((
            2,
            format!("the schedule {schedule} starts it; remove that schedule first"),
        ));
    }
    let title = plan.title(site);
    let mut lines = if keep {
        keep_items(site, plan, &title)?
    } else {
        Vec::new()
    };
    fs::remove_dir_all(&plan.dir).map_err(|e| {
        (
            1,
            format!("{} was not removed whole: {e}", plan.dir.display()),
        )
    })?;
    if !lines.is_empty() {
        if let Err(why) = drafts::build_held(site) {
            eprintln!("plan: the drafts' page was not written; run ns pages: {why}");
        }
    }
    lines.push(format!("deleted {}", plan.key));
    Ok(lines.join("\n"))
}
