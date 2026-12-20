//! The rules file as Doctor reads it: each knob it reports, and the settings it finds wrong.

use std::fs;
use std::path::Path;

use nightshift_domain::resolve::GROUP_KEYS;
use nightshift_domain::rules::{Kind, Row};
use nightshift_domain::state_kind::StateKind;

use super::{is_link, Act, Origin, Report};
use crate::rules_loader::{ingest, Rules};
use crate::site::Site;
use crate::state_dir::kind;
use crate::{ask_owner, catalog, host_checks, hosts, rules_check, shift_records};

/// A group setting as the rules facts print it: its JSON text, a string array, or `null`.
fn group_value(rows: &[Row], c: &str, rest: &str) -> Option<String> {
    let row = rows
        .iter()
        .find(|r| r.p1 == c && r.p2 == rest && r.p3.is_empty())?;
    Some(match row.kind {
        Kind::String | Kind::Number | Kind::Bool | Kind::Json => row.value.clone(),
        Kind::Null | Kind::Object => "null".to_owned(),
        Kind::Array => {
            let items: Vec<&Row> = rows
                .iter()
                .filter(|r| r.p1 == c && r.p2 == rest && !r.p3.is_empty())
                .collect();
            if items.iter().all(|r| r.kind == Kind::String) {
                let values: Vec<&str> = items.iter().map(|r| r.value.as_str()).collect();
                format!("[{}]", values.join(","))
            } else {
                "null".to_owned()
            }
        }
    })
}

/// The rules file: whether it reads, the watchman's settings, the ask tools, the evidence and
/// catalog settings, and settings an earlier version kept elsewhere.
pub(super) fn rules(r: &mut Report, site: &Site, origin: &Origin) {
    let file = site.path("rules").unwrap_or_default();
    if !file.is_file() {
        r.broken("rules.json is missing — watchman will refuse to arm");
        r.act(
            Act::Confirm,
            "re-run setup and accept the shipped rules template",
        );
        return;
    }
    let rows = match ingest(&file) {
        Ok(rows) => rows,
        Err(_) if kind(site.workspace()) == StateKind::Legacy => {
            // The move rewrites them, and is offered already: they are not for the owner to mend.
            r.fact(
                "rules.json holds an earlier version's settings; the migration carries them over",
            );
            return;
        }
        Err(why) => {
            if why.is_empty() {
                r.broken("rules.json is unreadable or not a JSON object");
            } else {
                r.broken(format!(
                    "rules.json is unreadable or not a JSON object ({why})"
                ));
            }
            r.act(
                Act::Confirm,
                format!(
                    "fix {} or re-run setup — never half-apply a broken file",
                    file.display()
                ),
            );
            r.say(
                format!("The project's settings cannot be read, so no shift can start: {} is not valid JSON.", site.name("rules")),
                "Correct the file by hand, or run Nightshift's setup again for this project.",
            );
            return;
        }
    };
    r.fact("rules.json is a JSON object");
    let wm = rules_check::rule(site, "watchMinutes", None);
    if !wm.is_empty() && wm.bytes().all(|b| b.is_ascii_digit()) {
        r.fact(format!("watchMinutes {wm}"));
    } else {
        r.warn("watchMinutes missing or not a whole number");
        r.act(
            Act::Confirm,
            "restore watchMinutes from the shipped template (10, or 0 to disarm)",
        );
    }
    ask_owner_lines(r, site, origin);
    loop_guard_lines(r, site);
    coordinator_lines(r, site);
    watch_settings(r, site);
    for tool in ["AskUserQuestion", "request_user_input", "AskQuestion"] {
        match rules_check::tool_state(&file, tool) {
            "allow" => r.fact(format!(
                "toolDeny.{tool} explicitly allows the question tool"
            )),
            "deny" => r.fact(format!(
                "toolDeny.{tool} explicitly denies the question tool"
            )),
            state => {
                r.warn(format!(
                    "toolDeny.{tool} is {state} — question behavior has no explicit policy"
                ));
                r.act(Act::Confirm, format!("re-run setup and review the shipped {tool} entry (non-empty denies; empty allows)"));
            }
        }
    }
    evidence_settings(r, &rows, &file);
    legacy_catalogs(r, site, &rows, &file);
}

/// The revival settings the watchman refuses to arm without.
fn watch_settings(r: &mut Report, site: &Site) {
    for key in rules_check::empty_watch_settings(site) {
        r.warn(format!("{key} is empty — watchman will refuse to arm"));
        r.act(
            Act::Confirm,
            format!("restore {key} from the shipped template"),
        );
    }
}

/// Where the coordinator stands on its fallback, when it has moved or left a destination alone.
/// A shift on the owner's own selection with nothing cooling adds no line.
fn coordinator_lines(r: &mut Report, site: &Site) {
    if let Some(entry) = crate::coordinator::entry_in_use(site) {
        r.fact(format!(
            "coordinator runs on fallback entry {} of agents.coordinator.fallback",
            entry + 1
        ));
    }
    for (key, until) in crate::coordinator::cooled(site) {
        let when = crate::clock::local_time(until, crate::clock::Precision::Minute)
            .unwrap_or_else(|| until.to_string());
        r.fact(format!(
            "coordinator destination {key} kept failing and is left alone until {when}"
        ));
    }
}

/// What the loop guard cannot see on the host that runs the shift, and its thresholds when the
/// rules change them. A shift on a host with nothing missing, under the shipped thresholds, adds
/// no line.
fn loop_guard_lines(r: &mut Report, site: &Site) {
    let (warn, stop) = (
        crate::loop_guard::warn_at(site),
        crate::loop_guard::stop_at(site),
    );
    if (warn, stop)
        != (
            nightshift_domain::loop_guard::DEFAULT_WARN_AT,
            nightshift_domain::loop_guard::DEFAULT_STOP_AT,
        )
    {
        let word = |n: u32| {
            if n == 0 {
                "off".to_owned()
            } else {
                format!("at {n}")
            }
        };
        r.fact(format!(
            "loopGuard warns {}, refuses once {}",
            word(warn),
            word(stop)
        ));
    }
    let session = site.path("session").unwrap_or_default();
    if !session.is_file() || is_link(&session) {
        return;
    }
    let host = shift_records::session_host(site);
    let title = hosts::field(&host, "TITLE").unwrap_or_default();
    for gap in crate::loop_guard::gaps(&host) {
        r.fact(format!("loopGuard ({title}): {gap}"));
    }
}

fn ask_owner_lines(r: &mut Report, site: &Site, origin: &Origin) {
    if !ask_owner::enabled(site) {
        r.fact("askOwner off");
        return;
    }
    r.fact(format!("askOwner on (wait {} min)", ask_owner::wait(site)));
    let mut names: Vec<String> = hosts::names().into_iter().map(str::to_owned).collect();
    let session = site.path("session").unwrap_or_default();
    if session.is_file() && !is_link(&session) {
        let host = shift_records::session_host(site);
        names.retain(|h| *h == host);
    }
    for h in names.iter().filter(|h| host_checks::reads_owner_ping(h)) {
        let title = hosts::field(h, "TITLE").unwrap_or_default();
        let gaps = host_checks::owner_ping_gaps(h, &origin.host);
        if gaps.is_empty() {
            r.fact(format!("askOwner phone ({title}): Remote Control at startup and push notifications are set"));
        }
        for gap in gaps {
            r.fact(format!("askOwner phone ({title}): {gap}"));
        }
    }
}

/// What an evidence or catalog setting must be: `(accepted, what it must be, what to set)`.
fn evidence_rule(name: &str, val: &str) -> Option<(bool, &'static str, &'static str)> {
    Some(match name {
        "receipts.evidence.fileMap"
        | "receipts.evidence.architecture"
        | "receipts.evidence.review" => (
            matches!(val, "\"off\"" | "\"on\""),
            "must be off or on",
            "\"off\" or \"on\"",
        ),
        "receipts.evidence.default" => (
            val.starts_with('"'),
            "must be text",
            "the evidence every item should carry, or \"\",",
        ),
        "receipts.evidence.check" => (
            matches!(val, "\"off\"" | "\"report\"" | "\"block\""),
            "must be off, report, or block",
            "\"off\", \"report\", or \"block\"",
        ),
        "receipts.evidence.unavailable" => (
            matches!(val, "\"\"" | "\"hold\"" | "\"park\"" | "\"note\""),
            "must be hold, park, note, or empty",
            "\"hold\", \"park\", \"note\", or \"\"",
        ),
        n if n.starts_with("catalogs.") && n.rsplit('.').next() == Some("template") => (
            val.starts_with('"'),
            "must be text",
            "a template path, or \"\",",
        ),
        n if n.starts_with("catalogs.") && n.rsplit('.').next() == Some("paths") => (
            val.starts_with('['),
            "must be a list of folders",
            "a list of folders, or [],",
        ),
        _ => return None,
    })
}

fn evidence_settings(r: &mut Report, rows: &[Row], file: &Path) {
    for name in GROUP_KEYS {
        let (c, rest) = name.split_once('.').unwrap_or((name, ""));
        let Some(val) = group_value(rows, c, rest) else {
            continue;
        };
        let Some((ok, must, fix)) = evidence_rule(name, &val) else {
            continue;
        };
        if !ok {
            r.warn(format!("rules.json {name} is {val}; it {must}"));
            r.act(
                Act::Confirm,
                format!("set {name} to {fix} in {}", file.display()),
            );
        }
    }
}

fn legacy_catalogs(r: &mut Report, site: &Site, rows: &[Row], file: &Path) {
    let rules = Rules {
        rows: rows.to_vec(),
    };
    for name in catalog::names() {
        let Some(c) = catalog::row(&name) else {
            continue;
        };
        for (field, legacy) in [("paths", &c.legacy_paths), ("template", &c.legacy_template)] {
            if legacy.is_empty() {
                continue;
            }
            let (block, key) = legacy.split_once('.').unwrap_or((legacy, ""));
            let val = rules.get_in(block, key).unwrap_or_default();
            if matches!(val.as_str(), "" | "null" | "[]" | "\"\"") {
                continue;
            }
            r.warn(format!(
                "rules.json {legacy} is read as catalogs.{name}.{field}"
            ));
            r.act(
                Act::Confirm,
                format!(
                    "move {legacy} to catalogs.{name}.{field} in {}",
                    file.display()
                ),
            );
        }
        if c.legacy_project.is_empty() {
            continue;
        }
        let Some(dir) = site.path(&c.legacy_project).filter(|d| d.is_dir()) else {
            continue;
        };
        let has_md = fs::read_dir(&dir).is_ok_and(|e| {
            e.filter_map(Result::ok).any(|e| {
                e.path().extension().is_some_and(|x| x == "md")
                    && !e.file_name().to_string_lossy().starts_with('.')
            })
        });
        if has_md {
            r.warn(format!(
                "{} is read as the {name} catalog's project folder",
                dir.display()
            ));
            r.act(
                Act::Confirm,
                format!(
                    "move its entries to {}",
                    site.path(&format!("catalog-{name}"))
                        .unwrap_or_default()
                        .display()
                ),
            );
        }
    }
}
