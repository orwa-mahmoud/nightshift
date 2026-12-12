//! Shipped rules profiles: checking one, the rules file it proposes in fill or replace mode, the
//! shift block its remembered choices merge into, and the punch list's `## Gates` block it writes.

use std::fmt::Write as _;

use serde_json::{Map, Value};

use crate::resolve::builtin;

/// How a profile meets the owner's rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Add only the settings the owner has not set.
    Fill,
    /// Rebuild the guards from the shipped template, keeping the owner's other blocks.
    Replace,
}

const SHIFT_KEYS: [&str; 4] = ["verificationProfile", "hours", "toolingPolicy", "execution"];

/// jq's truthiness: anything but null and false.
fn truthy(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null | Value::Bool(false)))
}

/// jq's `-r` text of a value; nothing for null or false through `// empty`.
fn raw(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null | Value::Bool(false)) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
    }
}

fn kind(v: Option<&Value>) -> &'static str {
    match v {
        None | Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn strings(v: Option<&Value>) -> bool {
    v.and_then(Value::as_array)
        .is_some_and(|a| a.iter().all(Value::is_string))
}

/// Why a profile cannot be applied, in the words the owner reads; `Ok` with its version.
///
/// # Errors
/// The first check the profile fails.
pub fn check(profile: &Value, schema: &Value) -> Result<u64, String> {
    let version = profile.get("version").and_then(Value::as_f64);
    let ok = truthy(profile.get("name"))
        && matches!(version, Some(v) if (v - 1.0).abs() < f64::EPSILON || (v - 2.0).abs() < f64::EPSILON)
        && profile.get("rules").is_some_and(Value::is_object);
    if !ok {
        return Err("profile is malformed or not version 1 or 2".to_owned());
    }
    let props = schema.get("properties").and_then(Value::as_object);
    let mut keys: Vec<&String> = profile["rules"]
        .as_object()
        .map(|m| m.keys().collect())
        .unwrap_or_default();
    keys.sort();
    let unknown: Vec<&str> = keys
        .into_iter()
        .filter(|k| *k == "$schema" || !props.is_some_and(|p| p.contains_key(*k)))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "profile has unsupported keys: {}",
            unknown.join("\n")
        ));
    }
    let v2 = version.is_some_and(|v| (v - 2.0).abs() < f64::EPSILON);
    if v2 {
        check_shift_defaults(profile.get("shiftDefaults"))?;
        check_gates(profile.get("gates"))?;
    }
    Ok(if v2 { 2 } else { 1 })
}

fn check_shift_defaults(sd: Option<&Value>) -> Result<(), String> {
    match kind(sd) {
        "null" => return Ok(()),
        "object" => {}
        _ => return Err("profile shiftDefaults must be null or an object".to_owned()),
    }
    let sd = sd.and_then(Value::as_object).cloned().unwrap_or_default();
    let mut keys: Vec<&String> = sd.keys().collect();
    keys.sort();
    let unknown: Vec<&str> = keys
        .into_iter()
        .filter(|k| !SHIFT_KEYS.contains(&k.as_str()))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "profile shiftDefaults has unsupported keys: {}",
            unknown.join("\n")
        ));
    }
    let one_of = |key: &str, allowed: &[&str], message: &str| match raw(sd.get(key)) {
        Some(v) if !allowed.contains(&v.as_str()) => Err(message.to_owned()),
        _ => Ok(()),
    };
    one_of(
        "verificationProfile",
        &["fast", "balanced", "strict", "custom"],
        "profile shiftDefaults.verificationProfile must be fast, balanced, strict, or custom",
    )?;
    if sd.contains_key("hours") && !matches!(kind(sd.get("hours")), "null" | "number") {
        return Err("profile shiftDefaults.hours must be an integer or null".to_owned());
    }
    one_of(
        "toolingPolicy",
        &["existing-tools", "review-missing", "auto-add"],
        "profile shiftDefaults.toolingPolicy must be existing-tools, review-missing, or auto-add",
    )?;
    one_of(
        "execution",
        &["review-first", "run-direct"],
        "profile shiftDefaults.execution must be review-first or run-direct",
    )
}

fn check_gates(gates: Option<&Value>) -> Result<(), String> {
    match kind(gates) {
        "null" => return Ok(()),
        "object" => {}
        _ => return Err("profile gates must be null or an object".to_owned()),
    }
    let g = gates.unwrap_or(&Value::Null);
    if !strings(g.get("itemGate")) {
        return Err("profile gates.itemGate must be an array of command strings".to_owned());
    }
    let Some(site) = g.get("siteInspection") else {
        return Ok(());
    };
    if !site.is_object() {
        return Err("profile gates.siteInspection must be an object".to_owned());
    }
    let every = raw(site.get("every")).unwrap_or_default();
    let n = every
        .strip_suffix(" items")
        .or_else(|| every.strip_suffix(" hours"))
        .unwrap_or_default();
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Err(
            "profile gates.siteInspection.every must be \"N items\" or \"H hours\"".to_owned(),
        );
    }
    if !strings(site.get("commands")) {
        return Err(
            "profile gates.siteInspection.commands must be an array of command strings".to_owned(),
        );
    }
    Ok(())
}

/// jq's object `+`: the right side's keys win, the left's order first.
fn merge(left: &Map<String, Value>, right: &Map<String, Value>) -> Map<String, Value> {
    let mut out = left.clone();
    for (k, v) in right {
        out.insert(k.clone(), v.clone());
    }
    out
}

/// The rules file the profile proposes over the owner's current one.
#[must_use]
pub fn proposed(
    current: &Map<String, Value>,
    profile: &Value,
    template: &Value,
    mode: Mode,
) -> Map<String, Value> {
    let rules = profile["rules"].as_object().cloned().unwrap_or_default();
    match mode {
        Mode::Fill => {
            let added: Map<String, Value> = rules
                .into_iter()
                .filter(|(k, _)| !current.contains_key(k))
                .collect();
            merge(current, &added)
        }
        Mode::Replace => {
            let kept: Map<String, Value> = current
                .iter()
                .filter(|(k, v)| v.is_object() && *k != "toolDeny" && *k != "elevation")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut out = merge(&template.as_object().cloned().unwrap_or_default(), &kept);
            out = merge(&out, &rules);
            if let Some(Value::String(s)) = current
                .get("$schema")
                .filter(|s| s.as_str().is_some_and(|t| !t.is_empty()))
            {
                out.insert("$schema".into(), Value::String(s.clone()));
            }
            out
        }
    }
}

/// Whether the rules still state the native question policy for every host's ask tool.
#[must_use]
pub fn denies_questions(rules: &Map<String, Value>) -> bool {
    rules
        .get("toolDeny")
        .and_then(Value::as_object)
        .is_some_and(|t| {
            ["AskUserQuestion", "request_user_input", "AskQuestion"]
                .iter()
                .all(|k| t.get(*k).is_some_and(Value::is_string))
        })
}

/// The built-in remembered choices.
fn builtins() -> Map<String, Value> {
    let get = |k: &str| {
        serde_json::from_str(builtin(&format!("shift.{k}")).unwrap_or("null"))
            .unwrap_or(Value::Null)
    };
    let mut m = Map::new();
    m.insert("schemaVersion".into(), Value::from(1));
    for k in SHIFT_KEYS {
        m.insert(k.into(), get(k));
    }
    m
}

/// Whether an older defaults file has the shape it was written with.
fn defaults_shape(v: &Value) -> bool {
    let Some(m) = v.as_object() else { return false };
    let is = |k: &str, allowed: &[&str]| {
        m.get(k)
            .and_then(Value::as_str)
            .is_some_and(|s| allowed.contains(&s))
    };
    m.get("schemaVersion").and_then(Value::as_f64) == Some(1.0)
        && is(
            "verificationProfile",
            &["fast", "balanced", "strict", "custom"],
        )
        && matches!(m.get("hours"), None | Some(Value::Null | Value::Number(_)))
        && is(
            "toolingPolicy",
            &["existing-tools", "review-missing", "auto-add"],
        )
        && is("execution", &["review-first", "run-direct"])
}

/// What the profile's remembered choices merge over: the rules' shift block, else an older
/// defaults file with a valid shape, else the built-ins.
#[must_use]
pub fn shift_base(rules: Option<&Value>, defaults: Option<&Value>) -> Map<String, Value> {
    if let Some(Value::Object(block)) = rules.and_then(|r| r.get("shift")) {
        let mut over = block.clone();
        over.insert("schemaVersion".into(), Value::from(1));
        return merge(&builtins(), &over);
    }
    match defaults.filter(|d| defaults_shape(d)) {
        Some(Value::Object(d)) => d.clone(),
        _ => builtins(),
    }
}

/// The rules with the profile's remembered choices in their shift block.
#[must_use]
pub fn with_shift(
    mut rules: Map<String, Value>,
    base: &Map<String, Value>,
    profile: &Value,
) -> Map<String, Value> {
    let sd = profile
        .get("shiftDefaults")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut block = base.clone();
    for k in SHIFT_KEYS {
        if let Some(v) = sd.get(k) {
            block.insert(k.into(), v.clone());
        }
    }
    block.remove("schemaVersion");
    block.remove("updatedAt");
    let current = match rules.get("shift") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    rules.insert("shift".into(), Value::Object(merge(&current, &block)));
    rules
}

/// The `## Gates` body a profile writes: the placeholder for no item gate, else the item gate
/// and, when the profile names one, the site inspection.
#[must_use]
pub fn gates_body(gates: &Value) -> String {
    let items: Vec<&str> = gates["itemGate"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if items.is_empty() {
        return "_None configured._".to_owned();
    }
    let mut out = String::from(
        "**Item gate** — runs every item, right before its commit or artifact receipt:\n\n",
    );
    for c in &items {
        put!(out, "- `{c}`\n");
    }
    if let Some(site) = gates.get("siteInspection") {
        let every = raw(site.get("every")).unwrap_or_else(|| "null".to_owned());
        put!(
            out,
            "\n**Site inspection** — the heavier batch, every {every}:\n"
        );
        let commands: Vec<&str> = site["commands"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if commands.is_empty() {
            out.push_str("\n_None configured._");
        } else {
            out.push('\n');
            for c in &commands {
                put!(out, "- `{c}`\n");
            }
        }
    }
    out.trim_end_matches('\n').to_owned()
}

/// The punch list with its `## Gates` block replaced by `body`; `None` without that heading.
#[must_use]
pub fn rewrite_gates(list: &str, body: &str) -> Option<String> {
    let lines: Vec<&str> = list
        .strip_suffix('\n')
        .unwrap_or(list)
        .split('\n')
        .collect();
    let at = lines.iter().position(|l| *l == "## Gates")?;
    let next = lines
        .iter()
        .enumerate()
        .skip(at + 1)
        .find(|(_, l)| l.starts_with("## "))
        .map_or(lines.len(), |(i, _)| i);
    let mut out = String::new();
    for l in &lines[..=at] {
        put!(out, "{l}\n");
    }
    out.push_str("\n<!-- Nightshift Setup fills this from your stack, or leaves it empty (no automated checks).\n     Item gate: runs every item, right before its commit or artifact receipt — must be green to tick.\n     Site inspection: the heavier batch (coverage, dead code, Sonar), every N items or H hours. -->\n\n");
    put!(out, "{body}\n\n");
    for l in &lines[next..] {
        put!(out, "{l}\n");
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fill_adds_only_what_the_owner_has_not_set() {
        let current = json!({"a": 1}).as_object().cloned().expect("an object");
        let profile = json!({"rules": {"a": 2, "b": 3}});
        let out = proposed(&current, &profile, &json!({}), Mode::Fill);
        assert_eq!(Value::Object(out), json!({"a": 1, "b": 3}));
    }

    #[test]
    fn the_gates_block_is_replaced_between_its_headings() {
        let list = "# P\n## Gates\nold\n## Items\n- [ ] x\n";
        let out = rewrite_gates(list, "_None configured._").expect("a gates heading");
        assert!(out.starts_with("# P\n## Gates\n\n<!--"));
        assert!(out.ends_with("_None configured._\n\n## Items\n- [ ] x\n"));
        assert_eq!(rewrite_gates("# P\n", "x"), None);
    }
}
