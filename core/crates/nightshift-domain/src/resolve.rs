//! The one resolved view of every setting: its value, where it came from and when that expires.
//! A built-in answers unless the owner's rules state the setting; tonight's snapshot answers over
//! both for what it froze.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::Value;

use crate::layout::{STATE_FOLDER, WORKTREES_FOLDER};
use crate::policy::Snapshot;
use crate::rules::{Kind, Row};

/// The folder the agents' worktrees are made in unless the rules name another, as a rule keeps it.
static WORKTREE_ROOT: LazyLock<String> =
    LazyLock::new(|| format!("\"{STATE_FOLDER}/{WORKTREES_FOLDER}\""));

/// The elevation categories, in the order the plugin names them.
pub const CATEGORIES: &[&str] = &[
    "sudo",
    "containers",
    "global-packages",
    "daemons",
    "external-services",
];

/// Top-level rules settings the view reports.
const TOP: &[&str] = &[
    "forbiddenCommands",
    "neverCommitPatterns",
    "expectedEmail",
    "protectedDirs",
    "stallMax",
    "watchMinutes",
    "takeOutSecrets",
    "useOwnSecretList",
    "alsoTakeOutSecrets",
    "neverTakeOutSecrets",
];

/// The block settings the view reports, as `block.key`.
pub const GROUP_KEYS: &[&str] = &[
    "agents.builder.effort",
    "agents.builder.fallback",
    "agents.builder.host",
    "agents.builder.model",
    "agents.coordinator.effort",
    "agents.coordinator.fallback",
    "agents.coordinator.host",
    "agents.coordinator.model",
    "agents.reviewer.effort",
    "agents.reviewer.fallback",
    "agents.reviewer.host",
    "agents.reviewer.model",
    "archive.automatic",
    "archive.historyTemplatePath",
    "archive.layout",
    "archive.root",
    "archive.templatePath",
    "catalogs.edge-cases.paths",
    "catalogs.edge-cases.template",
    "catalogs.evidence.paths",
    "catalogs.evidence.template",
    "catalogs.gates.paths",
    "catalogs.gates.template",
    "catalogs.receipts.paths",
    "catalogs.receipts.template",
    "catalogs.shifts.paths",
    "catalogs.shifts.template",
    "handoff.detail",
    "handoff.enabled",
    "handoff.language",
    "handoff.sections",
    "handoff.templatePath",
    "handoff.view",
    "recovery.launchScope",
    "receipts.duration",
    "receipts.enabled",
    "receipts.evidence.architecture",
    "receipts.evidence.check",
    "receipts.evidence.commands",
    "receipts.evidence.default",
    "receipts.evidence.fileMap",
    "receipts.evidence.ownPictures",
    "receipts.evidence.review",
    "receipts.evidence.unavailable",
    "receipts.progressMinutes",
    "receipts.progressMode",
    "receipts.progressTokens",
    "receipts.templatePath",
    "receipts.usage",
    "shift.autoRemoveMergedWorktrees",
    "shift.copyIn",
    "shift.execution",
    "shift.hours",
    "shift.isolation",
    "shift.itemBudget",
    "shift.prepare",
    "shift.prepareBuilder",
    "shift.recordComputerUse",
    "shift.teardown",
    "shift.toolingPolicy",
    "shift.verificationEvery",
    "shift.verificationProfile",
    "shift.worktreeRoot",
];

/// The preference fields a snapshot freezes, per block.
const FROZEN: &[(&str, &[&str])] = &[
    (
        "shift",
        &[
            "autoRemoveMergedWorktrees",
            "copyIn",
            "execution",
            "hours",
            "isolation",
            "itemBudget",
            "prepare",
            "prepareBuilder",
            "recordComputerUse",
            "teardown",
            "toolingPolicy",
            "verificationEvery",
            "verificationProfile",
            "worktreeRoot",
        ],
    ),
    ("recovery", &["launchScope"]),
    (
        "handoff",
        &[
            "detail",
            "enabled",
            "language",
            "sections",
            "templatePath",
            "view",
        ],
    ),
    (
        "archive",
        &[
            "automatic",
            "historyTemplatePath",
            "layout",
            "root",
            "templatePath",
        ],
    ),
    (
        "receipts",
        &[
            "duration",
            "enabled",
            "evidence.architecture",
            "evidence.check",
            "evidence.commands",
            "evidence.default",
            "evidence.fileMap",
            "evidence.ownPictures",
            "evidence.review",
            "evidence.unavailable",
            "progressMinutes",
            "progressMode",
            "progressTokens",
            "templatePath",
            "usage",
        ],
    ),
    (
        "catalogs",
        &[
            "edge-cases.paths",
            "edge-cases.template",
            "evidence.paths",
            "evidence.template",
            "gates.paths",
            "gates.template",
            "receipts.paths",
            "receipts.template",
            "shifts.paths",
            "shifts.template",
        ],
    ),
    (
        crate::rules::AGENTS_BLOCK,
        &[
            "builder.effort",
            "builder.fallback",
            "builder.host",
            "builder.model",
            "coordinator.effort",
            "coordinator.fallback",
            "coordinator.host",
            "coordinator.model",
            "reviewer.effort",
            "reviewer.fallback",
            "reviewer.host",
            "reviewer.model",
        ],
    ),
];

/// `on` as JSON.
const fn json_bool(on: bool) -> &'static str {
    if on {
        "true"
    } else {
        "false"
    }
}

/// A setting's value when nobody states it, as JSON; `None` for a name with no built-in value.
#[must_use]
pub fn builtin(name: &str) -> Option<&'static str> {
    let block_field = |suffix: &str| {
        name.split_once('.')
            .map(|(_, rest)| rest)
            .and_then(|rest| rest.rsplit_once('.'))
            .is_some_and(|(_, f)| f == suffix)
    };
    Some(match name {
        "verificationLevel" => "\"none\"",
        "toolingPolicy" | "shift.toolingPolicy" => "\"auto-add\"",
        "deadlineEpoch" | "shift.hours" => "null",
        n if n.starts_with("elevation.") => "\"allow\"",
        "forbiddenCommands"
        | "protectedDirs"
        | "neverCommitPatterns"
        | "expectedEmail"
        | "alsoTakeOutSecrets"
        | "neverTakeOutSecrets" => "\"\"",
        "stallMax" => "0",
        "watchMinutes" => "10",
        "archive.automatic" => "false",
        "archive.layout" => "\"name\"",
        "archive.root" => "\"archive\"",
        "handoff.detail" => "\"concise\"",
        "takeOutSecrets"
        | "useOwnSecretList"
        | "handoff.enabled"
        | "receipts.enabled"
        | "shift.autoRemoveMergedWorktrees"
        | "shift.recordComputerUse" => "true",
        "shift.commit" => json_bool(crate::shift_choices::DEFAULT_COMMIT),
        "shift.push" => json_bool(crate::shift_choices::DEFAULT_PUSH),
        "shift.fixBugs" => json_bool(crate::shift_choices::DEFAULT_BUGS),
        "handoff.language" => "\"auto\"",
        "handoff.sections" | "shift.copyIn" => "[]",
        n if n.starts_with("catalogs.") && block_field("paths") => "[]",
        n if n.starts_with("catalogs.") && block_field("template") => "\"\"",
        "handoff.view" => "\"owner\"",
        "recovery.launchScope" => "\"host-default\"",
        "receipts.duration"
        | "receipts.evidence.architecture"
        | "receipts.evidence.ownPictures" => "\"on\"",
        "receipts.evidence.fileMap"
        | "receipts.evidence.commands"
        | "receipts.evidence.review"
        | "receipts.evidence.check" => "\"off\"",
        "receipts.progressMinutes" => "20",
        "receipts.progressMode" => "\"time\"",
        "receipts.progressTokens" => "100000",
        "receipts.usage" => "\"when-available\"",
        "shift.execution" => "\"run-direct\"",
        "shift.isolation" => "\"none\"",
        "shift.itemBudget"
        | "shift.prepare"
        | "shift.prepareBuilder"
        | "shift.teardown"
        | "shift.verificationEvery"
        | "receipts.evidence.default"
        | "receipts.evidence.unavailable" => "\"\"",
        "shift.worktreeRoot" => WORKTREE_ROOT.as_str(),
        "shift.verificationProfile" => "\"fast\"",
        n if n.starts_with("agents.")
            && (block_field("host") || block_field("model") || block_field("effort")) =>
        {
            "\"\""
        }
        n if n.starts_with("agents.") && block_field("fallback") => "[]",
        n if n.starts_with("agents.toolSelection.") && block_field("enabled") => "false",
        n if n.starts_with("agents.toolSelection.") && block_field("tools") => "[]",
        "archive.historyTemplatePath"
        | "archive.templatePath"
        | "handoff.templatePath"
        | "receipts.templatePath" => "\"\"",
        _ => return None,
    })
}

/// Every setting name the view carries, in byte order.
#[must_use]
pub fn names() -> Vec<String> {
    let mut names: Vec<String> = [
        "alsoTakeOutSecrets",
        "deadlineEpoch",
        "expectedEmail",
        "forbiddenCommands",
        "neverCommitPatterns",
        "neverTakeOutSecrets",
        "protectedDirs",
        "stallMax",
        "takeOutSecrets",
        "toolingPolicy",
        "useOwnSecretList",
        "verificationLevel",
        "watchMinutes",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    names.extend(CATEGORIES.iter().map(|c| format!("elevation.{c}")));
    names.extend(GROUP_KEYS.iter().map(|k| (*k).to_owned()));
    names.sort();
    names
}

/// The owner's preference block `block` as tonight's policy freezes it: each of its group keys,
/// in their documented order, from the rules when they state it, else the built-in, else null;
/// a key with a further dot nests in its sub-block. `None` when the block has no keys.
#[must_use]
pub fn freeze(rules: Option<&[Row]>, block: &str) -> Option<String> {
    let facts = rules.map(Facts::new);
    let prefix = format!("{block}.");
    let mut frozen = Frozen::default();
    for name in GROUP_KEYS.iter().filter(|k| k.starts_with(&prefix)) {
        let stated = facts
            .as_ref()
            .and_then(|f| f.value(name))
            .filter(|(present, _)| *present)
            .map(|(_, v)| v)
            .filter(|v| !v.is_empty());
        let val = stated
            .or_else(|| builtin(name).map(str::to_owned))
            .unwrap_or_else(|| "null".to_owned());
        let leaf = &name[prefix.len()..];
        let (sub, leaf) = leaf.split_once('.').unwrap_or(("", leaf));
        frozen.enter(sub);
        frozen.field(sub, leaf, &val);
    }
    frozen.finish()
}

/// A frozen block being written as JSON: its fields, and the sub-block now open.
#[derive(Default)]
struct Frozen {
    out: String,
    /// A field or sub-block of the block is written.
    written: bool,
    /// A field of the open sub-block is written.
    sub_written: bool,
    open: String,
}

impl Frozen {
    /// Closes the open sub-block and opens `sub` when it differs; `""` is the block itself.
    fn enter(&mut self, sub: &str) {
        if sub == self.open {
            return;
        }
        if !self.open.is_empty() {
            self.out.push('}');
        }
        sub.clone_into(&mut self.open);
        if sub.is_empty() {
            return;
        }
        if self.written {
            self.out.push(',');
        }
        self.written = true;
        self.out.push('"');
        self.out.push_str(sub);
        self.out.push_str("\":{");
        self.sub_written = false;
    }

    /// Writes `leaf` with its value in sub-block `sub`, or in the block itself for `""`.
    fn field(&mut self, sub: &str, leaf: &str, val: &str) {
        let written = if sub.is_empty() {
            &mut self.written
        } else {
            &mut self.sub_written
        };
        let comma = *written;
        *written = true;
        if comma {
            self.out.push(',');
        }
        self.out.push('"');
        self.out.push_str(leaf);
        self.out.push_str("\":");
        self.out.push_str(val);
    }

    /// The block as JSON, `None` when it has no fields.
    fn finish(mut self) -> Option<String> {
        if !self.open.is_empty() {
            self.out.push('}');
        }
        self.written.then(|| format!("{{{}}}", self.out))
    }
}

/// One resolved setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    /// The value as compact JSON.
    pub value: String,
    pub source: String,
    pub expiry: String,
}

/// What the rules state for the view: the first row for each path, as a lookup finds it.
struct Facts<'a> {
    rows: HashMap<(String, String, String), &'a Row>,
}

impl<'a> Facts<'a> {
    fn new(rows: &'a [Row]) -> Self {
        let mut map = HashMap::new();
        for row in rows {
            map.entry((row.p1.clone(), row.p2.clone(), row.p3.clone()))
                .or_insert(row);
        }
        Self { rows: map }
    }

    fn get(&self, p1: &str, p2: &str, p3: &str) -> Option<&'a Row> {
        self.rows
            .get(&(p1.to_owned(), p2.to_owned(), p3.to_owned()))
            .copied()
    }

    fn array(&self, p1: &str, p2: &str) -> String {
        let mut out = Vec::new();
        for j in 0.. {
            let Some(row) = self.get(p1, p2, &j.to_string()) else {
                break;
            };
            if row.kind != Kind::String {
                return "null".to_owned();
            }
            out.push(row.value.clone());
        }
        format!("[{}]", out.join(","))
    }

    /// `(present, value)` for a top-level or block setting.
    fn value(&self, name: &str) -> Option<(bool, String)> {
        if TOP.contains(&name) {
            let row = self.get(name, "", "");
            let value = match row {
                Some(r) if matches!(r.kind, Kind::String | Kind::Number | Kind::Bool) => {
                    r.value.clone()
                }
                _ => "null".to_owned(),
            };
            return Some((row.is_some(), value));
        }
        if !GROUP_KEYS.contains(&name) {
            return None;
        }
        let (block, rest) = name.split_once('.')?;
        let row = self.get(block, rest, "");
        let value = match row {
            Some(r) => match r.kind {
                Kind::String | Kind::Number | Kind::Bool | Kind::Null | Kind::Json => {
                    r.value.clone()
                }
                Kind::Array => self.array(block, rest),
                Kind::Object => "null".to_owned(),
            },
            None => "null".to_owned(),
        };
        Some((row.is_some(), value))
    }

    /// `(present, policy)` for an elevation category.
    fn elevation(&self, category: &str) -> (bool, String) {
        let present = self.get("elevation", category, "").is_some();
        let policy = self
            .get("elevation", category, "policy")
            .filter(|r| r.kind == Kind::String)
            .map(|r| serde_json::from_str::<String>(&r.value).unwrap_or_default())
            .map_or_default(|p| {
                p.chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect()
            });
        (present, policy)
    }
}

fn snapshot_value(snapshot: &Snapshot, path: &str) -> Value {
    let mut value = Value::Object(snapshot.document.clone());
    for part in path.split('.') {
        value = value
            .as_object()
            .and_then(|o| o.get(part))
            .cloned()
            .unwrap_or(Value::Null);
    }
    value
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// A category's allowance in the snapshot: its first category-wide one, as `(true, provenance)`,
/// else its first exact plan, as `(false, provenance)`.
fn allowance(snapshot: &Snapshot, category: &str) -> Option<(bool, String)> {
    let allowances = snapshot.document.get("allowances")?.as_array()?;
    let of = |scope: &str| {
        allowances.iter().find_map(|a| {
            let a = a.as_object()?;
            (a.get("category")?.as_str()? == category && a.get("scope")?.as_str()? == scope).then(
                || {
                    a.get("provenance")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                },
            )
        })
    };
    of("category")
        .map(|p| (true, p))
        .or_else(|| of("exact-plan").map(|p| (false, p)))
}

/// The block a frozen preference belongs to, when the snapshot freezes that field.
#[must_use]
pub fn frozen_field(name: &str) -> Option<&'static str> {
    let (block, field) = name.split_once('.')?;
    let (block, fields) = FROZEN.iter().find(|(b, _)| *b == block)?;
    fields.contains(&field).then_some(*block)
}

/// One setting resolved.
#[must_use]
pub fn setting(name: &str, rules: Option<&[Row]>, snapshot: Option<&Snapshot>) -> Option<Setting> {
    let value = builtin(name)?.to_owned();
    let facts = rules.map(Facts::new);
    let (value, source, expiry) = resolved(name, value, facts.as_ref(), snapshot);
    Some(Setting {
        name: name.to_owned(),
        value,
        source,
        expiry: expiry.to_owned(),
    })
}

/// A setting's value, where it comes from and how long it holds, starting from its built-in
/// `value`.
fn resolved(
    name: &str,
    value: String,
    facts: Option<&Facts<'_>>,
    snapshot: Option<&Snapshot>,
) -> (String, String, &'static str) {
    if matches!(
        name,
        "verificationLevel" | "toolingPolicy" | "deadlineEpoch"
    ) {
        return match snapshot {
            Some(snapshot) => (
                compact(&snapshot_value(snapshot, name)),
                "one-shift".to_owned(),
                "shift",
            ),
            None => (value, "built-in".to_owned(), "-"),
        };
    }
    if let Some(category) = name.strip_prefix("elevation.") {
        return elevation_setting(category, value, facts, snapshot);
    }
    if let Some(frozen) = snapshot.and_then(|s| frozen_value(s, name)) {
        return (frozen, "one-shift".to_owned(), "shift");
    }
    if let Some((true, stated)) = facts.and_then(|f| f.value(name)) {
        return (stated, "rules".to_owned(), "permanent");
    }
    (value, "built-in".to_owned(), "-")
}

/// An elevation category's setting: what tonight's snapshot allows, else what the rules state,
/// else the built-in `value`.
fn elevation_setting(
    category: &str,
    value: String,
    facts: Option<&Facts<'_>>,
    snapshot: Option<&Snapshot>,
) -> (String, String, &'static str) {
    match snapshot.and_then(|s| allowance(s, category)) {
        Some((true, provenance)) => {
            let expiry = if provenance == "rules" {
                "permanent"
            } else {
                "shift"
            };
            return ("\"allow\"".to_owned(), provenance, expiry);
        }
        Some((false, _)) => {
            return (
                "\"exact-plan\"".to_owned(),
                "exact-plan".to_owned(),
                "shift",
            )
        }
        None => {}
    }
    if let Some((true, policy)) = facts.map(|f| f.elevation(category)) {
        let value = if policy == "allow" || policy == "deny" {
            format!("\"{policy}\"")
        } else {
            value
        };
        return (value, "rules".to_owned(), "permanent");
    }
    (value, "built-in".to_owned(), "-")
}

/// The value tonight's snapshot froze for a preference, when its block is frozen and holds it.
fn frozen_value(snapshot: &Snapshot, name: &str) -> Option<String> {
    let block = frozen_field(name)?;
    if !snapshot.document.get(block).is_some_and(Value::is_object) {
        return None;
    }
    let frozen = snapshot_value(snapshot, name);
    (!frozen.is_null()).then(|| compact(&frozen))
}

/// Every setting resolved, in name order.
#[must_use]
pub fn resolve(rules: Option<&[Row]>, snapshot: Option<&Snapshot>) -> Vec<Setting> {
    names()
        .iter()
        .filter_map(|name| setting(name, rules, snapshot))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_selection_nobody_states_is_off_with_no_tools_named() {
        for host in ["claude", "codex"] {
            assert_eq!(
                builtin(&format!("agents.toolSelection.{host}.enabled")),
                Some("false"),
                "{host}"
            );
            assert_eq!(
                builtin(&format!("agents.toolSelection.{host}.tools")),
                Some("[]"),
                "{host}"
            );
        }
    }
}
