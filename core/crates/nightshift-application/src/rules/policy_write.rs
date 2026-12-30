//! Writing tonight's shift policy: the candidate validated, the launch it runs under noted, the
//! items given their ids and the list digested, the owner's preference blocks frozen in, and the
//! document written once, sorted and indented.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch;
use nightshift_domain::resolve::{builtin, freeze};
use nightshift_domain::rule_schema::Rule;
use serde_json::{Map, Value};

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::no_records;
use crate::record::decisions::ParkNotice;
use crate::record::ids;
use crate::rules::policy_view;
use crate::rules::rules_loader::{load, Strictness};
use crate::system::write;

/// Why the policy was not written: the exit status `shift-policy set` gives, and its message.
pub type Refusal = (u8, String);

/// The preference blocks a shift freezes from the owner's rules.
const FROZEN_BLOCKS: [&str; 7] = [
    "shift",
    "recovery",
    "handoff",
    "archive",
    "receipts",
    "catalogs",
    nightshift_domain::rules::AGENTS_BLOCK,
];

/// The launch this session runs under and how that is known: a host variable that names it, a
/// bypass flag on an ancestor process, or unknown.
#[must_use]
pub fn launch_observed(host: &str) -> (String, &'static str) {
    let names = |field: &str| hosts::field(host, field).unwrap_or_default();
    for name in names("SCOPE_ENV").split_whitespace() {
        if let Some(v) = crate::system::env::var(name).ok().filter(|v| !v.is_empty()) {
            return (v, "observed");
        }
    }
    let from_args = names("SCOPE_FROM_ARGS");
    if from_args
        .split_whitespace()
        .any(|n| crate::system::env::var_os(n).is_some_and(|v| !v.is_empty()))
        && bypass_in_ancestry()
    {
        return ("dangerously-skip-permissions".to_owned(), "observed");
    }
    ("unknown".to_owned(), "unavailable")
}

fn bypass_in_ancestry() -> bool {
    let mut pid = crate::system::env::process_id().to_string();
    for _ in 0..16 {
        if pid.is_empty() || pid == "0" || pid == "1" {
            break;
        }
        let Some(args) = crate::system::process::command_line(&pid) else {
            break;
        };
        if args.contains("dangerously-skip-permissions") || args.contains("bypass-permissions") {
            return true;
        }
        pid = crate::system::process::parent(&pid).unwrap_or_default();
    }
    false
}

/// What the policy records of the punch list a shift starts with.
const LIST_DIGESTS: [&str; 2] = ["contractDigest", "itemsDigest"];

/// Give every item without an id of its own a new one; every other item keeps the one it has.
///
/// # Errors
/// No new id could be found, or the list could not be written.
pub fn assign_ids(site: &Site) -> std::io::Result<()> {
    let Some(list) = site.path("punch-list").filter(|p| is_plain_file(p)) else {
        return Ok(());
    };
    let text = crate::shift::punch_file::read(&list)?;
    let need = punch::items_without_id(&text);
    if need == 0 {
        return Ok(());
    }
    let mut taken: Vec<String> = punch::items(&text)
        .into_iter()
        .map(|i| i.id)
        .filter(|i| !i.is_empty())
        .collect();
    let mut fresh = Vec::new();
    for _ in 0..need {
        let id = ids::fresh(site, &taken)
            .ok_or_else(|| std::io::Error::other("no free item id was found"))?;
        taken.push(id.clone());
        fresh.push(id);
    }
    crate::shift::punch_file::change(&list, &text, &punch::assign_ids(&text, &fresh))
}

fn rules_rows(site: &Site) -> Option<Vec<nightshift_domain::rules::Row>> {
    site.path("rules")
        .filter(|p| p.holds_file())
        .and_then(|_| load(site, Strictness::Strict, &ParkNotice).ok())
        .map(|r| r.rows)
}

/// Write `candidate` as tonight's policy and return where it went.
///
/// # Errors
/// No state folder, an armed shift, an empty or invalid candidate, or a write that failed.
pub fn set(site: &Site, candidate: &str) -> Result<PathBuf, Refusal> {
    let ns = site.state().root();
    if !ns.holds_folder() {
        return Err((
            2,
            format!("{} — run setup first", no_records(site.workspace())),
        ));
    }
    if site.path("armed").is_some_and(|a| a.is_named()) {
        return Err((
            4,
            "refuse to write the shift policy while the shift is armed — park the need".to_owned(),
        ));
    }
    if let ShiftPolicy::Malformed(reason) = ShiftPolicy::read(Some(candidate)) {
        return Err((2, format!("invalid shift-policy.json: {reason}")));
    }
    let Ok(Value::Object(mut doc)) = serde_json::from_str::<Value>(candidate) else {
        return Err((
            2,
            "invalid shift-policy.json: the document is not JSON".to_owned(),
        ));
    };
    if !holds(&doc, "launchScope") {
        let (scope, provenance) = launch_observed(&hosts::env_host());
        doc.insert("launchScope".into(), Value::String(scope));
        doc.insert(
            "launchProvenance".into(),
            Value::String(provenance.to_owned()),
        );
    }
    if !holds(&doc, "itemsDigest") {
        if let Err(e) = assign_ids(site) {
            eprintln!(
                "shift-policy: the items in {} could not be given ids; receipts stay named by label ({e})",
                site.path("punch-list").unwrap_or_default().display()
            );
        }
    }
    if let Err(e) = crate::receipt::receipt_ledger::rename_receipts(site) {
        eprintln!(
            "shift-policy: a receipt in {} could not take its item's name; it keeps the one it has ({e})",
            crate::receipt::receipts::dir(site).display()
        );
    }
    add_digests(site, &mut doc);
    add_frozen(site, &mut doc);
    let policy = site
        .path("shift-policy")
        .ok_or_else(|| (2, "no shift policy in this layout".to_owned()))?;
    if let Some(dir) = policy.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| (2, format!("cannot write {}: {e}", policy.display())))?;
    }
    let pretty = nightshift_domain::json::pretty(&Value::Object(doc));
    write::replace(&policy, &format!("{pretty}\n"))
        .map_err(|e| (2, format!("cannot write {}: {e}", policy.display())))?;
    Ok(policy)
}

/// Whether the policy document names `key` anywhere, at any depth.
fn holds(doc: &Map<String, Value>, key: &str) -> bool {
    serde_json::to_string(doc)
        .unwrap_or_default()
        .contains(&format!("\"{key}\""))
}

/// The punch list's contract and items digests, each the document does not name yet.
fn add_digests(site: &Site, doc: &mut Map<String, Value>) {
    let Some(list) = site
        .path("punch-list")
        .filter(|p| is_plain_file(p))
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
    else {
        return;
    };
    for key in LIST_DIGESTS {
        if holds(doc, key) {
            continue;
        }
        let value = if key == "contractDigest" {
            punch::digest(&punch::contract_lines(&list))
        } else {
            punch::digest(&punch::items_normalised(&list))
        };
        doc.insert(key.into(), Value::String(value));
    }
}

/// Each block the policy freezes from the rules, the document does not name yet.
fn add_frozen(site: &Site, doc: &mut Map<String, Value>) {
    let rows = rules_rows(site);
    for block in FROZEN_BLOCKS {
        if holds(doc, block) {
            continue;
        }
        if let Some(frozen) =
            freeze(rows.as_deref(), block).and_then(|f| serde_json::from_str::<Value>(&f).ok())
        {
            doc.insert(block.into(), frozen);
        }
    }
}

/// Bring the armed shift's policy in step with `rule`, just changed in the rules file: its frozen
/// copy takes the rule's new value, a choice the policy took from the rule follows it, and an
/// allowance for an elevation category the rule now decides is dropped. Everything else the policy
/// holds stays.
///
/// # Errors
/// The policy or the rules cannot be read, or the policy cannot be written.
pub fn follow_rule(site: &Site, rule: &Rule) -> Result<(), String> {
    let Some((policy, next)) = following(site, rule)? else {
        return Ok(());
    };
    let next = nightshift_domain::json::pretty(&Value::Object(next)) + "\n";
    if let ShiftPolicy::Malformed(why) = ShiftPolicy::read(Some(&next)) {
        return Err(format!("the shift policy would not read: {why}"));
    }
    write::replace(&policy, &next)
        .map_err(|e| format!("{} could not be written: {e}", policy.display()))
}

/// Whether the armed shift's policy holds what the rules now say of `rule`, so [`follow_rule`] would
/// change nothing.
///
/// # Errors
/// The policy or the rules cannot be read.
pub fn follows(site: &Site, rule: &Rule) -> Result<bool, String> {
    following(site, rule).map(|next| next.is_none())
}

/// A shift's policy file, and what it has to hold.
type Next = (PathBuf, Map<String, Value>);

/// The policy file and what it has to hold to follow `rule`; `None` when it does already or there is
/// none.
fn following(site: &Site, rule: &Rule) -> Result<Option<Next>, String> {
    let Some(policy) = site.path("shift-policy").filter(|p| is_plain_file(p)) else {
        return Ok(None);
    };
    let unreadable = |e: String| format!("{} cannot be read: {e}", policy.display());
    let text = fs::read_to_string(&policy).map_err(|e| unreadable(e.to_string()))?;
    let doc: Map<String, Value> =
        serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))?;
    let rows = load(site, Strictness::Strict, &ParkNotice)?.rows;
    let mut next = doc.clone();
    let mut keys = rule.path.iter().map(String::as_str);
    let (block, key) = (keys.next().unwrap_or_default(), keys.next());
    if FROZEN_BLOCKS.contains(&block) && doc.contains_key(block) {
        let frozen: Option<Value> =
            freeze(Some(&rows), block).and_then(|f| serde_json::from_str(&f).ok());
        let fresh = Map::from_iter(frozen.map(|f| (block.to_owned(), f)));
        if let Some(value) = rule.of(&fresh) {
            rule.put(&mut next, Some(&value))?;
        }
        if block == "shift" {
            take_choices(&fresh, &mut next);
        }
    }
    if block == "elevation" {
        if let Some(Value::Array(all)) = next.get_mut("allowances") {
            all.retain(|a| key.is_some_and(|k| a.get("category") != Some(&k.into())));
        }
    }
    Ok((next != doc).then_some((policy, next)))
}

/// The choices the policy keeps at its top that come from the shift block: the verification level
/// its profile names and the tooling policy.
fn take_choices(rules: &Map<String, Value>, doc: &mut Map<String, Value>) {
    let of = |key: &str| rules.get("shift").and_then(|s| s.get(key));
    let level = of("verificationProfile")
        .and_then(Value::as_str)
        .and_then(profile_level)
        .and_then(|l| serde_json::from_str(l).ok());
    for (key, value) in [
        ("verificationLevel", level),
        ("toolingPolicy", of("toolingPolicy").cloned()),
    ] {
        if let Some(value) = value.filter(|_| doc.contains_key(key)) {
            doc.insert(key.to_owned(), value);
        }
    }
}

/// A lowercase 16-hex shift id that appears nowhere under the archive yet.
#[must_use]
pub fn new_shift_id(site: &Site) -> Option<String> {
    let archive = site.path("archive");
    (0..8).find_map(|_| {
        let id = ids::random_hex(16);
        let used = archive
            .as_ref()
            .is_some_and(|a| a.holds_folder() && crate::record::ids::found_under(a, &id));
        (!used).then_some(id)
    })
}

/// The verification level a profile names, as JSON text.
fn profile_level(profile: &str) -> Option<&'static str> {
    match profile {
        "fast" => Some("\"none\""),
        "balanced" => Some("\"final\""),
        "strict" => Some("\"per-item\""),
        "custom" => Some("\"custom\""),
        _ => None,
    }
}

/// Tonight's snapshot for a Start with no composition behind it, written through the same writer
/// composition uses. Returns the new shift id.
///
/// # Errors
/// A policy is already there, no id could be drawn, or the writer refused.
pub fn start_snapshot(site: &Site) -> Result<String, Refusal> {
    if site.path("shift-policy").is_some_and(|p| p.is_named()) {
        return Err((1, "a shift policy is already there".to_owned()));
    }
    let id = new_shift_id(site).ok_or_else(|| (1, "no shift id could be drawn".to_owned()))?;
    let deadline = crate::shift::fence::deadline_file(site)
        .map_or_else(|| "null".to_owned(), |d| d.to_string());
    let (defaults, _) = policy_view::defaults(site);
    let level = profile_level(defaults.profile.trim_matches('"'))
        .map(str::to_owned)
        .or_else(|| builtin("verificationLevel").map(str::to_owned))
        .unwrap_or_else(|| "null".to_owned());
    let tooling = if crate::checkout::work_target::work_mode(site)
        == Some(crate::project::work_mode::WorkMode::Artifact)
    {
        "\"existing-tools\"".to_owned()
    } else if defaults.tooling.is_empty() {
        builtin("toolingPolicy").unwrap_or("null").to_owned()
    } else {
        defaults.tooling.clone()
    };
    let now = crate::system::clock::utc_moment();
    let candidate = format!(
        r#"{{"schemaVersion":1,"shiftId":"{id}","createdAt":"{now}","source":"start-defaults","deadlineEpoch":{deadline},"verificationLevel":{level},"toolingPolicy":{tooling}}}"#
    );
    set(site, &format!("{candidate}\n"))?;
    Ok(id)
}

/// How bringing a continued shift's filed policy back went.
#[derive(Debug, PartialEq, Eq)]
pub enum Restored {
    /// It is live again; the path it came from.
    From(PathBuf),
    /// A live policy is already there, or none was filed for that shift.
    Nothing,
    /// A filed policy is there but could not be brought back.
    Failed,
}

/// Take away the archive folder the policy at `src` was brought back from, when it held no other
/// record: an ending by an earlier version claimed it for the policy alone.
fn give_up_emptied(site: &Site, src: &Path) -> std::io::Result<()> {
    let filed = crate::filing::archive::root(site).and_then(|root| {
        let folder = src.strip_prefix(&root).ok()?.components().next()?;
        Some(root.join(folder))
    });
    filed.map_or(Ok(()), |filed| {
        crate::filing::shift_folder::give_up_emptied(&filed)
    })
}

/// Bring the filed policy of the continued shift `id` back as the live one, and take away the
/// archive folder it leaves empty. A deadline that has passed is cleared, so the shift is not
/// paused again at once.
#[must_use]
pub fn restore_continued(site: &Site, id: &str) -> Restored {
    let Some(policy) = site.path("shift-policy") else {
        return Restored::Nothing;
    };
    if policy.is_named() {
        return Restored::Nothing;
    }
    let Some(src) = crate::filing::archive::archived_policy(site, id) else {
        return Restored::Nothing;
    };
    let text = fs::read_to_string(&src).ok();
    let ok =
        matches!(ShiftPolicy::read(text.as_deref()), ShiftPolicy::Ok(ref s) if s.shift_id == id);
    let Some(text) = text.filter(|_| ok) else {
        return Restored::Failed;
    };
    if policy
        .parent()
        .is_some_and(|d| fs::create_dir_all(d).is_err())
    {
        return Restored::Failed;
    }
    let epoch = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|d| d.get("deadlineEpoch").and_then(Value::as_u64));
    let passed = epoch
        .is_some_and(|e| i64::try_from(e).is_ok_and(|e| e <= crate::system::clock::epoch_now()));
    let moved = if let (true, Some(e)) = (passed, epoch) {
        let Ok(re) = regex::Regex::new(&format!(
            r#""deadlineEpoch"([[:blank:]]*):([[:blank:]]*){e}([^0-9]|$)"#
        )) else {
            return Restored::Failed;
        };
        let cleared: String = text
            .split_inclusive('\n')
            .map(|l| {
                re.replace(l, "\"deadlineEpoch\"${1}:${2}null${3}")
                    .into_owned()
            })
            .collect();
        write::replace(&policy, &cleared).is_ok() && fs::remove_file(&src).is_ok()
    } else {
        fs::rename(&src, &policy).is_ok()
    };
    if !moved {
        return Restored::Failed;
    }
    if let Err(e) = give_up_emptied(site, &src) {
        crate::shift::shift_log::note(
            site,
            &format!("the archive folder the policy came from was not removed: {e}"),
        );
    }
    Restored::From(src)
}
