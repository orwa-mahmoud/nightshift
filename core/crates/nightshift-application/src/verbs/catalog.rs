//! `ns catalog`: every change to a catalog's own folders. The team's folder is in the project
//! and travels through Git; the person's is in their user folder. A change is to plain files in
//! one of the two, the shipped catalog is never written, and a text is checked against what the
//! catalog reads before it is saved. Exit 0 done, 1 usage or refused, 2 nothing at that key, 3
//! the text fails its check.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::planning::label_pages;
use crate::project::site::Site;
use crate::record::ids;
use crate::rules::catalog::{self, for_all, Reach, Scope};
use crate::rules::catalog_shape::{self as shape, Stop};
use crate::shift::punch_file;
use crate::system::lock::LONG_WAIT;
use nightshift_domain::catalog as cat;
use nightshift_domain::plan;
use nightshift_domain::punch;
use nightshift_domain::template_copy;

const USAGE: &str = include_str!("../../usage/catalog.txt");
const PREFIX: &str = "catalog";
/// What can be done to a catalog's own folders.
const ACTIONS: [&str; 13] = [
    "folder",
    "move",
    "copy",
    "new",
    "save",
    "hide",
    "show",
    "delete",
    "use",
    "order",
    "add-folder",
    "drop-folder",
    "template",
];

#[derive(Default)]
struct Args {
    action: String,
    catalog: String,
    scope: String,
    project: String,
    root: Option<PathBuf>,
    key: String,
    to: String,
    from: String,
    plan: String,
    title: Option<String>,
    description: Option<String>,
    set: Vec<(String, String)>,
    keys: Option<Vec<String>>,
    folder: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        catalog: "shifts".into(),
        scope: "team".into(),
        ..Args::default()
    };
    let mut i = 0;
    while i < args.len() {
        let word = args[i].as_str();
        if word == "--folder" {
            a.folder = true;
            i += 1;
            continue;
        }
        if !word.starts_with("--") && a.action.is_empty() {
            word.clone_into(&mut a.action);
            i += 1;
            continue;
        }
        let Some(v) = args.get(i + 1).cloned() else {
            return Err(format!("{word} needs a value"));
        };
        match word {
            "--catalog" => a.catalog = v,
            "--for" => a.scope = v,
            "--project" => a.project = v,
            "--plugin-root" => a.root = Some(v.into()),
            "--key" => a.key = v,
            "--to" => a.to = v,
            "--from" => a.from = v,
            "--plan" => a.plan = v,
            "--keys" => {
                a.keys = Some(
                    v.split(',')
                        .map(str::trim)
                        .filter(|k| !k.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
            }
            "--title" => a.title = Some(v),
            "--description" => a.description = Some(v),
            "--set" => {
                let (name, value) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--set takes NAME=VALUE, not {v}"))?;
                a.set.push((name.to_owned(), value.to_owned()));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 2;
    }
    Ok(a)
}

/// What one call works with: the catalog's row, the plugin root, the project and the folder of
/// the scope it writes.
struct Ground {
    row: cat::Catalog,
    root: PathBuf,
    site: Option<Site>,
    scope: Scope,
    dir: PathBuf,
}

/// The project the call names, when it names one that has records.
fn site_of(a: &Args) -> Option<Site> {
    (!a.project.is_empty())
        .then(|| Site::open(Path::new(&a.project), super::named_shift()).ok())
        .flatten()
}

fn ground(a: &Args) -> Result<Ground, Stop> {
    let row =
        catalog::row(&a.catalog).ok_or_else(|| Stop::Refused(catalog::no_catalog(&a.catalog)))?;
    let scope = Scope::named(&a.scope)
        .ok_or_else(|| Stop::Refused(format!("--for is team or me, not {}", a.scope)))?;
    let root = a
        .root
        .clone()
        .or_else(crate::installed::plugin::root)
        .unwrap_or_default();
    let root = crate::system::fs::resolved(&root).unwrap_or(root);
    let site = site_of(a);
    let dir = catalog::scope_dir(site.as_ref(), &a.catalog, scope).ok_or_else(|| {
        Stop::Refused(match scope {
            Scope::Team => "the team's folder needs a project: pass --project".to_owned(),
            Scope::Person => "this computer has no user folder to write".to_owned(),
        })
    })?;
    Ok(Ground {
        row,
        root,
        site,
        scope,
        dir,
    })
}

/// The entry in force for the call's key, from whichever source holds it.
fn in_force(a: &Args, g: &Ground) -> Result<catalog::Entry, Stop> {
    catalog::lookup(
        PREFIX,
        &g.root,
        g.site.as_ref(),
        &a.catalog,
        &a.key,
        Reach::Named,
    )
    .map_err(|shared| {
        if shared.is_empty() {
            Stop::Missing(no_entry(a, g, &a.key))
        } else {
            Stop::Refused(format!(
                "{} names several entries: {}",
                a.key,
                shared.join(", ")
            ))
        }
    })
}

fn no_entry(a: &Args, g: &Ground, key: &str) -> String {
    catalog::no_entry(&g.root, g.site.as_ref(), &a.catalog, key)
}

fn read(file: &Path) -> Result<String, Stop> {
    fs::read_to_string(file)
        .map_err(|e| Stop::Refused(format!("reading {} failed: {e}", file.display())))
}

/// The text of `file` with the heading and the facts the call gives; what it leaves out stays.
fn with_given(a: &Args, g: &Ground, file: &Path) -> Result<String, Stop> {
    let text = read(file)?;
    if a.title.is_none() && a.description.is_none() && a.set.is_empty() {
        return Ok(text);
    }
    let allowed = cat::fact_names(&g.row.rule);
    if let Some((name, _)) = a.set.iter().find(|(n, _)| !allowed.contains(&n.as_str())) {
        return Err(Stop::Refused(format!(
            "the {} catalog reads no {name}; it reads: {}",
            a.catalog,
            if allowed.is_empty() {
                "the heading alone".to_owned()
            } else {
                allowed.join(", ")
            }
        )));
    }
    let (title, description) = cat::heading(&text).unwrap_or_default();
    Ok(cat::revised(
        &text,
        &g.row.rule,
        a.title.as_deref().unwrap_or(&title),
        a.description.as_deref().unwrap_or(&description),
        &a.set,
    ))
}

fn save(a: &Args, g: &Ground) -> Result<String, Stop> {
    if a.from.is_empty() {
        return Err(Stop::Refused("save needs --from FILE".into()));
    }
    let text = with_given(a, g, Path::new(&a.from))?;
    if g.row.rule == nightshift_domain::profile::RULE {
        crate::rules::profile::patterns_work(&text).map_err(Stop::Refused)?;
    }
    let file = shape::save(&g.dir, &a.key, &text, &g.row.rule)?;
    let mut said = format!("wrote {}", file.display());
    if a.catalog == crate::rules::profile::PROFILES {
        let person = g.scope == Scope::Person;
        let project = g.site.as_ref().map(Site::workspace);
        if let Some(line) = crate::rules::profile_review::uses_old_line(&a.key, project, person) {
            said.push('\n');
            said.push_str(&line);
        }
    }
    Ok(said)
}

/// Put a catalog's entries in the order the call names.
fn order(a: &Args, g: &Ground) -> Result<String, Stop> {
    if g.row.order != "listed" {
        let ordered: Vec<String> = catalog::names()
            .into_iter()
            .filter(|name| catalog::row(name).is_some_and(|c| c.order == "listed"))
            .collect();
        return Err(Stop::Refused(format!(
            "the {} catalog keeps its own order; the ones to put in order: {}",
            a.catalog,
            ordered.join(", ")
        )));
    }
    let keys = a
        .keys
        .as_ref()
        .ok_or_else(|| Stop::Refused("order needs --keys KEY,KEY".into()))?;
    let held = catalog::survey(&g.root, g.site.as_ref(), &a.catalog)
        .tree
        .entries;
    if let Some(key) = keys.iter().find(|k| !held.iter().any(|e| e.key == **k)) {
        return Err(Stop::Missing(no_entry(a, g, key)));
    }
    let file = shape::set_order(&g.dir, keys)?;
    Ok(format!(
        "{} {}",
        if keys.is_empty() { "removed" } else { "wrote" },
        file.display()
    ))
}

/// Add a shift entry's ready item to a plan, under the site lock.
fn use_in_plan(a: &Args, g: &Ground) -> Result<String, Stop> {
    if g.row.rule != "shift" {
        return Err(Stop::Refused(format!(
            "only a shift entry carries a ready item; {} entries are applied by the agent that writes the plan",
            a.catalog
        )));
    }
    if a.plan.trim().is_empty() {
        return Err(Stop::Refused("use needs --plan NAME".into()));
    }
    let site = g
        .site
        .as_ref()
        .ok_or_else(|| Stop::Refused("a plan needs a project: pass --project".into()))?;
    let entry = in_force(a, g)?;
    let source = read(&entry.file)?;
    let _lock = site
        .hold(LONG_WAIT)
        .ok_or_else(|| Stop::Refused("the lock is busy; run this again".into()))?;
    super::note_new_plan(site, &a.plan);
    let started = crate::planning::plans::start_named(site, &a.plan)
        .map_err(|why| Stop::Refused(format!("plan {} cannot take the item: {why}", a.plan)))?;
    let file = started.file().to_path_buf();
    let text = punch_file::read(&file)
        .map_err(|e| Stop::Refused(format!("reading {} failed: {e}", file.display())))?;
    let id = ids::fresh(site, &punch::item_ids(&text))
        .ok_or_else(|| Stop::Refused("no free item id; run this again".into()))?;
    let item = cat::shift_item(&source, &id).ok_or_else(|| {
        Stop::Refused(format!(
            "{} holds no ready item: a text block with a box",
            entry.file.display()
        ))
    })?;
    punch_file::change(&file, &text, &plan::insert_items(&text, &item))
        .map_err(|e| Stop::Refused(format!("writing {} failed: {e}", file.display())))?;
    Ok(format!("added {id} {}", file.display()))
}

/// Says that the key just hidden is no entry and no folder of the catalog, with the entries there
/// are; the key stays hidden for the entry that takes it later.
fn note_hides_nothing(a: &Args, g: &Ground) {
    let held = catalog::survey(&g.root, g.site.as_ref(), &a.catalog);
    let there = held.tree.entries.iter().any(|e| e.key == a.key)
        || held.folders.iter().any(|(key, _)| *key == a.key);
    if !there {
        super::note(&no_entry(a, g, &a.key));
    }
}

/// Set what the person reads a catalog from in every project: one more folder, one less, or the
/// template a new entry starts from. `None` when the action is another.
fn set_for_all(a: &Args) -> Option<Result<String, Stop>> {
    let path = a.from.trim().to_owned();
    let change: Box<dyn FnOnce(&mut for_all::ForAll)> = match a.action.as_str() {
        "add-folder" | "drop-folder" if path.is_empty() => {
            let why = format!("{} needs --from FOLDER", a.action);
            return Some(Err(Stop::Refused(why)));
        }
        "add-folder" => Box::new(|set| set.paths.push(path)),
        "drop-folder" => {
            let is_there = for_all::read(&a.catalog).map(|set| set.paths.contains(&path));
            match is_there {
                Ok(true) => Box::new(move |set| set.paths.retain(|p| *p != path)),
                Ok(false) => {
                    let why = format!("{path} is not a folder {} reads", a.catalog);
                    return Some(Err(Stop::Missing(why)));
                }
                Err(why) => return Some(Err(Stop::Refused(why))),
            }
        }
        "template" => Box::new(|set| set.template = Some(path).filter(|p| !p.is_empty())),
        _ => return None,
    };
    let wrote = for_all::change(&a.catalog, change).and_then(|_| for_all::file());
    Some(
        wrote
            .map(|file| format!("wrote {}", file.display()))
            .map_err(Stop::Refused),
    )
}

fn work(a: &Args) -> Result<String, Stop> {
    if let Some(done) = set_for_all(a) {
        return done;
    }
    let g = ground(a)?;
    let need_key = || {
        if a.key.is_empty() {
            Err(Stop::Refused(format!("{} needs --key", a.action)))
        } else {
            Ok(())
        }
    };
    match a.action.as_str() {
        "folder" => {
            need_key()?;
            let made = shape::new_folder(
                &g.dir,
                &a.key,
                a.title.as_deref().unwrap_or(""),
                a.description.as_deref().unwrap_or(""),
            )?;
            Ok(format!("wrote {}", made.display()))
        }
        "move" => {
            need_key()?;
            if a.to.is_empty() {
                return Err(Stop::Refused("move needs --to KEY".into()));
            }
            let (was, now) = shape::move_key(&g.dir, &a.key, &a.to, a.folder)?;
            Ok(format!("moved {} {}", was.display(), now.display()))
        }
        "copy" => {
            need_key()?;
            let entry = in_force(a, &g)?;
            let to = if a.to.is_empty() { &entry.key } else { &a.to };
            let file = shape::create(&g.dir, to, &with_given(a, &g, &entry.file)?)?;
            Ok(format!("wrote {}", file.display()))
        }
        "new" => {
            need_key()?;
            let template = catalog::template(&g.root, g.site.as_ref(), &a.catalog)
                .filter(|t| t.holds_file())
                .ok_or_else(|| Stop::Refused("the catalog's template is not a file".into()))?;
            // What a template was made from is said by the template alone, never by an entry.
            let text = with_given(a, &g, &template)?;
            let (_, text) = template_copy::split(&text);
            let file = shape::create(&g.dir, &a.key, text)?;
            Ok(format!("wrote {}", file.display()))
        }
        "save" => {
            need_key()?;
            save(a, &g)
        }
        "hide" | "show" => {
            need_key()?;
            let hide = a.action == "hide";
            shape::set_hidden(&g.dir, &a.key, hide)?;
            if hide {
                note_hides_nothing(a, &g);
            }
            Ok(format!(
                "{} {} {}",
                if hide { "hidden" } else { "shown" },
                a.key,
                g.scope.word()
            ))
        }
        "delete" => {
            need_key()?;
            let gone = shape::delete(&g.dir, &a.key, a.folder)?;
            Ok(format!("removed {}", gone.display()))
        }
        "use" => {
            need_key()?;
            use_in_plan(a, &g)
        }
        "order" => order(a, &g),
        "" => Err(Stop::Refused("an action is required".into())),
        other => Err(Stop::Refused(super::no_action(other, &ACTIONS))),
    }
}

/// Say why a change was refused: the verdict line names the kind, for a caller that reads it.
fn refusal(kind: &str, why: &str) -> u8 {
    println!("refuse {kind} {why}");
    eprintln!("{PREFIX}: {why}");
    1
}

/// The pages that list records by their labels follow a change to the priorities or the tags: the
/// project's, and for a person's own labels those of every project on their list.
fn redraw(a: &Args) {
    let everywhere = Scope::named(&a.scope) == Some(Scope::Person);
    label_pages::redraw(PREFIX, &a.catalog, site_of(a), everywhere);
}

/// `ns catalog <action> ...`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
        return 1;
    }
    let parsed = match parse(args) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("{PREFIX}: {why}");
            return 1;
        }
    };
    match work(&parsed) {
        Ok(line) => {
            println!("{line}");
            redraw(&parsed);
            0
        }
        Err(Stop::Refused(why)) => refusal("refused", &why),
        Err(Stop::Key(why)) => refusal("key", &why),
        Err(Stop::Taken(why)) => refusal("taken", &why),
        Err(Stop::Holds(why)) => refusal("holds", &why),
        Err(Stop::Missing(why)) => {
            eprintln!("{PREFIX}: {why}");
            2
        }
        Err(Stop::Broken(problems)) => {
            for (line, what) in problems {
                println!(
                    "problem\t{}\t{what}",
                    line.map_or_else(String::new, |n| n.to_string())
                );
            }
            eprintln!("{PREFIX}: the text fails its check and was not written");
            3
        }
    }
}
