//! One rule of `rules.json`, found by its dotted name in the schema the plugin ships, and a value
//! for it read and checked before anything is written.

use crate::agent_identity::SEAT_PARTS;
use regex::Regex;
use serde_json::{Map, Value};

use crate::closest::closest;
use crate::rule_effect::{self, Names};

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
    let named: Vec<&str> = type_words(schema)
        .into_iter()
        .map(|t| match t {
            "string" => "words",
            "integer" => "a whole number",
            "number" => "a number",
            "boolean" => "true or false",
            "array" => "a list",
            "object" => "a block of fields",
            "null" => "null for none",
            other => other,
        })
        .collect();
    if named.is_empty() {
        "a value".to_owned()
    } else {
        named.join(", or ")
    }
}

/// What keeps `value` from being what `schema` describes; `at` is its name, and `listed` whether it
/// is an entry of a list or a part of one.
fn check(schema: &Value, value: &Value, at: &str, listed: bool) -> Result<(), String> {
    if !takes(schema, type_of(value)) {
        return Err(format!("{at} takes {}", types(schema)));
    }
    bounded(schema, value, at)?;
    parts(schema, value, at, listed)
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
            return Err(rule_effect::shape(at).map_or_else(
                || format!("{at} does not have the shape {pattern}"),
                |words| format!("{at} is {words}"),
            ));
        }
    }
    Ok(())
}

/// Each entry of the list `all`, by its place in it: what an entry is, that it is not blank, and,
/// where the schema wants each once, that it is not there already.
fn entries(schema: &Value, all: &[Value], at: &str) -> Result<(), String> {
    let Some(each) = schema.get("items") else {
        return Ok(());
    };
    let once = schema.get("uniqueItems") == Some(&Value::Bool(true));
    for (i, item) in all.iter().enumerate() {
        let name = format!("entry {} of {at}", i + 1);
        if item.as_str().is_some_and(|text| text.trim().is_empty()) {
            return Err(format!("{name} is empty"));
        }
        check(each, item, &name, true)?;
        if once && all[..i].contains(item) {
            return Err(format!("{name} is in the list already"));
        }
    }
    Ok(())
}

/// Each entry or member of `value`, and each key `schema` requires.
fn parts(schema: &Value, value: &Value, at: &str, listed: bool) -> Result<(), String> {
    if let Some(all) = value.as_array() {
        entries(schema, all, at)?;
    }
    let Some(all) = value.as_object() else {
        return Ok(());
    };
    for (key, inner) in all {
        let name = if listed {
            format!("{key} of {at}")
        } else {
            format!("{at}.{key}")
        };
        let each = member(schema, key).ok_or_else(|| {
            if schema.get("patternProperties").is_some() {
                let words = rule_effect::shape(at).unwrap_or("of another shape");
                format!("{key:?} cannot be a name in {at}: a name is {words}")
            } else {
                format!("there is no rule named {name}")
            }
        })?;
        check(each, inner, &name, listed)?;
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

    /// Whether the rule is a block whose [`SEAT_PARTS`] parts together say who works.
    #[must_use]
    pub fn is_seat(&self) -> bool {
        is_seat(self.schema)
    }

    /// The value `text` gives this rule: the text itself for one that takes words, JSON for any
    /// other. A seat names each of its parts, the ones left out as none.
    ///
    /// # Errors
    /// What the rule takes instead.
    pub fn read(&self, text: &str) -> Result<Value, String> {
        let name = self.name();
        let value = if takes(self.schema, "string") {
            Value::String(text.to_owned())
        } else {
            serde_json::from_str(text).map_err(|_| {
                let written = match self.schema.get("type").and_then(Value::as_str) {
                    Some("array") => ", written as JSON, such as [\"one\", \"two\"]",
                    Some("object") => ", written as JSON",
                    _ => "",
                };
                format!("{name} takes {}{written}", types(self.schema))
            })?
        };
        check(self.schema, &value, &name, false)?;
        Ok(if self.is_seat() {
            whole_seat(value)
        } else {
            value
        })
    }

    /// What keeps `value`, as a rules file holds it, from being one this rule takes. A number or a
    /// switch written in quotes is read as the one it spells.
    ///
    /// # Errors
    /// What the rule takes instead.
    pub fn held(&self, value: &Value) -> Result<(), String> {
        match value {
            Value::String(text) => self.read(text).map(|_| ()),
            _ => check(self.schema, value, &self.name(), false),
        }
    }

    /// What `doc` holds for this rule; for a seat, the parts of it that are there.
    #[must_use]
    pub fn of(&self, doc: &Map<String, Value>) -> Option<Value> {
        let (first, rest) = self.path.split_first()?;
        let held = rest
            .iter()
            .try_fold(doc.get(first)?, |at, key| at.get(key))?;
        if !self.is_seat() {
            return Some(held.clone());
        }
        let parts: Map<String, Value> = SEAT_PARTS
            .iter()
            .filter_map(|part| Some(((*part).to_owned(), held.get(*part)?.clone())))
            .collect();
        (!parts.is_empty()).then_some(Value::Object(parts))
    }

    /// What `docs`, the one that answers first at the front, say of this rule together: the value of
    /// the first that has one, and for a seat each part from the first that has that part.
    #[must_use]
    pub fn among(&self, docs: &[&Map<String, Value>]) -> Option<Value> {
        let mut held = docs.iter().filter_map(|doc| self.of(doc));
        let first = held.next()?;
        if !self.is_seat() {
            return Some(first);
        }
        let mut seat = first;
        for later in held {
            if let (Some(seat), Value::Object(later)) = (seat.as_object_mut(), later) {
                for (part, value) in later {
                    seat.entry(part).or_insert(value);
                }
            }
        }
        Some(whole_seat(seat))
    }

    /// Set this rule in `doc`, or with `None` take it out, with each block that is then empty. A seat
    /// is set and taken out by its parts, so what else its block holds stays.
    ///
    /// # Errors
    /// A block on the way holds something other than an object.
    pub fn put(&self, doc: &mut Map<String, Value>, value: Option<&Value>) -> Result<(), String> {
        let not_a_block = |key: String| format!("{key} in the rules file is not a block");
        if !self.is_seat() {
            return put(doc, &self.path, value).map_err(not_a_block);
        }
        let given = value.and_then(Value::as_object);
        let others = given
            .into_iter()
            .flat_map(Map::keys)
            .map(String::as_str)
            .filter(|key| !SEAT_PARTS.contains(key));
        for part in SEAT_PARTS.into_iter().chain(others) {
            let mut path = self.path.clone();
            path.push(part.to_owned());
            put(doc, &path, given.and_then(|v| v.get(part))).map_err(not_a_block)?;
        }
        Ok(())
    }
}

/// `value`, the parts of a seat, with each part it leaves out as none.
fn whole_seat(mut value: Value) -> Value {
    if let Some(parts) = value.as_object_mut() {
        for part in SEAT_PARTS {
            parts
                .entry(part)
                .or_insert_with(|| Value::String(String::new()));
        }
    }
    value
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
    /// A list of words of the person's own.
    Words,
    /// A list picked from known words.
    Picks,
    /// A list of folders or files.
    Paths,
    /// An agent with its model and effort: the [`SEAT_PARTS`] parts of a block, set together.
    Seat,
    /// A list of agents, each with its model and effort.
    Seats,
    /// A list of rows with the same fields.
    Rows,
    /// A block of entries, each under a name of the person's own, with the same fields.
    Entries,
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
            Self::Words => "words",
            Self::Picks => "picks",
            Self::Paths => "paths",
            Self::Seat => "seat",
            Self::Seats => "seats",
            Self::Rows => "rows",
            Self::Entries => "entries",
        }
    }
}

/// One field of a row or of a named entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Its name in the entry; a dot leads into a block of it.
    pub name: String,
    pub kind: Kind,
    pub choices: Vec<String>,
    pub minimum: Option<i64>,
    /// An entry without it is refused.
    pub required: bool,
    pub description: String,
}

/// One setting of the rules file: the name `ns set-rule` takes, how its value is given, and what the
/// schema says of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub name: String,
    pub kind: Kind,
    /// For a choice and for picks, the words it takes, in the schema's order. For a seat and a list of
    /// seats, the agents the project added that can take it.
    pub choices: Vec<String>,
    /// For picks, whether a word that is not among them is taken too.
    pub open: bool,
    /// For a list, whether its order counts.
    pub ordered: bool,
    /// For words and for a list of paths, what each path names on the disk.
    pub path: Option<Names>,
    /// For rows and entries, what one of them holds.
    pub fields: Vec<Field>,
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

/// The words a schema lists for a value.
fn listed_words(schema: &Value) -> Vec<String> {
    let all = schema.get("enum").and_then(Value::as_array);
    all.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn description(schema: &Value) -> String {
    schema
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Whether a block of this schema says who works.
fn is_seat(schema: &Value) -> bool {
    let named = schema.get("properties");
    named.is_some_and(|p| SEAT_PARTS.iter().all(|part| p.get(part).is_some()))
}

/// How a value of `schema` is given for the setting `name`; `None` for one no screen can draw.
fn kind_of(name: &str, schema: &Value) -> Option<Kind> {
    let types = type_words(schema);
    let not_null: Vec<&str> = types.into_iter().filter(|t| *t != "null").collect();
    match not_null.as_slice() {
        ["boolean"] => Some(Kind::Switch),
        ["integer"] => Some(Kind::Number),
        ["string"] if schema.get("enum").is_some() => Some(Kind::Choice),
        ["string"] => Some(Kind::Text),
        ["object"] if schema.get("patternProperties").is_some() => Some(Kind::Entries),
        ["array"] => {
            let each = schema.get("items")?;
            if is_seat(each) {
                Some(Kind::Seats)
            } else if each.get("properties").is_some() {
                Some(Kind::Rows)
            } else if each.get("enum").is_some() {
                Some(Kind::Picks)
            } else if rule_effect::path(name).is_some() {
                Some(Kind::Paths)
            } else {
                Some(Kind::Words)
            }
        }
        _ => None,
    }
}

/// The fields an entry of `schema` holds, those of a block inside it by their dotted names.
fn fields(schema: &Value, at: &str, out: &mut Vec<Field>) {
    let needed = schema.get("required").and_then(Value::as_array);
    let named = schema.get("properties").and_then(Value::as_object);
    for (key, inner) in named.into_iter().flatten() {
        let name = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        if inner.get("properties").is_some() {
            fields(inner, &name, out);
        } else if let Some(kind) = kind_of(&name, inner) {
            out.push(Field {
                kind,
                choices: listed_words(inner),
                minimum: inner.get("minimum").and_then(Value::as_i64),
                // A block that may be left out needs none of what it holds.
                required: at.is_empty()
                    && needed.is_some_and(|all| all.iter().any(|k| k.as_str() == Some(key))),
                description: description(inner),
                name,
            });
        }
    }
}

/// The setting `name` of `schema` with the kind `kind`.
fn leaf(name: &str, schema: &Value, kind: Kind) -> Leaf {
    let each = match kind {
        Kind::Picks | Kind::Rows => schema.get("items"),
        Kind::Entries => schema
            .get("patternProperties")
            .and_then(Value::as_object)
            .and_then(|all| all.values().next()),
        _ => None,
    };
    let mut holds = Vec::new();
    if let Some(each) = each {
        fields(each, "", &mut holds);
    }
    Leaf {
        kind,
        choices: listed_words(each.unwrap_or(schema)),
        open: false,
        ordered: type_words(schema).contains(&"array") && rule_effect::ordered(name),
        path: rule_effect::path(name),
        fields: holds,
        minimum: schema.get("minimum").and_then(Value::as_i64),
        nullable: kind == Kind::Number && type_words(schema).contains(&"null"),
        description: description(schema),
        name: name.to_owned(),
    }
}

fn walk(schema: &Value, at: &str, skip: &[&str], out: &mut Vec<Leaf>) {
    let Some(named) = schema.get("properties").and_then(Value::as_object) else {
        out.extend(kind_of(at, schema).map(|kind| leaf(at, schema, kind)));
        return;
    };
    let seat = is_seat(schema);
    if seat {
        out.push(leaf(at, schema, Kind::Seat));
    }
    for (key, inner) in named {
        let name = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        let part = seat && SEAT_PARTS.contains(&key.as_str());
        if part || key.starts_with('$') || skip.contains(&name.as_str()) {
            continue;
        }
        walk(inner, &name, skip, out);
    }
}

/// Every setting `schema` describes, in its order: each named key that holds no further named keys,
/// by the full name [`find`] takes, and one for the parts of a block that together say who works. A
/// block of free keys, such as the agents a person adds, is one setting. The blocks `skip` names are
/// left out with all they hold.
#[must_use]
pub fn leaves(schema: &Value, skip: &[&str]) -> Vec<Leaf> {
    let mut out = Vec::new();
    walk(schema, "", skip, &mut out);
    out
}

/// That `schema` has no rule called `said`, and the ones that come closest to it.
#[must_use]
pub fn no_rule(schema: &Value, said: &str) -> String {
    let mut names = Vec::new();
    for leaf in leaves(schema, &[]) {
        if leaf.kind == Kind::Seat {
            names.extend(SEAT_PARTS.map(|part| format!("{}.{part}", leaf.name)));
        }
        names.push(leaf.name);
    }
    let refused = format!("there is no rule named {said}");
    let like = closest(said, &names);
    if like.is_empty() {
        refused
    } else {
        format!("{refused}; rules like it: {}", like.join(", "))
    }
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
        assert!(read("stallMax", "many").is_err_and(|e| e.contains("whole number")));
        assert!(read("receiptsAutoCommit", "true").is_ok());
        assert_eq!(
            find(&schema, "toolDeny.mcp__a.b").map(|r| r.path),
            Some(vec!["toolDeny".to_owned(), "mcp__a.b".to_owned()])
        );
    }

    #[test]
    fn a_tool_selection_is_a_switch_and_a_list_of_tool_names_for_a_host_that_can_select() {
        let schema = schema();
        let read = |name: &str, text: &str| {
            find(&schema, name)
                .unwrap_or_else(|| panic!("{name} is a rule"))
                .read(text)
        };
        assert_eq!(
            read("agents.toolSelection.claude.enabled", "true"),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            read("agents.toolSelection.codex.tools", r#"["view_image"]"#),
            Ok(serde_json::json!(["view_image"]))
        );
        let features = r#"["image_generation","goals","sleep_tool","tool_suggest"]"#;
        assert_eq!(
            read("agents.toolSelection.codex.tools", features),
            Ok(serde_json::from_str::<Value>(features).expect("JSON"))
        );
        assert!(read("agents.toolSelection.claude.enabled", "yes").is_err());
        assert_eq!(
            read("agents.toolSelection.claude.tools", r#"["Bash", "Read,Edit"]"#),
            Err("entry 2 of agents.toolSelection.claude.tools is one tool's name, with no comma or space in it, such as Read".to_owned())
        );
        assert!(read("agents.toolSelection.claude.tools", r#"[""]"#).is_err());
        assert!(read("agents.toolSelection.codex.enabled", "yes").is_err());
        assert!(read("agents.toolSelection.codex.tools", r#"["web_search,apps"]"#).is_err());
        let families = "web_search, view_image, subagents, update_plan, request_user_input, apps, \
                        image_generation, goals, sleep_tool, tool_suggest";
        assert!(read("agents.toolSelection.codex.tools", r#"["websearch"]"#)
            .is_err_and(|e| e.contains(families)));
        assert!(find(&schema, "agents.toolSelection.cursor.enabled").is_none());
    }

    #[test]
    fn the_template_ships_tool_selection_off_and_an_empty_codex_list() {
        let template: Value = serde_json::from_str(TEMPLATE).expect("the template is JSON");
        let selection = &template["agents"]["toolSelection"];
        assert_eq!(selection["claude"]["enabled"], Value::Bool(false));
        assert_eq!(
            selection["codex"],
            serde_json::json!({ "enabled": false, "tools": [] })
        );
    }

    #[test]
    fn a_rule_is_set_and_taken_out_beside_the_others() {
        let schema = schema();
        let rule = find(&schema, "elevation.daemons.policy").expect("a rule");
        let mut doc: Map<String, Value> =
            serde_json::from_str(r#"{"stallMax": 2}"#).expect("parses");
        rule.put(&mut doc, Some(&"allow".into())).expect("set");
        assert_eq!(rule.of(&doc), Some("allow".into()));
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
                ("shift.copyIn", Kind::Paths),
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

    #[test]
    fn every_setting_the_plugin_ships_is_one_a_screen_can_draw() {
        fn names(schema: &Value, at: &str, out: &mut Vec<String>) {
            let Some(named) = schema.get("properties").and_then(Value::as_object) else {
                out.push(at.to_owned());
                return;
            };
            for (key, inner) in named.iter().filter(|(key, _)| !key.starts_with('$')) {
                let at = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                names(inner, &at, out);
            }
        }
        let schema = schema();
        let all = leaves(&schema, &[]);
        let of = |name: &str| all.iter().find(|l| l.name == name);
        let mut there = Vec::new();
        names(&schema, "", &mut there);
        // Who works a list is no setting: the page of the plan or the shift draws it.
        there.retain(|name| name != crate::own_parts::TEAM_RULE);
        for name in there {
            // The three parts of a seat are given together, under the block's name.
            let seat = name
                .rsplit_once('.')
                .filter(|(_, part)| SEAT_PARTS.contains(part))
                .and_then(|(block, _)| of(block));
            assert!(
                of(&name).or(seat).is_some(),
                "{name} has no kind a screen draws"
            );
        }
        let kind = |name: &str| of(name).map(|l| l.kind);
        assert_eq!(kind("planRoom.blockedTools"), Some(Kind::Words));
        assert_eq!(kind("catalogs.gates.paths"), Some(Kind::Paths));
        assert_eq!(kind("agents.builder"), Some(Kind::Seat));
        assert_eq!(kind("agents.builder.fallback"), Some(Kind::Seats));
        let sections = of("handoff.sections").expect("a setting");
        assert_eq!(sections.kind, Kind::Picks);
        assert!(sections.ordered && sections.choices.contains(&"baseline".to_owned()));
        let custom = of("agents.custom").expect("a setting");
        let held: Vec<(&str, bool)> = custom
            .fields
            .iter()
            .map(|f| (f.name.as_str(), f.required))
            .collect();
        assert_eq!(custom.kind, Kind::Entries);
        assert_eq!(held[0], ("command", true));
        assert!(held.contains(&("usage.inputTokens", false)), "{held:?}");
        let limits = of("retention.policies").expect("a setting");
        assert_eq!(limits.kind, Kind::Rows);
        assert!(limits.fields[0].kind == Kind::Choice && limits.fields[0].required);
    }

    #[test]
    fn a_list_is_refused_with_the_entry_that_is_wrong() {
        let schema = schema();
        let refused = |name: &str, text: &str| {
            find(&schema, name)
                .unwrap_or_else(|| panic!("{name} is a rule"))
                .read(text)
                .expect_err("it is refused")
        };
        let blank = refused("shift.copyIn", r#"[".env", " "]"#);
        assert!(blank.contains("entry 2 of shift.copyIn"), "{blank}");
        let unknown = refused("handoff.sections", r#"["items", "weather"]"#);
        assert!(
            unknown.contains("entry 2") && unknown.contains("baseline"),
            "{unknown}"
        );
        let twice = refused("handoff.sections", r#"["items", "usage", "items"]"#);
        assert!(twice.contains("entry 3"), "{twice}");
        let field = refused(
            "retention.policies",
            r#"[{"category": "receipts"}, {"category": "receipts", "maxCount": -1}]"#,
        );
        assert!(field.contains("maxCount of entry 2"), "{field}");
        let name = refused("agents.custom", r#"{"My Agent": {"command": "x"}}"#);
        assert!(
            name.contains("My Agent") && name.contains("hyphens"),
            "{name}"
        );
    }

    #[test]
    fn a_seat_is_set_whole_and_the_rest_of_its_block_stays() {
        let schema = schema();
        let rule = find(&schema, "agents.coordinator").expect("a rule");
        let doc = |text: &str| -> Map<String, Value> { serde_json::from_str(text).expect("JSON") };
        let project = doc(
            r#"{"agents": {"coordinator": {"host": "claude", "model": "opus", "fallback": [{"host": "codex"}]}}}"#,
        );
        let seat = |host: &str, model: &str| serde_json::json!({ "host": host, "connection": "", "model": model, "effort": "" });
        let mut changed = project.clone();
        let cursor = rule.read(r#"{"host": "cursor"}"#).expect("a seat");
        rule.put(&mut changed, Some(&cursor)).expect("set");
        assert_eq!(rule.of(&changed), Some(seat("cursor", "")), "no old model");
        let fallback = |doc: &Map<String, Value>| {
            doc["agents"]["coordinator"]["fallback"][0]["host"] == "codex"
        };
        assert!(fallback(&changed));
        rule.put(&mut changed, None).expect("taken out");
        assert!(rule.of(&changed).is_none() && fallback(&changed));

        // A narrower file that names the model alone leaves the host to the wider one.
        let own = doc(r#"{"agents": {"coordinator": {"model": "sonnet"}}}"#);
        assert_eq!(
            rule.among(&[&own, &project]),
            Some(seat("claude", "sonnet"))
        );
    }
}
