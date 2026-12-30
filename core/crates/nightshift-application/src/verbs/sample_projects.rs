//! `ns sample-projects`: six invented projects in an empty folder, for trying the app and a shift.
//! What each holds is in `samples/projects.json`; every record is written by the code that writes it
//! for a real project, so a sample never drifts from the format.

use crate::system::fs;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::planning::drafts;
use crate::planning::plans::start_named;
use crate::project::projects::{self, Change};
use crate::project::site::Site;
use crate::record::decision_pages;
use crate::record::ids;
use crate::record::named_files;
use crate::system::clock::{local_now, Precision};
use crate::system::write;
use nightshift_domain::decision::{decision_file, parse, Context};
use nightshift_domain::draft::{Draft, Kind};
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::plan_edit::{apply, Edit, Parts};

const USAGE: &str = include_str!("../../usage/sample-projects.txt");
const PROJECTS: &str = include_str!("../../samples/projects.json");
/// Who the samples' commits are by: nobody real.
const AUTHOR: [&str; 2] = ["user.name=Sample Author", "user.email=sample@example.test"];

/// The text field `key` of a sample; empty when it has none.
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// The entries of the list `key`.
fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

fn words(v: &Value, key: &str) -> Vec<String> {
    list(v, key)
        .filter_map(|w| w.as_str().map(str::to_owned))
        .collect()
}

/// The files the object `key` holds, by path.
fn files<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = (&'a String, &'a str)> {
    v[key]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(path, text)| Some((path, text.as_str()?)))
}

fn put(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn ran(command: &mut Command, what: &str) -> Result<(), String> {
    let out = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(format!(
        "{what}: {}",
        said.lines().next().unwrap_or("failed")
    ))
}

fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    let mut command = crate::checkout::git::command(dir, &[]);
    for set in AUTHOR.into_iter().chain(["commit.gpgsign=false"]) {
        command.args(["-c", set]);
    }
    ran(command.args(args), &format!("git {}", args[0]))
}

fn ns(args: &[&str], project: &Path) -> Result<(), String> {
    let exe = crate::system::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command.args(args).arg("--project").arg(project);
    ran(command.env_remove("NIGHTSHIFT_SHIFT"), args[0])
}

fn decide(site: &Site, p: &Value) -> Result<(), String> {
    let dir = site
        .path("project-decisions")
        .ok_or("the layout keeps no decisions folder")?;
    if list(p, "decisions").next().is_none() {
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for one in list(p, "decisions") {
        let (title, rest) = (text(one, "title"), text(one, "text"));
        let mut bullet = parse(&format!("- {title} — {rest}"));
        title.clone_into(&mut bullet.title);
        rest.clone_into(&mut bullet.rest);
        "open".clone_into(&mut bullet.status);
        text(one, "priority").clone_into(&mut bullet.priority);
        bullet.tags = words(one, "tags").join(", ");
        let context = Context {
            run: String::new(),
            item: String::new(),
            created: local_now(Precision::Minute),
            answered: String::new(),
            maker: crate::host::who::parked(site),
        };
        let file = named_files::new_file(site, &dir, title)?;
        write::replace(&file, &decision_file(&bullet, &context)).map_err(|e| e.to_string())?;
    }
    decision_pages::build(site)
}

fn draft(site: &Site, p: &Value) -> Result<(), String> {
    for one in list(p, "drafts") {
        let kind = text(one, "kind");
        let kind = Kind::parse(kind).ok_or_else(|| format!("{kind} is no kind"))?;
        drafts::add(
            site,
            &Draft {
                kind,
                title: text(one, "title").to_owned(),
                body: text(one, "body").to_owned(),
                priority: text(one, "priority").to_owned(),
                tags: words(one, "tags"),
                ..Draft::default()
            },
        )?;
    }
    if list(p, "drafts").next().is_none() {
        return Ok(());
    }
    drafts::build(site)
}

fn plan(site: &Site, p: &Value) -> Result<(), String> {
    for one in list(p, "plans") {
        let name = text(one, "name");
        let file = start_named(site, name)?.file().to_path_buf();
        let empty = crate::shift::punch_file::read(&file)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let mut plan = empty.clone();
        let mut edits = vec![Edit::Gates {
            commands: words(one, "gates"),
        }];
        let mut taken = Vec::new();
        for item in list(one, "items") {
            let id = ids::fresh(site, &taken).ok_or("no free item id")?;
            taken.push(id.clone());
            edits.push(Edit::Add {
                id,
                title: text(item, "title").to_owned(),
                parts: Parts {
                    what: Some(text(item, "what").to_owned()),
                    verify: Some(text(item, "verify").to_owned()),
                    commit: Some(text(item, "commit").to_owned()),
                    ..Parts::default()
                },
                place: None,
            });
        }
        for edit in &edits {
            plan = apply(&plan, edit).map_err(|e| format!("{name}: {e:?}"))?;
        }
        crate::shift::punch_file::change(&file, &empty, &plan).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn find(site: &Site, p: &Value) -> Result<(), String> {
    let bullets: Vec<String> = words(p, "findings")
        .iter()
        .map(|f| format!("- {f}"))
        .collect();
    if bullets.is_empty() {
        return Ok(());
    }
    let file = site
        .path("project-snag-log")
        .ok_or("the layout keeps no snag log for the project")?;
    put(
        &file,
        &format!("# Snag log\n\n---\n\n{}\n", bullets.join("\n")),
    )?;
    crate::record::snags::draw(site)
}

/// Makes one project under `root`.
fn make(root: &Path, p: &Value) -> Result<PathBuf, String> {
    let dir = root.join(text(p, "name"));
    for (path, held) in files(p, "files") {
        put(&dir.join(path), held)?;
    }
    put(
        &dir.join(".gitignore"),
        &format!("{STATE_FOLDER}/\n__pycache__/\n"),
    )?;
    git(&dir, &["init", "-q"])?;
    git(&dir, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    git(&dir, &["add", "-A"])?;
    git(
        &dir,
        &["commit", "-q", "-m", &format!("feat: {}", text(p, "about"))],
    )?;
    ns(&["setup-project", "--mode", "repository"], &dir)?;
    let site = Site::open(&dir, None).map_err(|e| format!("{e:?}"))?;
    decide(&site, p)?;
    draft(&site, p)?;
    plan(&site, p)?;
    find(&site, p)?;
    for (path, held) in files(p, "damaged") {
        put(&site.state().root().join(path), held)?;
    }
    Ok(dir)
}

/// `ns sample-projects [--add] DIR`.
pub fn run(args: &[String]) -> u8 {
    let (mut add, mut to) = (false, None);
    for arg in args {
        match arg.as_str() {
            "--add" => add = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return 2;
            }
            a if a.starts_with('-') || to.is_some() => {
                eprintln!("sample-projects: unknown argument: {a}");
                return 2;
            }
            a => to = Some(PathBuf::from(a)),
        }
    }
    let Some(to) = to else {
        eprintln!("sample-projects: name the folder to fill");
        return 2;
    };
    let is_free = match fs::read_dir(&to) {
        Ok(mut held) => held.next().is_none(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    if !is_free {
        return super::refuse(
            &format!("sample {} is not an empty folder", to.display()),
            Some("name a folder that is empty or not there yet; nothing was written"),
        );
    }
    let samples: Vec<Value> = match serde_json::from_str(PROJECTS) {
        Ok(p) => p,
        Err(e) => return super::refuse(&format!("sample the samples cannot be read: {e}"), None),
    };
    for p in &samples {
        let made = fs::create_dir_all(&to)
            .map_err(|e| e.to_string())
            .and_then(|()| crate::system::fs::resolved(&to).map_err(|e| e.to_string()))
            .and_then(|root| make(&root, p));
        let dir = match made {
            Ok(dir) => dir,
            Err(why) => {
                return super::refuse(
                    &format!("sample {}: {why}", text(p, "name")),
                    Some(&format!("delete {} and run this again", to.display())),
                )
            }
        };
        println!("ok sample {}", dir.display());
        if add {
            if let Err(why) = projects::change(Change::AddAsOwn, &dir.display().to_string()) {
                eprintln!("sample-projects: {} was not added: {why}", dir.display());
                return 1;
            }
        }
    }
    0
}
