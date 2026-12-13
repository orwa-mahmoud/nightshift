//! The remembered composition choices: verification profile, hours, tooling policy and execution.
//! They live in the shift block of `rules.json`; an older `shift-defaults.json` is still read until
//! it is migrated, and the rules win where both state a choice.

use serde_json::Value;

/// The verification profiles a composed shift can run with.
pub const PROFILES: [&str; 4] = ["fast", "balanced", "strict", "custom"];
/// What a shift may do about tooling the project does not have.
pub const TOOLING: [&str; 3] = ["existing-tools", "review-missing", "auto-add"];
/// Whether a composed shift is reviewed before it starts.
pub const EXECUTIONS: [&str; 2] = ["review-first", "run-direct"];
use crate::json::canonical;

/// The remembered choices, each as compact JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub profile: String,
    pub hours: String,
    pub tooling: String,
    pub execution: String,
    pub updated: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            profile: "\"fast\"".into(),
            hours: "null".into(),
            tooling: "\"auto-add\"".into(),
            execution: "\"run-direct\"".into(),
            updated: "null".into(),
        }
    }
}

/// The choices the rules' shift block states, as text: the value of each named field.
pub trait ShiftBlock {
    fn get(&self, key: &str) -> Option<String>;
}

fn text_in(value: &Value, allowed: &[&str]) -> Option<String> {
    let s = value.as_str()?;
    allowed.contains(&s).then(|| format!("\"{s}\""))
}

/// Read the choices from the older file's text, then the rules. `bad` is set when the older file
/// was there but not usable; then only the built-ins and the rules answer.
#[must_use]
pub fn read(legacy: Option<&str>, rules: Option<&dyn ShiftBlock>) -> (Defaults, bool) {
    let mut d = Defaults::default();
    let bad = legacy.is_some_and(|text| !read_legacy(text, &mut d));
    if bad {
        d = Defaults::default();
    }
    if let Some(rules) = rules {
        apply_rules(&mut d, rules);
    }
    (d, bad)
}

/// The older file's choices into `d`; whether every field was usable.
fn read_legacy(text: &str, d: &mut Defaults) -> bool {
    let Ok(Value::Object(doc)) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let mut ok = true;
    for (key, value) in &doc {
        ok &= legacy_field(d, key, value);
    }
    ok
}

/// One field of the older file into `d`; whether it was usable.
fn legacy_field(d: &mut Defaults, key: &str, value: &Value) -> bool {
    match key {
        "schemaVersion" => value == &Value::from(1),
        "verificationProfile" => text_in(value, &PROFILES).map(|v| d.profile = v).is_some(),
        "hours" => {
            if value.is_null() {
                d.hours = "null".into();
                true
            } else {
                value.as_u64().map(|h| d.hours = h.to_string()).is_some()
            }
        }
        "toolingPolicy" => text_in(value, &TOOLING).map(|v| d.tooling = v).is_some(),
        "execution" => text_in(value, &EXECUTIONS)
            .map(|v| d.execution = v)
            .is_some(),
        "updatedAt" => value
            .as_str()
            .map(|_| d.updated = canonical(value))
            .is_some(),
        _ => true,
    }
}

/// The choices the rules state, over what `d` holds.
fn apply_rules(d: &mut Defaults, rules: &dyn ShiftBlock) {
    let pick = |key: &str, allowed: &[&str]| {
        rules
            .get(key)
            .filter(|v| allowed.contains(&v.as_str()))
            .map(|v| format!("\"{v}\""))
    };
    if let Some(v) = pick("verificationProfile", &PROFILES) {
        d.profile = v;
    }
    match rules.get("hours").as_deref() {
        Some("null") => d.hours = "null".into(),
        Some(h) if !h.is_empty() && h.bytes().all(|b| b.is_ascii_digit()) => {
            h.clone_into(&mut d.hours);
        }
        _ => {}
    }
    if let Some(v) = pick("toolingPolicy", &TOOLING) {
        d.tooling = v;
    }
    if let Some(v) = pick("execution", &EXECUTIONS) {
        d.execution = v;
    }
}

impl Defaults {
    /// The choices as canonical JSON.
    #[must_use]
    pub fn json(&self) -> String {
        let text = format!(
            "{{\"execution\":{},\"hours\":{},\"schemaVersion\":1,\"toolingPolicy\":{},\"updatedAt\":{},\"verificationProfile\":{}}}",
            self.execution, self.hours, self.tooling, self.updated, self.profile
        );
        serde_json::from_str::<Value>(&text)
            .map(|v| canonical(&v))
            .unwrap_or(text)
    }
}
