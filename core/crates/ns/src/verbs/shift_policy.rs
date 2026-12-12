//! `ns shift-policy`: read and write the three policy files, and print the one resolved view.

use std::fs;
use std::path::PathBuf;

use nightshift_domain::policy::ShiftPolicy;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{workspace_root, LINK_FILE};

const USAGE: &str = include_str!("../../usage/shift-policy.txt");

const SUBCOMMANDS: &[&str] = &[
    "get",
    "set",
    "defaults-get",
    "defaults-set",
    "resolve",
    "migrate",
    "archive",
];

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

fn die(message: &str, code: u8) -> u8 {
    eprintln!("shift-policy: {message}");
    code
}

/// The parsed command line.
#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    command: Option<String>,
    table: bool,
    profile: Option<String>,
    hours: Option<String>,
    tooling: Option<String>,
    execution: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let mut parsed = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project"
            | "--from-json"
            | "--verificationProfile"
            | "--hours"
            | "--toolingPolicy"
            | "--execution" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(usage());
                };
                match arg {
                    "--project" => parsed.project = Some(PathBuf::from(value)),
                    "--verificationProfile" => parsed.profile = Some(value.clone()),
                    "--hours" => parsed.hours = Some(value.clone()),
                    "--toolingPolicy" => parsed.tooling = Some(value.clone()),
                    "--execution" => parsed.execution = Some(value.clone()),
                    _ => {}
                }
                i += 2;
            }
            "--json" | "--table" | "--dry-run" => {
                match arg {
                    "--table" => parsed.table = true,
                    "--json" => parsed.table = false,
                    _ => {}
                }
                i += 1;
            }
            "-h" | "--help" => return Err(usage()),
            command if SUBCOMMANDS.contains(&command) => {
                if parsed.command.is_some() {
                    return Err(usage());
                }
                parsed.command = Some(command.to_owned());
                i += 1;
            }
            other => {
                eprintln!("shift-policy: unknown argument: {other}");
                return Err(usage());
            }
        }
    }
    if parsed.command.is_none() {
        return Err(usage());
    }
    Ok(parsed)
}

pub fn run(args: &[String]) -> u8 {
    let parsed = match parse(args) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let project = parsed
        .project
        .clone()
        .unwrap_or_else(super::default_project);
    let Ok(host) = fs::canonicalize(&project) else {
        return die(&format!("cannot cd to {}", project.display()), 1);
    };
    let mut workspace = host.clone();
    if fs::symlink_metadata(host.join(LINK_FILE)).is_ok() {
        match workspace_root(&host) {
            Ok(root) => workspace = root,
            Err(_) => {
                return die(
                    "invalid .nightshift-link — Nightshift will not guess a workspace",
                    2,
                )
            }
        }
    }
    let site = match Site::open(&workspace, super::named_run()) {
        Ok(site) => site,
        Err(error) => return die(&error.to_string(), 2),
    };
    if parsed.command.as_deref() == Some("defaults-set") {
        return defaults_set(&site, &parsed);
    }
    match parsed.command.as_deref() {
        Some("get") => get(&site),
        Some("resolve") => resolve(&site, parsed.table),
        Some("defaults-get") => {
            println!("{}", read_defaults(&site).0.json());
            0
        }
        _ => die("this subcommand is not available in the native core yet", 2),
    }
}

fn get(site: &Site) -> u8 {
    let text = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    match ShiftPolicy::read(text.as_deref()) {
        ShiftPolicy::Absent => {
            println!("{{}}");
            3
        }
        ShiftPolicy::Malformed(reason) => die(&format!("invalid shift-policy.json: {reason}"), 2),
        ShiftPolicy::Ok(snapshot) => {
            println!("{}", snapshot.canonical());
            0
        }
    }
}

fn resolve(site: &Site, table: bool) -> u8 {
    use nightshift_domain::resolve::resolve as resolve_all;
    use nightshift_infra::decisions::ParkNotice;
    use nightshift_infra::rules_loader::{json_text, load, Strictness};

    let rules_file = site.path("rules").unwrap_or_default();
    let why = if rules_file.is_file() {
        match load(site, Strictness::Strict, &ParkNotice) {
            Ok(_) => None,
            Err(reason) if reason.is_empty() => Some("unreadable".to_owned()),
            Err(reason) => Some(reason),
        }
    } else {
        None
    };
    let rules = if rules_file.is_file() {
        load(site, Strictness::Lenient, &ParkNotice).ok()
    } else {
        None
    };
    let policy = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok());
    let policy = ShiftPolicy::read(policy.as_deref());
    let snapshot = match &policy {
        ShiftPolicy::Ok(snapshot) => Some(snapshot),
        _ => None,
    };
    let settings = resolve_all(rules.as_ref().map(|r| r.rows.as_slice()), snapshot);
    if table {
        for s in &settings {
            println!(
                "{}={} ({}, {})",
                s.name,
                json_text(&s.value),
                s.source,
                s.expiry
            );
        }
    } else {
        let mut map = serde_json::Map::new();
        for s in &settings {
            let value = serde_json::from_str(&s.value).unwrap_or(serde_json::Value::Null);
            map.insert(
                s.name.clone(),
                serde_json::json!({"value": value, "source": s.source, "expiry": s.expiry}),
            );
        }
        let view = serde_json::json!({"schemaVersion": 1, "settings": map});
        println!("{}", nightshift_domain::json::canonical(&view));
    }
    if let Some(why) = why {
        return die(
            &format!(
                "{} cannot be loaded: {why}; the values above are the built-ins",
                rules_file.display()
            ),
            5,
        );
    }
    0
}

struct RulesShift(Option<nightshift_infra::rules_loader::Rules>);

impl nightshift_domain::defaults::ShiftBlock for RulesShift {
    fn get(&self, key: &str) -> Option<String> {
        self.0.as_ref()?.get_in("shift", key)
    }
}

fn read_defaults(site: &Site) -> (nightshift_domain::defaults::Defaults, bool) {
    use nightshift_infra::decisions::ParkNotice;
    use nightshift_infra::rules_loader::{load, Strictness};
    let legacy = site
        .path("shift-defaults")
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok());
    let rules_file = site.path("rules").filter(|p| p.is_file());
    let rules = rules_file.map(|_| RulesShift(load(site, Strictness::Lenient, &ParkNotice).ok()));
    nightshift_domain::defaults::read(
        legacy.as_deref(),
        rules
            .as_ref()
            .map(|r| r as &dyn nightshift_domain::defaults::ShiftBlock),
    )
}

fn defaults_set(site: &Site, args: &Args) -> u8 {
    if !site.state().root().is_dir() {
        return die(
            &format!(
                "no .nightshift/ at {} — run setup first",
                site.workspace().display()
            ),
            2,
        );
    }
    if site
        .path("armed")
        .is_some_and(|a| fs::symlink_metadata(a).is_ok())
    {
        return die(
            "refuse to write the shift policy while the shift is armed — park the need",
            4,
        );
    }
    let mut d = read_defaults(site).0;
    if let Err(code) = apply_choices(args, &mut d) {
        return code;
    }
    write_shift_block(site, &d)
}

/// The choices the command line names, checked, over the remembered ones.
fn apply_choices(args: &Args, d: &mut nightshift_domain::defaults::Defaults) -> Result<(), u8> {
    let choose =
        |value: &Option<String>, allowed: &[&str], message: &str| -> Result<Option<String>, u8> {
            match value.as_deref().filter(|v| !v.is_empty()) {
                None => Ok(None),
                Some(v) if allowed.contains(&v) => Ok(Some(format!("\"{v}\""))),
                Some(_) => Err(die(message, 2)),
            }
        };
    if let Some(v) = choose(
        &args.profile,
        &["fast", "balanced", "strict", "custom"],
        "verificationProfile must be fast, balanced, strict, or custom",
    )? {
        d.profile = v;
    }
    match args.hours.as_deref().filter(|v| !v.is_empty()) {
        None => {}
        Some(h) if h == "null" || h.bytes().all(|b| b.is_ascii_digit()) => {
            h.clone_into(&mut d.hours);
        }
        Some(_) => return Err(die("hours must be a whole number of hours or null", 2)),
    }
    if let Some(v) = choose(
        &args.tooling,
        &["existing-tools", "review-missing", "auto-add"],
        "toolingPolicy must be existing-tools, review-missing, or auto-add",
    )? {
        d.tooling = v;
    }
    if let Some(v) = choose(
        &args.execution,
        &["review-first", "run-direct"],
        "execution must be review-first or run-direct",
    )? {
        d.execution = v;
    }
    Ok(())
}

/// Set the choices in the shift block of `rules.json`, every other key kept, sorted and indented.
fn write_shift_block(site: &Site, d: &nightshift_domain::defaults::Defaults) -> u8 {
    let rules_file = site.path("rules").unwrap_or_default();
    if !rules_file.is_file() {
        return die(
            &format!(
                "no owner rules file at {} — run setup first",
                rules_file.display()
            ),
            2,
        );
    }
    let Ok(text) = fs::read_to_string(&rules_file) else {
        return die("cannot write the shift block", 2);
    };
    let Ok(serde_json::Value::Object(mut doc)) = serde_json::from_str::<serde_json::Value>(&text)
    else {
        return die("cannot write the shift block", 2);
    };
    let block = doc
        .entry("shift")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(block) = block.as_object_mut() else {
        return die("cannot write the shift block", 2);
    };
    for (key, value) in [
        ("verificationProfile", &d.profile),
        ("hours", &d.hours),
        ("execution", &d.execution),
        ("toolingPolicy", &d.tooling),
    ] {
        block.insert(
            key.to_owned(),
            serde_json::from_str(value).unwrap_or(serde_json::Value::Null),
        );
    }
    let next = nightshift_domain::json::pretty(&serde_json::Value::Object(doc)) + "\n";
    if nightshift_domain::rules::scan(&next).is_err() {
        return die("the updated owner file would not load", 2);
    }
    if nightshift_infra::write::replace(&rules_file, &next).is_err() {
        return die(&format!("cannot write {}", rules_file.display()), 2);
    }
    println!("{}", rules_file.display());
    0
}
