//! `ns catalog-index`: what a catalog holds, one line per entry, from the shipped entries, the
//! project and user folders and the folders the rules name. `--template` prints the template in
//! force, `--check-draft FILE` checks what code reads in one draft, `--path KEY` prints the file
//! in force for one key. Reads and decides nothing else. Exit 0 listed, 1 usage or a draft that
//! fails its check, 2 no catalog, no such key, or a template that is not a file.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{problems, shift_line};
use nightshift_infra::catalog;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;

const USAGE: &str = include_str!("../../usage/catalog-index.txt");
const PREFIX: &str = "catalog-index";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{PREFIX}: {message}");
    code
}

enum Mode {
    List,
    Template,
    Check(String),
    Path(String),
}

/// `ns catalog-index [--plugin-root DIR] [--catalog NAME] [--project DIR] [--template |
/// --check-draft FILE | --path KEY]`.
pub fn run(args: &[String]) -> u8 {
    let (mut root, mut name, mut project, mut mode): (Option<PathBuf>, String, String, Mode) =
        (None, "shifts".to_owned(), String::new(), Mode::List);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--template" => {
                mode = Mode::Template;
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            "--plugin-root" | "--catalog" | "--project" | "--check-draft" | "--path" => {}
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
            _ => mode = Mode::Path(v.clone()),
        }
        i += 2;
    }
    let root = root
        .or_else(nightshift_infra::plugin::root)
        .unwrap_or_default();
    let root = if root.is_dir() {
        fs::canonicalize(&root).unwrap_or(root)
    } else {
        root
    };
    let Some(row) = catalog::row(&name) else {
        return fail(&format!("unknown catalog: {name}"), 1);
    };
    let site = (!project.is_empty())
        .then(|| Site::open(Path::new(&project), super::named_run()).ok())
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
        Mode::Path(key) => {
            if !root.join(&row.shipped).is_dir() {
                return fail(
                    &format!("no catalog at {}", root.join(&row.shipped).display()),
                    2,
                );
            }
            match catalog::file(PREFIX, &root, site.as_ref(), &name, &key) {
                Some(f) => {
                    println!("{}", f.display());
                    0
                }
                None => fail(&format!("{name} holds no entry {key}"), 2),
            }
        }
        Mode::List => list(&root, site.as_ref(), &name, &row.shipped),
    }
}

/// Check one draft: notes on stdout, problems on stderr.
fn check(file: &str, rule: &str) -> u8 {
    let path = Path::new(file);
    let text = if path.is_file() {
        fs::read_to_string(path).unwrap_or_default()
    } else {
        String::new()
    };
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

fn list(root: &Path, site: Option<&Site>, name: &str, shipped: &str) -> u8 {
    if !root.join(shipped).is_dir() {
        return fail(
            &format!("no catalog at {}", root.join(shipped).display()),
            2,
        );
    }
    let entries = catalog::index(PREFIX, root, site, name);
    if entries.is_empty() {
        return fail("the catalog holds no entries", 2);
    }
    for e in entries {
        if name == "shifts" {
            let text = fs::read_to_string(&e.file).unwrap_or_default();
            println!("{}", shift_line(&e.key, &text));
        } else {
            println!(
                "{}\t{}\t{}\t{}\t{}",
                e.key, e.title, e.description, e.source, e.replaced
            );
        }
    }
    0
}
