//! `ns export-support`: write one local support bundle of allowlisted fields, readable by its owner
//! only, under the state folder's support folder. Never uploaded or opened. Known sensitive fields
//! are omitted; this is not a complete sanitization. Exit 0 wrote the bundle, 1 usage, 2 refused.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::state_kind::StateKind;
use nightshift_domain::support_bundle::{policy_line, tokenize};
use nightshift_domain::watch_reason;
use nightshift_infra::rules_loader::{ingest, json_text};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{
    clock, lease, plugin, policy_view, rules_check, shift_records, state_dir, status, work_target,
    worker, write,
};

const USAGE: &str = include_str!("../../usage/export-support.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("export-support: {message}");
    code
}

fn canonical(p: &Path) -> String {
    fs::canonicalize(p).map_or_else(|_| String::new(), |c| c.display().to_string())
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// `armed: yes`, `no`, or `unusable` for a link, as each marker reads.
fn marker(out: &mut String, site: &Site, key: &str, label: &str, yes: &str, no: &str, links: bool) {
    let p = site.path(key).unwrap_or_default();
    let shown = if links && is_link(&p) {
        "unusable"
    } else if p.is_file() {
        yes
    } else {
        no
    };
    nightshift_domain::put!(out, "{label}: {shown}\n");
}

/// The plugin's name and version from its Claude Code manifest.
fn manifest() -> (String, String) {
    let file = plugin::root()
        .unwrap_or_default()
        .join(".claude-plugin/plugin.json");
    let doc = fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let get = |k: &str, d: &str| {
        doc.as_ref()
            .and_then(|v| v.get(k))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(d)
            .to_owned()
    };
    (get("name", "nightshift"), get("version", "unknown"))
}

/// `ns export-support [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    let mut project = super::default_project();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return fail("--project needs a value", 1);
                };
                project = v.into();
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
    }
    let Ok(host) = fs::canonicalize(&project) else {
        return fail(&format!("cannot cd to {}", project.display()), 1);
    };
    let linked = fs::symlink_metadata(host.join(".nightshift-link")).is_ok();
    let (workspace, link) = if linked {
        match workspace_root(&host) {
            Ok(w) => (w, "valid"),
            Err(_) => {
                return fail(
                    "invalid .nightshift-link — Nightshift will not guess a workspace",
                    2,
                )
            }
        }
    } else {
        (host.clone(), "absent")
    };
    if !workspace.join(".nightshift").is_dir() {
        return fail(&format!("no .nightshift/ at {}", workspace.display()), 2);
    }
    let site = match Site::open(&workspace, super::named_run()) {
        Ok(s) => s,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}"), 2),
    };
    let bundle = bundle(&site, &host, link);
    write_bundle(&site, &bundle.0, &bundle.1)
}

fn bundle(site: &Site, host: &Path, link: &str) -> (String, String) {
    let stamp = clock::utc_stamp();
    let home = std::env::var_os("HOME")
        .map(|h| canonical(Path::new(&h)))
        .unwrap_or_default();
    let ws = site.workspace().display().to_string();
    let target = work_target::work_target(site)
        .map(|t| canonical(&t))
        .unwrap_or_default();
    let (name, version) = manifest();
    let kind = state_dir::kind(site.workspace());
    let state = match kind {
        StateKind::Absent => "absent",
        StateKind::Legacy => "legacy",
        StateKind::Current => "current",
        StateKind::Future => "future",
        StateKind::Malformed => "malformed",
    };
    let uname = std::process::Command::new("uname")
        .arg("-s")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut out = format!(
        "Nightshift support bundle\nGenerated: {stamp}\n\n== plugin ==\nname: {name}\nversion: {version}\n\n== host ==\nuname: {uname}\nlink: {link}\n\n== state ==\nkind: {state}\n"
    );
    if matches!(kind, StateKind::Current | StateKind::Legacy) {
        if let Some(v) = state_dir::version_text(site) {
            nightshift_domain::put!(out, "version: {v}\n");
        }
    }
    out.push_str("\n== identities ==\n");
    let token = |p: &str| tokenize(p, &home, &ws, &target).unwrap_or_else(|| "omitted".to_owned());
    nightshift_domain::put!(out, "task: {}\n", token(&host.display().to_string()));
    nightshift_domain::put!(out, "workspace: {}\n", token(&ws));
    if target.is_empty() {
        out.push_str("work_target: unresolved\n");
    } else {
        nightshift_domain::put!(out, "work_target: {}\n", token(&target));
    }
    out.push_str("\n== markers ==\n");
    marker(&mut out, site, "armed", "armed", "yes", "no", true);
    marker(&mut out, site, "ended", "ended", "yes", "no", true);
    marker(&mut out, site, "stop", "stop", "yes", "no", false);
    marker(
        &mut out,
        site,
        "session-end",
        "session_end",
        "yes",
        "no",
        true,
    );
    marker(&mut out, site, "pulse", "shift_pulse", "yes", "no", true);
    marker(
        &mut out,
        site,
        "session",
        "session_record",
        "present",
        "absent",
        true,
    );
    lease_lines(&mut out, site);
    marker(
        &mut out,
        site,
        "watchman",
        "watchman_pidfile",
        "present",
        "absent",
        true,
    );
    rules_lines(&mut out, site);
    policy_lines(&mut out, site);
    evidence_lines(&mut out, site);
    out.push_str("\n== runtime log ==\nomitted\n\n== watchman reason ==\n");
    let code: String = site
        .path("watch-reason")
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|t| {
            t.lines()
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect()
        })
        .unwrap_or_default();
    if code.is_empty() {
        out.push_str("code: none\n");
    } else {
        nightshift_domain::put!(out, "code: {code}\nlabel: {}\n", watch_reason::label(&code));
    }
    (stamp, out)
}

fn lease_lines(out: &mut String, site: &Site) {
    let file = site.path("lease").unwrap_or_default();
    if fs::symlink_metadata(&file).is_err() {
        out.push_str("process_lease: absent\n");
        return;
    }
    match lease::load(site) {
        Some(l) => {
            let mode = if l.nonce.is_empty() {
                "interactive"
            } else {
                "recovered"
            };
            nightshift_domain::put!(
                out,
                "process_lease: valid\nlease_host: {}\nlease_generation: {}\nlease_mode: {mode}\n",
                l.host,
                l.generation
            );
        }
        None => out.push_str("process_lease: malformed\n"),
    }
}

fn rules_lines(out: &mut String, site: &Site) {
    let file = site.path("rules").unwrap_or_default();
    let (state, keys) = if !file.is_file() {
        ("missing", String::new())
    } else if ingest(&file).is_ok() {
        let keys: String = rules_check::keys(&file)
            .iter()
            .fold(String::new(), |mut s, k| {
                nightshift_domain::put!(s, "{k} ");
                s
            });
        ("valid", keys)
    } else {
        ("unreadable", String::new())
    };
    nightshift_domain::put!(out, "\n== rules ==\nvalidity: {state}\nkeys: {keys}\n");
}

fn policy_lines(out: &mut String, site: &Site) {
    let state = match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(_) => "valid",
        ShiftPolicy::Absent => "absent",
        ShiftPolicy::Malformed(_) => "malformed",
    };
    nightshift_domain::put!(out, "\n== resolved policy ==\nshift_policy: {state}\n");
    for s in policy_view::settings(site).0 {
        let text = if s.value.starts_with('"') {
            json_text(&s.value)
        } else {
            s.value.clone()
        };
        nightshift_domain::put!(
            out,
            "{}\n",
            policy_line(&s.name, &text, &s.source, &s.expiry)
        );
    }
}

fn evidence_lines(out: &mut String, site: &Site) {
    out.push_str("\n== evidence summary ==\n");
    nightshift_domain::put!(out, "{}\n", status::evidence_counts(site));
    nightshift_domain::put!(out, "liveness: {}\n", status::liveness(site));
    if let Some(idle) = status::idle_sentence(site) {
        nightshift_domain::put!(out, "{idle}\n");
    }
    let activity =
        shift_records::pulse_epoch(site).map_or_else(|| "none".to_owned(), |p| p.to_string());
    nightshift_domain::put!(out, "last activity: {activity}\n");
    nightshift_domain::put!(out, "last checkpoint: {}\n", worker::checkpoint_token(site));
    nightshift_domain::put!(out, "stall attempts: {}\n", status::stall_attempts(site));
    let caps = site.path("capabilities").unwrap_or_default();
    if state_dir::is_plain_file(&caps) {
        let n = fs::read_to_string(&caps)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("items").cloned())
            .map_or(0, |items| match items {
                serde_json::Value::Array(a) => a.len(),
                serde_json::Value::Object(o) => o.len(),
                serde_json::Value::String(s) => s.chars().count(),
                _ => 0,
            });
        nightshift_domain::put!(out, "inventory items: {n}\n");
    } else {
        out.push_str("inventory items: omitted\n");
    }
}

fn write_bundle(site: &Site, stamp: &str, text: &str) -> u8 {
    let Some(dir) = site.path("support") else {
        return fail("this layout keeps no support folder", 2);
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        return fail(&format!("cannot create {}: {e}", dir.display()), 2);
    }
    let dest = dir.join(format!("{stamp}.txt"));
    if let Err(e) = write::replace_private(&dest, text) {
        return fail(&format!("failed to write bundle: {e}"), 2);
    }
    println!("Support bundle: {}", dest.display());
    println!("Included: plugin version, markers, the resolved policy view, counts");
    println!("Omitted: scheduled.log, evidence ledger raw output, known sensitive fields, repository contents, diffs, transcripts, prompts, owner files, credentials, network, session identities, lease capabilities, capability inventory contents, policy files");
    println!("Known sensitive fields are omitted. Inspect the file before sharing. Never uploaded, attached, or opened automatically.");
    0
}
