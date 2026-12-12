//! Claude Code's Remote Control setting in the owner's user settings: how the file states it, and
//! the same text with it turned on, every other byte kept.

use regex::Regex;

/// The settings key that connects every session to Remote Control at startup.
pub const KEY: &str = "remoteControlAtStartup";

/// The key's value as a JSON reader sees it, `None` when the text does not parse.
#[must_use]
pub fn value(text: &str) -> Option<&'static str> {
    let doc: serde_json::Value = serde_json::from_str(text).ok()?;
    let Some(map) = doc.as_object() else {
        return Some("not-object");
    };
    Some(match map.get(KEY) {
        None => "absent",
        Some(serde_json::Value::Bool(true)) => "true",
        Some(serde_json::Value::Bool(false)) => "false",
        Some(_) => "other",
    })
}

/// The settings text with the key set to true, changing as little as possible.
#[must_use]
pub fn turned_on(original: &str, state: &str) -> Option<String> {
    let member = format!("\"{KEY}\": true");
    if state == "false" {
        let re = Regex::new(&format!("\"{KEY}\"[[:space:]]*:[[:space:]]*false")).ok()?;
        let found = re.find(original)?;
        let with = format!(
            "{}true",
            &found.as_str()[..found.as_str().len() - "false".len()]
        );
        return Some(original.replacen(found.as_str(), &with, 1));
    }
    if state != "absent" {
        return None;
    }
    let empty = Regex::new(r"^[[:space:]]*\{[[:space:]]*\}").ok()?;
    if let Some(found) = empty.find(original) {
        return Some(original.replacen(found.as_str(), &format!("{{\n  {member}\n}}"), 1));
    }
    Some(original.replacen('{', &format!("{{\n  {member},"), 1))
}
