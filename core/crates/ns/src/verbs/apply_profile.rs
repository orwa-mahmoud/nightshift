//! `ns apply-profile`: preview, or with `--apply` copy, a shipped local rules profile into the
//! owner's rules file, and for a version-2 profile its remembered choices and its `## Gates` block.
//! Writes only while unarmed. Exit 0 previewed or applied, 1 usage, 2 refused.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::apply_profile::{
    check, denies_questions, gates_body, proposed, rewrite_gates, shift_base, with_shift, Mode,
};
use nightshift_infra::rules_loader::ingest;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{plugin, write};
use serde_json::{Map, Value};

const USAGE: &str = include_str!("../../usage/apply-profile.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("apply-profile: {message}");
    code
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// jq's string interpolation of a value: a string as itself, anything else as JSON.
fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "null".to_owned(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn list(profiles: &Path) -> u8 {
    println!("Nightshift rule profiles (local copies, not a subscription)");
    let mut files: Vec<PathBuf> = fs::read_dir(profiles)
        .map(|e| {
            e.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for f in files {
        let p = read_json(&f).unwrap_or(Value::Null);
        println!(
            "  {}  risk={}  v{}  {}",
            shown(p.get("name")),
            shown(p.get("risk")),
            shown(p.get("version")),
            shown(p.get("use"))
        );
    }
    0
}

struct Ask {
    project: PathBuf,
    profile: String,
    mode: String,
    apply: bool,
    list: bool,
}

fn parse(args: &[String]) -> Result<Ask, u8> {
    let mut ask = Ask {
        project: super::default_project(),
        profile: String::new(),
        mode: String::new(),
        apply: false,
        list: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--profile" | "--mode") => {
                let v = args.get(i + 1).ok_or(1u8)?;
                match a {
                    "--project" => ask.project = v.into(),
                    "--profile" => v.clone_into(&mut ask.profile),
                    _ => v.clone_into(&mut ask.mode),
                }
                i += 2;
            }
            "--apply" => {
                ask.apply = true;
                i += 1;
            }
            "--list" => {
                ask.list = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 1)),
        }
    }
    Ok(ask)
}

/// `ns apply-profile [--project DIR] --list | --profile NAME --mode replace|fill [--apply]`.
pub fn run(args: &[String]) -> u8 {
    let ask = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let Ok(host) = fs::canonicalize(&ask.project) else {
        return fail(&format!("cannot cd to {}", ask.project.display()), 1);
    };
    let workspace = if fs::symlink_metadata(host.join(".nightshift-link")).is_ok() {
        let Ok(w) = workspace_root(&host) else {
            return fail("invalid .nightshift-link", 2);
        };
        w
    } else {
        host
    };
    let root = plugin::root().unwrap_or_default();
    let profiles = root.join("config/profiles");
    if ask.list {
        return list(&profiles);
    }
    let mode = match ask.mode.as_str() {
        "replace" => Mode::Replace,
        "fill" => Mode::Fill,
        _ => return fail("--mode must be replace or fill", 1),
    };
    let name_ok = !ask.profile.is_empty()
        && ask
            .profile
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    let src = profiles.join(format!("{}.json", ask.profile));
    if !name_ok || !src.is_file() {
        return fail(&format!("unknown profile {}", ask.profile), 1);
    }
    let profile = read_json(&src).unwrap_or(Value::Null);
    let schema =
        read_json(&root.join("config/nightshift-rules.schema.json")).unwrap_or(Value::Null);
    if let Err(why) = check(&profile, &schema) {
        return fail(&why, 2);
    }
    if !workspace.join(".nightshift").is_dir() {
        return fail("no .nightshift/ — run setup first", 2);
    }
    let site = match Site::open(&workspace, super::named_run()) {
        Ok(s) => s,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}"), 2),
    };
    apply(&site, &root, &profile, mode, ask.apply)
}

fn apply(site: &Site, root: &Path, profile: &Value, mode: Mode, write_it: bool) -> u8 {
    let rules_file = site.path("rules").unwrap_or_default();
    let punch = site.path("punch-list").unwrap_or_default();
    if write_it && site.path("armed").is_some_and(|a| a.is_file()) {
        return fail("refuse to write rules while the shift is armed", 2);
    }
    let gates = profile.get("gates").filter(|g| g.is_object());
    if write_it && gates.is_some() {
        if !punch.is_file() {
            return fail("no punch-list.md — run setup first", 2);
        }
        if !fs::read_to_string(&punch).is_ok_and(|t| t.lines().any(|l| l == "## Gates")) {
            return fail("punch-list.md has no \"## Gates\" heading", 2);
        }
    }
    let current_doc = rules_file
        .is_file()
        .then(|| read_json(&rules_file))
        .flatten();
    let current: Map<String, Value> = current_doc
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let template =
        read_json(&root.join("config/nightshift-rules-template.json")).unwrap_or(Value::Null);
    let mut next = proposed(&current, profile, &template, mode);
    if !denies_questions(&next) {
        return fail(
            "proposed rules lack an explicit native question policy — re-run setup first",
            2,
        );
    }
    if profile.get("shiftDefaults").is_some_and(Value::is_object) {
        let defaults = site.path("shift-defaults").and_then(|p| read_json(&p));
        let base = shift_base(current_doc.as_ref(), defaults.as_ref());
        next = with_shift(next, &base, profile);
    }
    let next = Value::Object(next);
    println!("Profile: {}", shown(profile.get("name")));
    println!("Risk:    {}", shown(profile.get("risk")));
    println!("Use:     {}", shown(profile.get("use")));
    println!(
        "Mode:    {}",
        if mode == Mode::Fill {
            "fill"
        } else {
            "replace"
        }
    );
    println!("Rules the profile sets:");
    for (k, v) in profile["rules"].as_object().into_iter().flatten() {
        println!("  {k}={v}");
    }
    let pretty = nightshift_domain::json::pretty(&next);
    println!("\nProposed rules.json\n{pretty}");
    let body = gates.map(gates_body);
    if let Some(b) = &body {
        println!("\nProposed ## Gates block\n{b}");
    }
    if !write_it {
        println!("\nDry run. Re-run with --apply after explicit confirmation.");
        return 0;
    }
    let ns = site.workspace().join(".nightshift");
    let tmp = ns.join(format!(".rules.json.{}", std::process::id()));
    if let Err(e) = fs::write(&tmp, format!("{pretty}\n")) {
        return fail(&format!("cannot write {}: {e}", tmp.display()), 2);
    }
    if let Err(why) = ingest(&tmp) {
        if let Err(e) = write::drop_path(&tmp) {
            eprintln!("apply-profile: {} was not removed: {e}", tmp.display());
        }
        return fail(
            &format!(
                "the updated owner file would not load ({why}); {} is unchanged",
                rules_file.display()
            ),
            2,
        );
    }
    if let Err(e) = fs::rename(&tmp, &rules_file) {
        return fail(&format!("cannot replace {}: {e}", rules_file.display()), 2);
    }
    println!("Wrote {}", rules_file.display());
    if let Some(b) = body {
        let text = fs::read_to_string(&punch).unwrap_or_default();
        let Some(out) = rewrite_gates(&text, &b) else {
            return fail("punch-list.md has no \"## Gates\" heading", 2);
        };
        if let Err(e) = write::replace(&punch, &out) {
            return fail(&format!("cannot write {}: {e}", punch.display()), 2);
        }
        println!("Wrote {}", punch.display());
    }
    0
}
