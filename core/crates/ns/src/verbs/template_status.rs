//! `ns template-status`: whether the owner's own templates still match the plugin files they
//! began as. Nothing is ever rewritten.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::digest_bytes;
use nightshift_domain::resolve::resolve;
use nightshift_infra::decisions::ParkNotice;
use nightshift_infra::plugin;
use nightshift_infra::rules_loader::{json_text, load, Strictness};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/template-status.txt");
const MARKER: &str = "<!-- nightshift-template: ";

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// The digest of a file with carriage returns taken out.
fn digest(path: &Path) -> Option<String> {
    let bytes: Vec<u8> = fs::read(path)
        .ok()?
        .into_iter()
        .filter(|b| *b != b'\r')
        .collect();
    Some(digest_bytes(&bytes))
}

pub fn run(args: &[String]) -> u8 {
    let mut project = super::default_project();
    let mut stamp: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    return usage();
                };
                project = PathBuf::from(value);
                i += 2;
            }
            "stamp" => {
                let Some(value) = args.get(i + 1) else {
                    return usage();
                };
                stamp = Some(value.clone());
                i += 2;
            }
            "check" => i += 1,
            "-h" | "--help" => return usage(),
            other => {
                eprintln!("template-status: unknown argument: {other}");
                return usage();
            }
        }
    }
    let Some(root) = plugin::root() else {
        eprintln!("template-status: the plugin folder cannot be found");
        return 1;
    };
    if let Some(rel) = stamp {
        if rel.starts_with('/') || rel.contains("..") {
            eprintln!("template-status: {rel} is not a path under the plugin root");
            return 1;
        }
        let Some(sum) = root
            .join(&rel)
            .is_file()
            .then(|| digest(&root.join(&rel)))
            .flatten()
        else {
            eprintln!("template-status: the plugin has no {rel}");
            return 1;
        };
        println!("{MARKER}{rel} {} {sum} -->", plugin::version(&root, None));
        return 0;
    }
    let Ok(workspace) = workspace_root(&project) else {
        eprintln!(
            "template-status: no Nightshift workspace at {}",
            project.display()
        );
        return 1;
    };
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        eprintln!(
            "template-status: cannot resolve the settings of {}",
            workspace.display()
        );
        return 1;
    };
    let rules = load(&site, Strictness::Lenient, &ParkNotice).ok();
    let policy = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    let policy = ShiftPolicy::read(policy.as_deref());
    let snapshot = if let ShiftPolicy::Ok(s) = &policy {
        Some(s)
    } else {
        None
    };
    for setting in resolve(rules.as_ref().map(|r| r.rows.as_slice()), snapshot) {
        let key = setting.name.as_str();
        let is_template = key.ends_with("templatePath")
            || key.ends_with("TemplatePath")
            || (key.starts_with("catalogs.") && key.ends_with(".template"));
        let value = json_text(&setting.value);
        if is_template && !value.is_empty() {
            report(&workspace, &root, &workspace.join(&value), key);
        }
    }
    0
}

fn report(workspace: &Path, root: &Path, file: &Path, setting: &str) {
    let shown = file
        .strip_prefix(workspace)
        .map_or_else(|_| file.display().to_string(), |p| p.display().to_string());
    if !file.is_file() {
        println!("missing   {shown} (named by {setting} but not there)");
        return;
    }
    let first = fs::read_to_string(file)
        .ok()
        .and_then(|t| t.lines().next().map(str::to_owned))
        .unwrap_or_default();
    let first = first.trim_end_matches('\r');
    let Some(rest) = first
        .strip_prefix(MARKER)
        .and_then(|r| r.strip_suffix(" -->"))
    else {
        println!("unmarked  {shown} (no marker: not copied from a plugin file, or copied before markers)");
        return;
    };
    let (rel, rest) = rest.split_once(' ').unwrap_or((rest, rest));
    let (version, sum) = rest.split_once(' ').unwrap_or((rest, rest));
    let source = root.join(rel);
    if !source.is_file() {
        println!("gone      {shown} (from {rel} {version}; the plugin no longer ships it)");
    } else if digest(&source).as_deref() == Some(sum) {
        println!("current   {shown} (from {rel} {version})");
    } else {
        let now = plugin::version(root, None);
        println!("behind    {shown} (from {rel} {version}; the plugin's file has changed since; plugin {now})");
    }
}
