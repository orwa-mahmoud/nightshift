//! The rules file as Doctor reads it: each knob it reports, and the settings it finds wrong.

use crate::record::said::said;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::resolve::GROUP_KEYS;
use nightshift_domain::rules::{Kind, Row};
use nightshift_domain::state_kind::StateKind;

use super::{Act, Listed, Origin, Report, Said};
use crate::crew::tool_selection;
use crate::crew::tool_selection::Flaw;
use crate::host::host_checks;
use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::kind;
use crate::rules::ask_owner;
use crate::rules::catalog;
use crate::rules::rules_check;
use crate::rules::rules_loader::{ingest, Rules};
use crate::shift::shift_records;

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
/// catalog settings, the tool selection, and settings an earlier version kept elsewhere.
pub(super) fn rules(r: &mut Report, site: &Site, origin: &Origin) {
    let file = site.path("rules").unwrap_or_default();
    let Some(rows) = readable(r, site, &file) else {
        return;
    };
    r.fact(said!("rulesRead", "rules.json is a JSON object"));
    let wm = rules_check::rule(site, "watchMinutes", None);
    if nightshift_domain::words::is_digits(&wm) {
        r.fact(said!("watchMinutes", "watchMinutes {count}", count = wm));
    } else {
        r.warn(said!(
            "watchMinutesWrong",
            "watchMinutes missing or not a whole number"
        ));
        r.act(
            Act::Confirm,
            said!(
                "watchMinutesWrong",
                "restore watchMinutes from the shipped template (10, or 0 to disarm)"
            ),
        );
    }
    ask_owner_lines(r, site, origin);
    loop_guard_lines(r, site);
    coordinator_lines(r, site);
    watch_settings(r, site);
    question_tools(r, &file);
    evidence_settings(r, &rows, &file);
    tool_selection_lines(r, &rows, &file);
    legacy_catalogs(r, site, &rows, &file);
}

/// The rules file's rows, or what keeps them from being read.
fn readable(r: &mut Report, site: &Site, file: &Path) -> Option<Vec<Row>> {
    if !file.holds_file() {
        r.broken(said!(
            "rulesMissing",
            "rules.json is missing — watchman will refuse to arm"
        ));
        r.act(
            Act::Confirm,
            said!(
                "rulesMissing",
                "re-run setup and accept the shipped rules template"
            ),
        );
        return None;
    }
    match ingest(file) {
        Ok(rows) => Some(rows),
        Err(_) if kind(site.workspace()) == StateKind::Legacy => {
            // The move rewrites them, and is offered already: they are not for the owner to mend.
            r.fact(said!(
                "rulesEarlier",
                "rules.json holds an earlier version's settings; the migration carries them over"
            ));
            None
        }
        Err(why) => {
            if why.is_empty() {
                r.broken(said!(
                    "rulesUnreadable",
                    "rules.json is unreadable or not a JSON object"
                ));
            } else {
                r.broken(said!(
                    "rulesUnreadableWhy",
                    "rules.json is unreadable or not a JSON object ({why})",
                    why = why
                ));
            }
            r.act(
                Act::Confirm,
                said!(
                    "rulesUnreadable",
                    "fix {path} or re-run setup — never half-apply a broken file",
                    path = file.display()
                ),
            );
            r.say(
                said!(
                    "settingsUnreadable",
                    "The project's settings cannot be read, so no shift can start: {path} is not valid JSON.",
                    path = site.name("rules")
                ),
                Some(said!(
                    "settingsUnreadable",
                    "Correct the file by hand, or run Nightshift's setup again for this project."
                )),
            );
            None
        }
    }
}

/// Whether each question tool has an explicit policy.
fn question_tools(r: &mut Report, file: &Path) {
    for tool in ["AskUserQuestion", "request_user_input", "AskQuestion"] {
        match rules_check::tool_state(file, tool) {
            "allow" => r.fact(said!(
                "questionToolAllowed",
                "toolDeny.{tool} explicitly allows the question tool",
                tool = tool
            )),
            "deny" => r.fact(said!(
                "questionToolDenied",
                "toolDeny.{tool} explicitly denies the question tool",
                tool = tool
            )),
            state => {
                r.warn(said!(
                    "questionToolUnset",
                    "toolDeny.{tool} is {state} — question behavior has no explicit policy",
                    tool = tool,
                    state = state
                ));
                r.act(
                    Act::Confirm,
                    said!(
                        "questionToolUnset",
                        "re-run setup and review the shipped {tool} entry (non-empty denies; empty allows)",
                        tool = tool
                    ),
                );
            }
        }
    }
}

/// The revival settings the watchman refuses to arm without.
fn watch_settings(r: &mut Report, site: &Site) {
    for key in rules_check::empty_watch_settings(site) {
        r.warn(said!(
            "watchSettingEmpty",
            "{setting} is empty — watchman will refuse to arm",
            setting = key
        ));
        r.act(
            Act::Confirm,
            said!(
                "watchSettingEmpty",
                "restore {setting} from the shipped template",
                setting = key
            ),
        );
    }
}

/// Where the coordinator stands on its fallback, when it has moved or left a destination alone.
/// A shift on the owner's own selection with nothing cooling adds no line.
fn coordinator_lines(r: &mut Report, site: &Site) {
    if let Some(entry) = crate::crew::coordinator::entry_in_use(site) {
        r.fact(said!(
            "coordinatorFallback",
            "coordinator runs on fallback entry {count} of agents.coordinator.fallback",
            count = entry + 1
        ));
    }
    for (key, until) in crate::crew::coordinator::cooled(site) {
        let when = crate::system::clock::local_time(until, crate::system::clock::Precision::Minute)
            .unwrap_or_else(|| until.to_string());
        r.fact(said!(
            "coordinatorCooling",
            "coordinator destination {destination} kept failing and is left alone until {time}",
            destination = key,
            time = when
        ));
    }
}

/// What the loop guard cannot see on the host that runs the shift, and its thresholds when the
/// rules change them. A shift on a host with nothing missing, under the shipped thresholds, adds
/// no line.
fn loop_guard_lines(r: &mut Report, site: &Site) {
    let (warn, stop) = (
        crate::host::loop_guard::warn_at(site),
        crate::host::loop_guard::stop_at(site),
    );
    if (warn, stop)
        != (
            nightshift_domain::loop_guard::DEFAULT_WARN_AT,
            nightshift_domain::loop_guard::DEFAULT_STOP_AT,
        )
    {
        let word = |n: u32| {
            if n == 0 {
                said!("loopGuardOff", "off")
            } else {
                said!("loopGuardAt", "at {count}", count = n)
            }
        };
        r.fact(said!(
            "loopGuard",
            "loopGuard warns {warn}, refuses once {stop}",
            warn = word(warn),
            stop = word(stop)
        ));
    }
    let session = site.path("session").unwrap_or_default();
    if !session.holds_file() || session.is_link() {
        return;
    }
    let host = shift_records::session_host(site);
    let title = hosts::field(&host, "TITLE").unwrap_or_default();
    for gap in crate::host::loop_guard::gaps(&host) {
        r.fact(said!(
            "loopGuardGap",
            "loopGuard ({agent}): {gap}",
            agent = title,
            gap = gap
        ));
    }
}

fn ask_owner_lines(r: &mut Report, site: &Site, origin: &Origin) {
    if !ask_owner::enabled(site) {
        r.fact(said!("askOwnerOff", "askOwner off"));
        return;
    }
    r.fact(said!(
        "askOwnerOn",
        "askOwner on (wait {count} min)",
        count = ask_owner::wait(site)
    ));
    let mut names: Vec<String> = hosts::names().into_iter().map(str::to_owned).collect();
    let session = site.path("session").unwrap_or_default();
    if session.holds_file() && !session.is_link() {
        let host = shift_records::session_host(site);
        names.retain(|h| *h == host);
    }
    for h in names.iter().filter(|h| host_checks::reads_owner_ping(h)) {
        let title = hosts::field(h, "TITLE").unwrap_or_default();
        let gaps = host_checks::owner_ping_gaps(h, &origin.host);
        if gaps.is_empty() {
            r.fact(said!(
                "askOwnerPhoneSet",
                "askOwner phone ({agent}): Remote Control at startup and push notifications are set",
                agent = title
            ));
        }
        for gap in gaps {
            r.fact(said!(
                "askOwnerPhoneGap",
                "askOwner phone ({agent}): {gap}",
                agent = title,
                gap = gap
            ));
        }
    }
}

/// What an evidence or catalog setting must be: `(accepted, what it must be, what to set)`.
fn evidence_rule(name: &str, val: &str) -> Option<(bool, Said, Said)> {
    let either = |words: &[&str]| {
        let all = words
            .iter()
            .map(|w| said!("settingWord", "{word}", word = format!("\"{w}\"")))
            .collect();
        said!("settingOneOf", "{words}", words = Listed::or(all))
    };
    Some(match name {
        "receipts.evidence.fileMap"
        | "receipts.evidence.architecture"
        | "receipts.evidence.commands"
        | "receipts.evidence.ownPictures"
        | "receipts.evidence.review" => (
            matches!(val, "\"off\"" | "\"on\""),
            said!("mustBeOnOff", "must be off or on"),
            either(&["off", "on"]),
        ),
        "receipts.evidence.default" => (
            val.starts_with('"'),
            said!("mustBeText", "must be text"),
            said!(
                "setDefaultEvidence",
                "the evidence every item should carry, or \"\","
            ),
        ),
        "receipts.evidence.check" => (
            matches!(val, "\"off\"" | "\"report\"" | "\"block\""),
            said!("mustBeCheck", "must be off, report, or block"),
            either(&["off", "report", "block"]),
        ),
        "receipts.evidence.unavailable" => (
            matches!(val, "\"\"" | "\"hold\"" | "\"park\"" | "\"note\""),
            said!("mustBeUnavailable", "must be hold, park, note, or empty"),
            either(&["hold", "park", "note", ""]),
        ),
        n if n.starts_with("catalogs.") && n.rsplit('.').next() == Some("template") => (
            val.starts_with('"'),
            said!("mustBeText", "must be text"),
            said!("setTemplate", "a template path, or \"\","),
        ),
        n if n.starts_with("catalogs.") && n.rsplit('.').next() == Some("paths") => (
            val.starts_with('['),
            said!("mustBeFolders", "must be a list of folders"),
            said!("setFolders", "a list of folders, or [],"),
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
            r.warn(said!(
                "settingWrong",
                "rules.json {setting} is {value}; it {must}",
                setting = name,
                value = val,
                must = must
            ));
            r.act(
                Act::Confirm,
                said!(
                    "settingWrong",
                    "set {setting} to {fix} in {path}",
                    setting = name,
                    fix = fix,
                    path = file.display()
                ),
            );
        }
    }
}

/// What the tool selection holds that a worker's launch cannot follow, and what to write instead:
/// the hosts that can choose tools and the families a list can name come from their descriptors.
fn tool_selection_lines(r: &mut Report, rows: &[Row], file: &Path) {
    let rules = Rules {
        rows: rows.to_vec(),
    };
    for flaw in tool_selection::flaws(&rules) {
        let setting = flaw.key();
        match flaw {
            Flaw::NotSelecting { .. } => {
                r.warn(said!(
                    "toolHostNotSelecting",
                    "rules.json {setting} names no host whose tools can be chosen",
                    setting = setting
                ));
                let hosts = tool_selection::selecting_hosts()
                    .iter()
                    .map(|host| said!("settingWord", "{word}", word = host))
                    .collect();
                r.act(
                    Act::Confirm,
                    said!(
                        "toolHostNotSelecting",
                        "rename it to {hosts}, or take it out, in {path}",
                        hosts = Listed::or(hosts),
                        path = file.display()
                    ),
                );
            }
            Flaw::UnknownFamily { host, name } => {
                r.warn(said!(
                    "toolFamilyUnknown",
                    "rules.json {setting} names {name}, which is not a tool family of the {host} host",
                    setting = setting,
                    name = name,
                    host = host
                ));
                r.act(
                    Act::Confirm,
                    said!(
                        "toolFamilyUnknown",
                        "use one of {families} in {path}",
                        families = tool_selection::families(&host).join(", "),
                        path = file.display()
                    ),
                );
            }
            Flaw::Short(short) => {
                let tools = short.missing.join(", ");
                r.warn(said!(
                    "toolListShort",
                    "rules.json {setting} leaves out {tools}, which a worker on the {host} host cannot run without",
                    setting = setting,
                    tools = tools,
                    host = short.host
                ));
                r.act(
                    Act::Confirm,
                    said!(
                        "toolListShort",
                        "add {tools} to {setting} in {path}",
                        tools = tools,
                        setting = setting,
                        path = file.display()
                    ),
                );
            }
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
            let now = format!("catalogs.{name}.{field}");
            r.warn(said!(
                "settingMoved",
                "rules.json {setting} is read as {now}",
                setting = legacy,
                now = now
            ));
            r.act(
                Act::Confirm,
                said!(
                    "settingMoved",
                    "move {setting} to {now} in {path}",
                    setting = legacy,
                    now = now,
                    path = file.display()
                ),
            );
        }
        if c.legacy_project.is_empty() {
            continue;
        }
        let Some(dir) = site.path(&c.legacy_project).filter(|d| d.holds_folder()) else {
            continue;
        };
        let has_md = fs::read_dir(&dir).is_ok_and(|e| {
            e.filter_map(Result::ok).any(|e| {
                e.path().extension().is_some_and(|x| x == "md")
                    && !e.file_name().to_string_lossy().starts_with('.')
            })
        });
        if has_md {
            r.warn(said!(
                "catalogFolderMoved",
                "{path} is read as the {catalog} catalog's project folder",
                path = dir.display(),
                catalog = name
            ));
            r.act(
                Act::Confirm,
                said!(
                    "catalogFolderMoved",
                    "move its entries to {path}",
                    path = site
                        .path(&format!("catalog-{name}"))
                        .unwrap_or_default()
                        .display()
                ),
            );
        }
    }
}
