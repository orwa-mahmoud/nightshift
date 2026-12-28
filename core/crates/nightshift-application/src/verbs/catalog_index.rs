//! `ns catalog-index`: what a catalog holds, one line per entry, from the shipped entries, the
//! project and user folders and the folders the rules name, each read as a tree whose entries are
//! keyed by their path. `--groups` lists the tree's folders, `--template` prints the template in
//! force, `--check-draft FILE` checks what code reads in one draft, `--path KEY` prints the file
//! in force for one key, and `--resolve KEY` prints the key and file in force for it or for the
//! nearest entry above it. Reads and decides nothing else. Exit 0 listed, 1 usage or a draft that
//! fails its check, 2 no catalog, no such key, or a template that is not a file.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::catalog::{self, Reach};
use nightshift_domain::catalog::{opening, problems, shift_line, Catalog};

const USAGE: &str = include_str!("../../usage/catalog-index.txt");
const PREFIX: &str = "catalog-index";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{PREFIX}: {message}");
    code
}

enum Mode {
    List,
    Groups,
    Template,
    Check(String),
    Path(String),
    Resolve(String),
}

/// `ns catalog-index [--plugin-root DIR] [--catalog NAME] [--project DIR] [--groups | --template |
/// --check-draft FILE | --path KEY | --resolve KEY]`.
pub fn run(args: &[String]) -> u8 {
    let (mut root, mut name, mut project, mut mode): (Option<PathBuf>, String, String, Mode) =
        (None, "shifts".to_owned(), String::new(), Mode::List);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--template" | "--groups" => {
                mode = if a == "--template" {
                    Mode::Template
                } else {
                    Mode::Groups
                };
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            "--plugin-root" | "--catalog" | "--project" | "--check-draft" | "--path"
            | "--resolve" => {}
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
        let Some(v) = args.get(i + 1) else {
            return fail(&format!("{a} needs a value"), 1);
        };
        match a {
            "--plugin-root" => root = Some(v.into()),
            "--catalog" => v.clone_into(&mut name),
            "--project" => v.clone_into(&mut project),
            "--check-draft" => mode = Mode::Check(v.clone()),
            "--path" => mode = Mode::Path(v.clone()),
            _ => mode = Mode::Resolve(v.clone()),
        }
        i += 2;
    }
    let root = root
        .or_else(crate::installed::plugin::root)
        .unwrap_or_default();
    let root = if root.holds_folder() {
        crate::system::fs::resolved(&root).unwrap_or(root)
    } else {
        root
    };
    let Some(row) = catalog::row(&name) else {
        return fail(&catalog::no_catalog(&name), 1);
    };
    let site = (!project.is_empty())
        .then(|| Site::open(Path::new(&project), super::named_shift()).ok())
        .flatten();
    match mode {
        Mode::Template => {
            let t = catalog::template(&root, site.as_ref(), &name).unwrap_or_default();
            println!("{}", t.display());
            if is_plain_file(&t) {
                0
            } else {
                2
            }
        }
        Mode::Check(file) => check(&file, &row.rule),
        Mode::Path(key) => find(&root, site.as_ref(), &row, &key, Reach::Named),
        Mode::Resolve(key) => find(&root, site.as_ref(), &row, &key, Reach::Nearest),
        Mode::Groups => groups(&root, site.as_ref(), &row),
        Mode::List => list(&root, site.as_ref(), &row),
    }
}

/// The shipped folder of a catalog, or the refusal when the plugin root holds none.
fn shipped(root: &Path, row: &Catalog) -> Result<(), u8> {
    let dir = root.join(&row.shipped);
    if dir.holds_folder() {
        Ok(())
    } else {
        Err(fail(&format!("no catalog at {}", dir.display()), 2))
    }
}

/// Print the file in force for `key`; reaching for the nearest entry, its key first.
fn find(root: &Path, site: Option<&Site>, row: &Catalog, key: &str, reach: Reach) -> u8 {
    if let Err(code) = shipped(root, row) {
        return code;
    }
    let name = &row.name;
    match catalog::lookup(PREFIX, root, site, name, key, reach) {
        Ok(e) if reach == Reach::Nearest => {
            println!("{}\t{}", e.key, e.file.display());
            0
        }
        Ok(e) => {
            println!("{}", e.file.display());
            0
        }
        Err(shared) if shared.is_empty() => fail(&catalog::no_entry(root, site, name, key), 2),
        Err(shared) => fail(
            &format!(
                "{name} holds several entries named {key}: {} - name one by its whole key",
                shared.join(", ")
            ),
            2,
        ),
    }
}

/// Print every folder of the tree: key, title, description and the source that names it.
fn groups(root: &Path, site: Option<&Site>, row: &Catalog) -> u8 {
    if let Err(code) = shipped(root, row) {
        return code;
    }
    for g in catalog::tree(PREFIX, root, site, &row.name).groups {
        println!("{}\t{}\t{}\t{}", g.key, g.title, g.description, g.source);
    }
    0
}

/// Check one draft: notes on stdout, problems on stderr.
fn check(file: &str, rule: &str) -> u8 {
    let Ok(read) = fs::read(file) else {
        return fail(&format!("cannot read the draft at {file}"), 2);
    };
    let text = String::from_utf8_lossy(&read);
    let found = problems(&text, rule, true);
    let mut failed = false;
    for line in &found {
        if let Some(note) = line.strip_prefix("note: ") {
            println!("{PREFIX}: {file}: {note}");
        }
    }
    for line in found
        .iter()
        .filter(|l| !l.starts_with("note: ") && !l.is_empty())
    {
        eprintln!("{PREFIX}: {file}: {line}");
        failed = true;
    }
    u8::from(failed)
}

fn list(root: &Path, site: Option<&Site>, row: &Catalog) -> u8 {
    if let Err(code) = shipped(root, row) {
        return code;
    }
    let name = row.name.as_str();
    let entries = catalog::index(PREFIX, root, site, name);
    if entries.is_empty() {
        return fail("the catalog holds no entries", 2);
    }
    for e in entries {
        if name == "shifts" {
            let text = fs::read_to_string(&e.file).unwrap_or_default();
            println!("{}", shift_line(&e.key, &text));
        } else {
            // A label says when to use it under its heading, which is what picks one.
            let about = if row.rule == "label" && e.description.is_empty() {
                opening(&fs::read_to_string(&e.file).unwrap_or_default())
            } else {
                e.description
            };
            println!(
                "{}\t{}\t{about}\t{}\t{}",
                e.key, e.title, e.source, e.replaced
            );
        }
    }
    0
}
