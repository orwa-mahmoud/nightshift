//! The settings a shift copied when it started: each value, where it came from, and the project
//! bans that still tighten it. A later project value that is not a new ban does not replace one
//! held here. A loosened ban stays as tight as it was.

use serde_json::{json, Map, Value};

use crate::profile::kept_with;
use crate::resolve::CATEGORIES;
use crate::rules::{Kind, Row, AGENTS_BLOCK};

/// The three lists a new project ban can add to.
pub const KEPT: [&str; 3] = ["forbiddenCommands", "neverCommitPatterns", "protectedDirs"];

/// Whose value a frozen setting has.
pub const OWN: &str = "own";
pub const PROFILE: &str = "profile";
pub const PROJECT: &str = "project";
pub const BUILT_IN: &str = "built-in";

/// The word a permission takes when it is denied.
pub const DENY: &str = "deny";

/// One setting as the shift holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct FrozenSetting {
    pub name: String,
    pub value: Value,
    pub source: String,
    /// The profile key, when `source` is [`PROFILE`].
    pub from: Option<String>,
    /// The value Nightshift ships with, so a later profile apply can fall back to it.
    pub built_in: Option<Value>,
}

/// The project bans recorded when the shift started, and the categories whose policy it took
/// from the project or from what Nightshift ships with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BansFromProject {
    pub forbidden_commands: String,
    pub never_commit_patterns: String,
    pub protected_dirs: String,
    pub elevation: Vec<String>,
}

/// One catalog entry the profile picked, with the text in force at start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub key: String,
    pub text: String,
}

/// Every setting in force when the shift started, and what still tightens it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Freeze {
    pub profile_key: Option<String>,
    pub profile_title: Option<String>,
    pub profile_copy: Option<String>,
    /// The rules in force beneath the shift's own file.
    pub rules: Map<String, Value>,
    /// The project's rules as they stood at start, for a later apply of a profile.
    pub project_rules: Map<String, Value>,
    /// The project's rules with the profile laid over them, beneath the member settings.
    pub beneath_member: Map<String, Value>,
    /// The member settings the shift selects, by name.
    pub member: Option<String>,
    /// What those settings state.
    pub member_rules: Map<String, Value>,
    pub settings: Vec<FrozenSetting>,
    pub bans_from_project: BansFromProject,
    /// Catalog texts the profile picked, by catalog name.
    pub picks: Vec<(String, Pick)>,
}

/// The project's bans as they stand now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectBans {
    pub forbidden_commands: String,
    pub never_commit_patterns: String,
    pub protected_dirs: String,
    /// Each category's policy in the project's rules; empty when the file states none.
    pub elevation: Vec<(String, String)>,
}

impl Freeze {
    /// The setting `name`, when the freeze holds it.
    #[must_use]
    pub fn setting(&self, name: &str) -> Option<&FrozenSetting> {
        self.settings.iter().find(|s| s.name == name)
    }

    /// The origin `shift-policy resolve --table` prints for `name`.
    #[must_use]
    pub fn origin_of(&self, name: &str) -> Option<String> {
        let key = if let Some(category) = name.strip_prefix("elevation.") {
            format!("elevation.{category}.policy")
        } else {
            name.to_owned()
        };
        let setting = self.setting(&key).or_else(|| self.setting(name))?;
        Some(match setting.source.as_str() {
            PROFILE => match setting.from.as_deref().or(self.profile_key.as_deref()) {
                Some(from) => format!("profile {from}"),
                None => PROFILE.to_owned(),
            },
            other => other.to_owned(),
        })
    }

    /// The catalog text frozen for `catalog`.
    #[must_use]
    pub fn pick(&self, catalog: &str) -> Option<&Pick> {
        self.picks
            .iter()
            .find(|(name, _)| name == catalog)
            .map(|(_, pick)| pick)
    }
}

/// `frozen` with every new project ban added, and never a loosened one. A permission the shift
/// took from the project turns to deny when the project now denies it. A profile's own allow is
/// left as it is.
#[must_use]
pub fn tighten(frozen: &Freeze, project_now: &ProjectBans) -> Freeze {
    let mut next = frozen.clone();
    add_kept(
        &mut next,
        "forbiddenCommands",
        &project_now.forbidden_commands,
    );
    add_kept(
        &mut next,
        "neverCommitPatterns",
        &project_now.never_commit_patterns,
    );
    add_kept(&mut next, "protectedDirs", &project_now.protected_dirs);
    for category in CATEGORIES {
        if !frozen
            .bans_from_project
            .elevation
            .iter()
            .any(|held| held == category)
        {
            continue;
        }
        let now = project_now
            .elevation
            .iter()
            .find(|(name, _)| name == category)
            .map_or_default(|(_, policy)| policy.as_str());
        if now == DENY {
            set_policy(&mut next, category, DENY);
        }
    }
    next
}

/// The names of the facts and own values in `current` that differ from `held`.
#[must_use]
pub fn hand_made(held: &[(String, String)], current: &[(String, String)]) -> Vec<String> {
    current
        .iter()
        .filter(|(name, value)| {
            held.iter()
                .find(|(held_name, _)| held_name == name)
                .is_none_or(|(_, held_value)| held_value != value)
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// The freeze as JSON a file holds.
#[must_use]
pub fn to_value(freeze: &Freeze) -> Value {
    json!({
        "schemaVersion": 1,
        "profileKey": freeze.profile_key,
        "profileTitle": freeze.profile_title,
        "profileCopy": freeze.profile_copy,
        "rules": freeze.rules,
        "projectRules": freeze.project_rules,
        "beneathMember": freeze.beneath_member,
        "member": freeze.member,
        "memberRules": freeze.member_rules,
        "settings": freeze.settings.iter().map(|s| json!({
            "name": s.name,
            "value": s.value,
            "source": s.source,
            "from": s.from,
            "builtIn": s.built_in,
        })).collect::<Vec<_>>(),
        "bansFromProject": {
            "forbiddenCommands": freeze.bans_from_project.forbidden_commands,
            "neverCommitPatterns": freeze.bans_from_project.never_commit_patterns,
            "protectedDirs": freeze.bans_from_project.protected_dirs,
            "elevation": freeze.bans_from_project.elevation,
        },
        "picks": freeze.picks.iter().map(|(catalog, pick)| json!({
            "catalog": catalog,
            "key": pick.key,
            "text": pick.text,
        })).collect::<Vec<_>>(),
    })
}

/// The freeze `text` holds.
///
/// # Errors
/// The text is not a freeze this version reads.
pub fn from_text(text: &str) -> Result<Freeze, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| format!("the settings in force cannot be read: {e}"))?;
    from_value(&value)
}

/// The freeze `value` holds.
///
/// # Errors
/// As [`from_text`].
pub fn from_value(value: &Value) -> Result<Freeze, String> {
    let doc = value
        .as_object()
        .ok_or_else(|| "the settings in force are not an object".to_owned())?;
    let rules = object(doc, "rules")?;
    let project_rules = object(doc, "projectRules")?;
    let beneath_member = object(doc, "beneathMember")?;
    let member_rules = object(doc, "memberRules")?;
    let settings = doc
        .get("settings")
        .and_then(Value::as_array)
        .map_or_default(|all| all.iter().filter_map(setting_of).collect());
    let bans = doc.get("bansFromProject").and_then(Value::as_object);
    let picks = doc
        .get("picks")
        .and_then(Value::as_array)
        .map_or_default(|all| {
            all.iter()
                .filter_map(|pick| {
                    Some((
                        pick.get("catalog")?.as_str()?.to_owned(),
                        Pick {
                            key: pick.get("key")?.as_str()?.to_owned(),
                            text: pick.get("text")?.as_str()?.to_owned(),
                        },
                    ))
                })
                .collect()
        });
    Ok(Freeze {
        profile_key: text_of(doc, "profileKey"),
        profile_title: text_of(doc, "profileTitle"),
        profile_copy: text_of(doc, "profileCopy"),
        rules,
        project_rules,
        beneath_member,
        member: text_of(doc, "member"),
        member_rules,
        settings,
        bans_from_project: BansFromProject {
            forbidden_commands: bans
                .and_then(|b| b.get("forbiddenCommands"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            never_commit_patterns: bans
                .and_then(|b| b.get("neverCommitPatterns"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            protected_dirs: bans
                .and_then(|b| b.get("protectedDirs"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            elevation: bans
                .and_then(|b| b.get("elevation"))
                .and_then(Value::as_array)
                .map_or_default(|all| {
                    all.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
        },
        picks,
    })
}

/// The rules document `rows` stand for: [`crate::rules::scan`] reads the same rows from it.
#[must_use]
pub fn document_of(rows: &[Row]) -> Map<String, Value> {
    let mut doc = Map::new();
    for row in rows {
        let value = match row.kind {
            Kind::Object => {
                block_at(&mut doc, &path_of(row));
                continue;
            }
            Kind::Array => Value::Array(array_of(rows, row)),
            _ if array_entry(rows, row) => continue,
            _ => value_of(row),
        };
        let path = path_of(row);
        if let Some((name, blocks)) = path.split_last() {
            if let Some(block) = block_at(&mut doc, blocks) {
                block.insert((*name).to_owned(), value);
            }
        }
    }
    doc
}

/// The names that lead to the value of `row`, outermost first. The blocks that nest write theirs
/// with a dot between them.
fn path_of(row: &Row) -> Vec<&str> {
    let mut path = vec![row.p1.as_str()];
    if matches!(row.p1.as_str(), AGENTS_BLOCK | "catalogs" | "receipts") {
        path.extend(row.p2.split('.').filter(|name| !name.is_empty()));
    } else if !row.p2.is_empty() {
        path.push(&row.p2);
    }
    if !row.p3.is_empty() {
        path.push(&row.p3);
    }
    path
}

/// The block at `path` in `doc`, made with those around it where it is missing; `None` where a value
/// stands in its way.
fn block_at<'a>(
    doc: &'a mut Map<String, Value>,
    path: &[&str],
) -> Option<&'a mut Map<String, Value>> {
    let mut block = doc;
    for name in path {
        block = block
            .entry((*name).to_owned())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()?;
    }
    Some(block)
}

/// The project's bans as `rules` states them.
#[must_use]
pub fn bans_of(rules: &Map<String, Value>) -> ProjectBans {
    ProjectBans {
        forbidden_commands: string_of(rules, "forbiddenCommands"),
        never_commit_patterns: string_of(rules, "neverCommitPatterns"),
        protected_dirs: string_of(rules, "protectedDirs"),
        elevation: CATEGORIES
            .iter()
            .map(|category| {
                (
                    (*category).to_owned(),
                    rules
                        .get("elevation")
                        .and_then(Value::as_object)
                        .and_then(|e| e.get(*category))
                        .and_then(Value::as_object)
                        .and_then(|c| c.get("policy"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                )
            })
            .collect(),
    }
}

fn add_kept(freeze: &mut Freeze, rule: &str, project_now: &str) {
    let held = string_of(&freeze.rules, rule);
    let next = joined(rule, &held, project_now);
    if next == held {
        return;
    }
    freeze
        .rules
        .insert(rule.to_owned(), Value::String(next.clone()));
    if let Some(setting) = freeze.settings.iter_mut().find(|s| s.name == rule) {
        setting.value = Value::String(next);
    }
}

/// `held` with every entry of `now` that it does not already hold. Nothing in `held` leaves.
fn joined(rule: &str, held: &str, now: &str) -> String {
    let held = held.trim();
    let now = now.trim();
    if now.is_empty() {
        return held.to_owned();
    }
    if held.is_empty() {
        return now.to_owned();
    }
    let sep = if rule == "protectedDirs" {
        [' ', '|'].as_slice()
    } else {
        ['|'].as_slice()
    };
    let mut missing = Vec::new();
    for entry in now.split(sep).map(str::trim).filter(|e| !e.is_empty()) {
        if !held.split(sep).map(str::trim).any(|held| held == entry) {
            missing.push(entry);
        }
    }
    if missing.is_empty() {
        return held.to_owned();
    }
    let added = missing.join(if rule == "protectedDirs" { " " } else { "|" });
    kept_with(rule, held, &added)
}

fn set_policy(freeze: &mut Freeze, category: &str, policy: &str) {
    let name = format!("elevation.{category}.policy");
    if freeze
        .setting(&name)
        .is_some_and(|s| s.value.as_str() == Some(policy))
        && freeze
            .rules
            .get("elevation")
            .and_then(Value::as_object)
            .and_then(|e| e.get(category))
            .and_then(Value::as_object)
            .and_then(|c| c.get("policy"))
            .and_then(Value::as_str)
            == Some(policy)
    {
        return;
    }
    let elevation = freeze
        .rules
        .entry("elevation".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(block) = elevation.as_object_mut() {
        let category_block = block
            .entry(category.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(inner) = category_block.as_object_mut() {
            inner.insert("policy".to_owned(), Value::String(policy.to_owned()));
        }
    }
    if let Some(setting) = freeze.settings.iter_mut().find(|s| s.name == name) {
        setting.value = Value::String(policy.to_owned());
    }
}

fn object(doc: &Map<String, Value>, key: &str) -> Result<Map<String, Value>, String> {
    doc.get(key)
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| format!("the settings in force have no {key}"))
}

fn text_of(doc: &Map<String, Value>, key: &str) -> Option<String> {
    doc.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn setting_of(value: &Value) -> Option<FrozenSetting> {
    Some(FrozenSetting {
        name: value.get("name")?.as_str()?.to_owned(),
        value: value.get("value").cloned().unwrap_or(Value::Null),
        source: value.get("source")?.as_str()?.to_owned(),
        from: value.get("from").and_then(Value::as_str).map(str::to_owned),
        built_in: value.get("builtIn").cloned().filter(|v| !v.is_null()),
    })
}

fn string_of(rules: &Map<String, Value>, key: &str) -> String {
    rules
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn value_of(row: &Row) -> Value {
    match row.kind {
        Kind::String => {
            serde_json::from_str(&row.value).unwrap_or(Value::String(row.value.clone()))
        }
        Kind::Bool => Value::Bool(row.value == "true"),
        Kind::Number => row.value.parse::<i64>().map_or(Value::Null, Value::from),
        Kind::Json => serde_json::from_str(&row.value).unwrap_or(Value::Null),
        Kind::Null | Kind::Array | Kind::Object => Value::Null,
    }
}

fn array_of(rows: &[Row], start: &Row) -> Vec<Value> {
    let top = start.p2.is_empty();
    rows.iter()
        .filter(|row| {
            row.kind == Kind::String
                && row.p1 == start.p1
                && if top {
                    row.p3.is_empty() && row.p2.parse::<usize>().is_ok()
                } else {
                    row.p2 == start.p2 && row.p3.parse::<usize>().is_ok()
                }
        })
        .map(value_of)
        .collect()
}

fn array_entry(rows: &[Row], row: &Row) -> bool {
    rows.iter().any(|start| {
        start.kind == Kind::Array
            && start.p1 == row.p1
            && if start.p2.is_empty() {
                row.p3.is_empty() && row.p2.parse::<usize>().is_ok()
            } else {
                row.p2 == start.p2 && row.p3.parse::<usize>().is_ok()
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::scan;
    use serde_json::json;

    fn freeze_with(rules: &Value, elevation: &[&str]) -> Freeze {
        Freeze {
            profile_key: Some("night".to_owned()),
            profile_title: Some("Night".to_owned()),
            profile_copy: None,
            rules: rules.as_object().cloned().unwrap_or_default(),
            project_rules: Map::new(),
            beneath_member: Map::new(),
            member: None,
            member_rules: Map::new(),
            settings: vec![
                FrozenSetting {
                    name: "forbiddenCommands".to_owned(),
                    value: json!("git tag"),
                    source: PROJECT.to_owned(),
                    from: None,
                    built_in: None,
                },
                FrozenSetting {
                    name: "elevation.containers.policy".to_owned(),
                    value: json!("allow"),
                    source: PROJECT.to_owned(),
                    from: None,
                    built_in: None,
                },
                FrozenSetting {
                    name: "elevation.sudo.policy".to_owned(),
                    value: json!("allow"),
                    source: PROFILE.to_owned(),
                    from: Some("night".to_owned()),
                    built_in: None,
                },
            ],
            bans_from_project: BansFromProject {
                forbidden_commands: "git tag".to_owned(),
                never_commit_patterns: String::new(),
                protected_dirs: String::new(),
                elevation: elevation.iter().map(|c| (*c).to_owned()).collect(),
            },
            picks: Vec::new(),
        }
    }

    #[test]
    fn the_document_of_the_rows_reads_as_the_same_rows() {
        let text = r#"{
            "forbiddenCommands": "git push|say \"no\"", "stallMax": 20, "list": ["true", "7"],
            "toolDeny": {"claude": "Ask.User"},
            "elevation": {"containers": {"policy": "deny", "note": "123"}},
            "retention": {"archiveDays": 30, "policies": [{"category": "receipts", "maxCount": 3}], "pin": ["a/b"], "exclude": []},
            "receipts": {"enabled": true, "evidence": {"check": "block"}},
            "catalogs": {"gates": {"folder": "x.y"}},
            "agents": {
                "fallbackAfter": 3,
                "coordinator": {"host": "", "model": "opus-5.6", "waitMinutes": 20, "fallback": [{"host": "codex", "model": "", "effort": ""}]},
                "custom": {"quick": {"command": "sh {prompt}", "usage": {"format": "json"}}},
                "toolSelection": {"claude": {"enabled": false, "tools": ["Bash", "Read"]}}
            }
        }"#;
        let rows = scan(text).expect("the rules read");
        let again = scan(&Value::Object(document_of(&rows)).to_string()).expect("the copy reads");
        let sorted = |rows: &[Row]| {
            let mut lines: Vec<String> = rows.iter().map(Row::line).collect();
            lines.sort();
            lines
        };
        assert_eq!(sorted(&again), sorted(&rows));
    }

    #[test]
    fn a_new_project_ban_joins_the_frozen_one_and_a_loosened_one_does_not_leave() {
        let frozen = freeze_with(
            &json!({
                "forbiddenCommands": "git tag",
                "elevation": { "containers": { "policy": "allow" }, "sudo": { "policy": "allow" } }
            }),
            &["containers"],
        );
        let tightened = tighten(
            &frozen,
            &ProjectBans {
                forbidden_commands: "git push".to_owned(),
                elevation: vec![
                    ("containers".to_owned(), "deny".to_owned()),
                    ("sudo".to_owned(), "deny".to_owned()),
                ],
                ..ProjectBans::default()
            },
        );
        assert_eq!(
            tightened.rules["forbiddenCommands"].as_str(),
            Some("git tag|git push")
        );
        assert_eq!(
            tightened.rules["elevation"]["containers"]["policy"].as_str(),
            Some("deny")
        );
        assert_eq!(
            tightened.rules["elevation"]["sudo"]["policy"].as_str(),
            Some("allow"),
            "a profile allow is not overridden"
        );
        let loosened = tighten(
            &tightened,
            &ProjectBans {
                forbidden_commands: String::new(),
                elevation: vec![("containers".to_owned(), "allow".to_owned())],
                ..ProjectBans::default()
            },
        );
        assert_eq!(
            loosened.rules["forbiddenCommands"].as_str(),
            Some("git tag|git push")
        );
        assert_eq!(
            loosened.rules["elevation"]["containers"]["policy"].as_str(),
            Some("deny")
        );
    }
}
