//! One rule of `rules.json`, found by its dotted name in the schema the plugin ships, and a value
//! for it read and checked before anything is written.

use regex::Regex;
use serde_json::{Map, Value};

/// The schema of one rule, and the keys that lead to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule<'a> {
    pub path: Vec<String>,
    schema: &'a Value,
}

/// What an object of this schema says of the key `key`.
fn member<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(found) = schema.get("properties").and_then(|p| p.get(key)) {
        return Some(found);
    }
    let by_pattern = schema
        .get("patternProperties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .find(|(pattern, _)| Regex::new(pattern).is_ok_and(|r| r.is_match(key)))
        .map(|(_, found)| found);
    by_pattern.or_else(|| schema.get("additionalProperties").filter(|a| a.is_object()))
}

/// The rule called `name` in `schema`: its keys joined with dots. A key that holds a dot itself,
/// such as a tool's, is the rest of the name.
#[must_use]
pub fn find<'a>(schema: &'a Value, name: &str) -> Option<Rule<'a>> {
    if name.is_empty() || name.starts_with('$') {
        return None;
    }
    let mut at = schema;
    let mut path = Vec::new();
    let mut rest = name;
    loop {
        let (key, after) = rest.split_once('.').unwrap_or((rest, ""));
        if key.is_empty() {
            return None;
        }
        let named = at.get("properties").and_then(|p| p.get(key)).is_some();
        let free = !named && at.get("patternProperties").is_none();
        let key = if free { rest } else { key };
        at = member(at, key)?;
        path.push(key.to_owned());
        if free || after.is_empty() {
            return (!rest.ends_with('.')).then_some(Rule { path, schema: at });
        }
        rest = after;
    }
}

/// Whether the schema's `type`, one word or several, takes `word`.
fn takes(schema: &Value, word: &str) -> bool {
    match schema.get("type") {
        Some(Value::String(t)) => t == word,
        Some(Value::Array(all)) => all.iter().any(|t| t.as_str() == Some(word)),
        _ => true,
    }
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The types a schema takes, as a sentence names them.
fn types(schema: &Value) -> String {
    match schema.get("type") {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(all)) => all
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" or "),
        _ => "value".to_owned(),
    }
}

/// What keeps `value` from being what `schema` describes; `at` is its name.
fn check(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if !takes(schema, type_of(value)) {
        return Err(format!("{at} takes a JSON {}", types(schema)));
    }
    bounded(schema, value, at)?;
    parts(schema, value, at)
}

/// The enum, minimum, length and shape `schema` names for `value`.
fn bounded(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
        if !choices.contains(value) {
            let all: Vec<String> = choices
                .iter()
                .map(|c| c.as_str().map_or_else(|| c.to_string(), str::to_owned))
                .map(|c| {
                    if c.is_empty() {
                        "an empty value".to_owned()
                    } else {
                        c
                    }
                })
                .collect();
            return Err(format!("{at} is one of: {}", all.join(", ")));
        }
    }
    let least = schema.get("minimum").and_then(Value::as_i64);
    if let (Some(least), Some(n)) = (least, value.as_i64()) {
        if n < least {
            return Err(format!("{at} is at least {least}"));
        }
    }
    let Some(text) = value.as_str() else {
        return Ok(());
    };
    let shortest = schema.get("minLength").and_then(Value::as_u64).unwrap_or(0);
    if u64::try_from(text.chars().count()).unwrap_or(u64::MAX) < shortest {
        return Err(format!("{at} cannot be empty"));
    }
    if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
        let shape =
            Regex::new(pattern).map_err(|e| format!("the shape of {at} cannot be read: {e}"))?;
        if !shape.is_match(text) {
            return Err(format!("{at} does not have the shape {pattern}"));
        }
    }
    Ok(())
}

/// Each item or member of `value`, and each key `schema` requires.
fn parts(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if let (Some(each), Some(all)) = (schema.get("items"), value.as_array()) {
        for (i, item) in all.iter().enumerate() {
            check(each, item, &format!("{at}[{i}]"))?;
        }
    }
    let Some(all) = value.as_object() else {
        return Ok(());
    };
    for (key, inner) in all {
        let name = format!("{at}.{key}");
        let each = member(schema, key).ok_or_else(|| format!("{name} is not a rule"))?;
        check(each, inner, &name)?;
    }
    let needed = schema.get("required").and_then(Value::as_array);
    for key in needed.into_iter().flatten().filter_map(Value::as_str) {
        if !all.contains_key(key) {
            return Err(format!("{at} needs {key}"));
        }
    }
    Ok(())
}

impl Rule<'_> {
    #[must_use]
    pub fn name(&self) -> String {
        self.path.join(".")
    }

    /// The value `text` gives this rule: the text itself for one that takes words, JSON for any
    /// other.
    ///
    /// # Errors
    /// What the rule takes instead.
    pub fn read(&self, text: &str) -> Result<Value, String> {
        let name = self.name();
        let value = if takes(self.schema, "string") {
            Value::String(text.to_owned())
        } else {
            serde_json::from_str(text)
                .map_err(|_| format!("{name} takes a JSON {}", types(self.schema)))?
        };
        check(self.schema, &value, &name)?;
        Ok(value)
    }

    /// What `doc` holds for this rule.
    #[must_use]
    pub fn of<'v>(&self, doc: &'v Map<String, Value>) -> Option<&'v Value> {
        let (first, rest) = self.path.split_first()?;
        rest.iter().try_fold(doc.get(first)?, |at, key| at.get(key))
    }

    /// Set this rule in `doc`, or with `None` take it out, with each block that is then empty.
    ///
    /// # Errors
    /// A block on the way holds something other than an object.
    pub fn put(&self, doc: &mut Map<String, Value>, value: Option<&Value>) -> Result<(), String> {
        put(doc, &self.path, value).map_err(|key| format!("{key} in the rules file is not a block"))
    }
}

fn put(doc: &mut Map<String, Value>, path: &[String], value: Option<&Value>) -> Result<(), String> {
    let Some((key, rest)) = path.split_first() else {
        return Ok(());
    };
    if rest.is_empty() {
        match value {
            Some(v) => {
                doc.insert(key.clone(), v.clone());
            }
            None => {
                doc.shift_remove(key);
            }
        }
        return Ok(());
    }
    if value.is_none() && !doc.contains_key(key) {
        return Ok(());
    }
    let block = doc
        .entry(key.clone())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| key.clone())?;
    put(block, rest, value)?;
    if value.is_none() && block.is_empty() {
        doc.shift_remove(key);
    }
    Ok(())
}

/// How a setting's value is given on a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// On or off.
    Switch,
    /// A whole number, from the schema's minimum when it names one.
    Number,
    /// One of the words the schema lists.
    Choice,
    /// Words of the person's own.
    Text,
    /// A list or a block, written as JSON.
    Json,
}

impl Kind {
    /// Its name, as the app's contract spells it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::Number => "number",
            Self::Choice => "choice",
            Self::Text => "text",
            Self::Json => "json",
        }
    }
}

/// One setting of the rules file: the name `ns set-rule` takes, how its value is given, and what the
/// schema says of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub name: String,
    pub kind: Kind,
    /// For a choice, the words it takes, in the schema's order.
    pub choices: Vec<String>,
    /// For a number, the least it takes.
    pub minimum: Option<i64>,
    /// For a number, whether it may also be left empty.
    pub nullable: bool,
    pub description: String,
}

/// The types a schema names, one word or several.
fn type_words(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn leaf(name: String, schema: &Value) -> Leaf {
    let types = type_words(schema);
    let not_null: Vec<&str> = types.iter().copied().filter(|t| *t != "null").collect();
    let choices: Vec<String> =
        schema
            .get("enum")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |all| {
                all.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
    let kind = match not_null.as_slice() {
        _ if !choices.is_empty() => Kind::Choice,
        ["boolean"] => Kind::Switch,
        ["integer"] => Kind::Number,
        ["string"] => Kind::Text,
        _ => Kind::Json,
    };
    Leaf {
        name,
        kind,
        choices,
        minimum: schema.get("minimum").and_then(Value::as_i64),
        nullable: kind == Kind::Number && types.contains(&"null"),
        description: schema
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    }
}

fn walk(schema: &Value, at: &str, skip: &[&str], out: &mut Vec<Leaf>) {
    let Some(named) = schema.get("properties").and_then(Value::as_object) else {
        out.push(leaf(at.to_owned(), schema));
        return;
    };
    for (key, inner) in named {
        let name = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        if key.starts_with('$') || skip.contains(&name.as_str()) {
            continue;
        }
        walk(inner, &name, skip, out);
    }
}

/// Every setting `schema` describes, in its order: each named key that holds no further named keys,
/// by the full name [`find`] takes. A block of free keys, such as a list of custom agents, is one
/// setting written as JSON. The blocks `skip` names are left out with all they hold.
#[must_use]
pub fn leaves(schema: &Value, skip: &[&str]) -> Vec<Leaf> {
    let mut out = Vec::new();
    walk(schema, "", skip, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: &str =
        include_str!("../../../../plugins/nightshift/config/nightshift-rules.schema.json");
    const TEMPLATE: &str =
        include_str!("../../../../plugins/nightshift/config/nightshift-rules-template.json");

    fn schema() -> Value {
        serde_json::from_str(SCHEMA).expect("the schema is JSON")
    }

    #[test]
    fn every_rule_the_template_ships_is_found_and_takes_its_own_value() {
        fn leaves(prefix: &str, v: &Value, out: &mut Vec<(String, Value)>) {
            match v {
                Value::Object(o) => {
                    for (k, inner) in o.iter().filter(|(k, _)| !k.starts_with('$')) {
                        let name = if prefix.is_empty() {
                            k.clone()
                        } else {
                            format!("{prefix}.{k}")
                        };
                        leaves(&name, inner, out);
                    }
                }
                leaf => out.push((prefix.to_owned(), leaf.clone())),
            }
        }
        let schema = schema();
        let mut all = Vec::new();
        leaves(
            "",
            &serde_json::from_str(TEMPLATE).expect("the template is JSON"),
            &mut all,
        );
        assert!(all.len() > 40);
        for (name, value) in all {
            let rule = find(&schema, &name).unwrap_or_else(|| panic!("{name} is not found"));
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            assert_eq!(rule.read(&text), Ok(value), "{name}");
        }
    }

    #[test]
    fn a_wrong_name_or_value_is_refused_with_what_the_rule_takes() {
        let schema = schema();
        for name in [
            "elevation.daemon.policy",
            "stallMax.x",
            "$schema",
            "",
            "shift.",
            "nope",
        ] {
            assert!(find(&schema, name).is_none(), "{name}");
        }
        let read = |name: &str, text: &str| {
            find(&schema, name)
                .unwrap_or_else(|| panic!("{name} is a rule"))
                .read(text)
        };
        assert!(read("elevation.daemons.policy", "yes").is_err_and(|e| e.contains("deny, allow")));
        assert!(read("stallMax", "-1").is_err());
        assert!(read("stallMax", "many").is_err_and(|e| e.contains("integer")));
        assert!(read("receiptsAutoCommit", "true").is_ok());
        assert_eq!(
            find(&schema, "toolDeny.mcp__a.b").map(|r| r.path),
            Some(vec!["toolDeny".to_owned(), "mcp__a.b".to_owned()])
        );
    }

    #[test]
    fn a_rule_is_set_and_taken_out_beside_the_others() {
        let schema = schema();
        let rule = find(&schema, "elevation.daemons.policy").expect("a rule");
        let mut doc: Map<String, Value> =
            serde_json::from_str(r#"{"stallMax": 2}"#).expect("parses");
        rule.put(&mut doc, Some(&"allow".into())).expect("set");
        assert_eq!(rule.of(&doc), Some(&"allow".into()));
        rule.put(&mut doc, None).expect("taken out");
        assert_eq!(Value::Object(doc).to_string(), r#"{"stallMax":2}"#);
    }

    #[test]
    fn every_setting_of_the_schema_is_listed_with_how_it_is_given() {
        let schema = serde_json::json!({
            "properties": {
                "$schema": { "type": "string" },
                "stallMax": { "type": "integer", "minimum": 0, "description": "Stalls." },
                "shift": { "type": "object", "properties": {
                    "hours": { "type": ["integer", "null"] },
                    "isolation": { "type": "string", "enum": ["none", "worktree"] },
                    "commit": { "type": "boolean" },
                    "copyIn": { "type": "array", "items": { "type": "string" } }
                } },
                "plan": { "type": "object", "properties": { "contract": { "type": "string" } } }
            }
        });
        let all = leaves(&schema, &["plan"]);
        let named: Vec<(&str, Kind)> = all.iter().map(|l| (l.name.as_str(), l.kind)).collect();
        assert_eq!(
            named,
            [
                ("stallMax", Kind::Number),
                ("shift.hours", Kind::Number),
                ("shift.isolation", Kind::Choice),
                ("shift.commit", Kind::Switch),
                ("shift.copyIn", Kind::Json),
            ]
        );
        assert!(all[1].nullable && !all[0].nullable);
        assert_eq!(all[0].minimum, Some(0));
        assert_eq!(all[2].choices, ["none", "worktree"]);
        for l in &all {
            assert!(
                find(&schema, &l.name).is_some(),
                "{} is found by its name",
                l.name
            );
        }
    }
}
