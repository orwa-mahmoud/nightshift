//! A project's own copies of the files the plugin ships, as the app's screens and `ns` print them,
//! and the history rules in use with each change a person makes to them.

use std::path::Path;

use crate::project::paths;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::history_rules::{self, InUse};
use crate::rules::templates::{self, Template};
use nightshift_domain::template_copy::Line;
use serde_json::{json, Value};

use super::contract::value;
use super::plans::{object, PlansError, IN_THE_APP};
use super::plugin;

/// Each line of a copy and its built-in file, with the one that says it.
#[must_use]
pub fn lines_json(lines: &[Line]) -> Value {
    lines
        .iter()
        .map(|l| json!({ "side": l.side.key(), "text": l.text }))
        .collect()
}

/// A template of the person's own.
#[must_use]
pub fn template_json(own: &Template) -> Value {
    json!({
        "setting": own.setting,
        "named": own.named,
        "standing": own.standing.key(),
        "madeFrom": own.marker.as_ref().map(|m| &m.version),
        "builtIn": own.built_in,
        "difference": lines_json(&own.difference),
    })
}

/// The history rules in use at `site`, where they come from, and the extra ones on top of them.
#[must_use]
pub fn rules_json(site: &Site, rules: &InUse) -> Value {
    let copy = rules.copy.as_ref().map(|own| {
        let mut copy = template_json(own);
        copy["goesWithReset"] = json!(history_rules::goes_with_reset(site, &own.file));
        copy
    });
    json!({
        "source": rules.source.key(),
        "file": paths::shown(&rules.file),
        "text": rules.text,
        "copy": copy,
        "extra": rules.extra.as_ref().map(|own| json!({ "named": own.named, "text": own.text })),
    })
}

/// The project's history rules, after the change `body` asks for, when it asks for one.
///
/// # Errors
/// The request is not one, no plugin copy is installed, the change was refused, or the rules
/// cannot be read.
pub fn history_rules(project: &Path, body: Option<&Value>) -> Result<Value, PlansError> {
    let workspace = workspace_root(project).map_err(|_| PlansError::NotFound)?;
    let site = Site::open(&workspace, None)
        .map_err(|e| PlansError::Unreadable(e.to_string()))?
        .of_project();
    let plugin = plugin::found().map_err(PlansError::NoCopy)?.root;
    if let Some(body) = body {
        change(&plugin, &site, body)?;
    }
    // What keeps the rules from being read is the person's to put right, so they are told it.
    let rules =
        history_rules::in_use(&plugin, &site).map_err(|why| PlansError::Refused(Some(why)))?;
    Ok(rules_json(&site, &rules))
}

/// One change to the project's history rules, as the contract's `HistoryRulesChange` asks for it.
fn change(plugin: &Path, site: &Site, body: &Value) -> Result<(), PlansError> {
    let fields = object(body, &["action", "text"])?;
    let action = fields.get("action").and_then(Value::as_str);
    let is = |key: &str| action == Some(value("HISTORY_RULES_ACTIONS", key));
    let done = match fields.get("text") {
        Some(Value::String(text)) if is("save") => {
            history_rules::save(plugin, site, text, IN_THE_APP)
        }
        None if is("reset") => history_rules::reset(plugin, site, IN_THE_APP),
        Some(Value::String(text)) if is("saveExtra") => {
            history_rules::save_extra(site, text).map(|_| ())
        }
        None if is("removeExtra") => history_rules::remove_extra(site).map(|_| ()),
        None if is("seen") => templates::seen(plugin, site, history_rules::SETTING).map(|_| ()),
        _ => return Err(PlansError::Invalid),
    };
    done.map_err(|why| PlansError::Refused(Some(why)))
}
