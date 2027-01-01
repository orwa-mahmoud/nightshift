//! What the person set about the alerts, as the app's settings keep it.

use std::collections::BTreeMap;

use nightshift_domain::alerts::{Kind, Level, Limits, Rule};
use serde_json::{json, Map, Value};

use crate::app::contract::{entries, list, number, value, values};
use crate::host::hosts;

/// The part of the app's settings that holds them.
pub const BLOCK: &str = "alerts";
const DEFAULTS: &str = "DEFAULT_ALERTS";

/// The shipped figure of a kind; `None` where it has none.
fn shipped(kind: Kind, field: &str) -> Option<u64> {
    let name = format!("kinds.{}.{field}", kind.key());
    let (_, figure) = entries(DEFAULTS)
        .into_iter()
        .find(|(key, _)| *key == name)?;
    figure.parse().ok()
}

/// The alerts the app starts with.
#[must_use]
pub fn defaults() -> Value {
    let kinds = Kind::ALL.map(|kind| {
        let mut rule = json!({
            "shows": value(DEFAULTS, &format!("kinds.{}.shows", kind.key())),
            "notice": shipped(kind, "notice"),
            "warning": shipped(kind, "warning"),
            "agents": {},
        });
        if let Some(after) = shipped(kind, "after") {
            rule["after"] = json!(after);
        }
        (kind.key().to_owned(), rule)
    });
    json!({ "kinds": Map::from_iter(kinds), "notify": false })
}

/// A figure of bytes a limit can be.
fn bytes(v: &Value) -> Option<u64> {
    v.as_u64().filter(|bytes| *bytes > 0)
}

fn limits(v: &Value) -> Option<Limits> {
    Some(Limits {
        notice: bytes(v.get("notice")?)?,
        warning: bytes(v.get("warning")?)?,
    })
}

fn is_agent(kind: Kind, key: &str) -> bool {
    list("AGENT_ALERTS").iter().any(|one| one == kind.key()) && hosts::known(key)
}

fn is_rule(kind: Kind, v: &Value) -> bool {
    let is_own = |(key, own): (&String, &Value)| {
        let is_whole = own.as_object().is_some_and(|own| own.len() == 2) && limits(own).is_some();
        is_agent(kind, key) && (own.is_null() || is_whole)
    };
    v.as_object().is_some_and(|fields| {
        fields.iter().all(|(field, v)| match field.as_str() {
            "shows" => v
                .as_str()
                .is_some_and(|v| values("ALERT_SHOWS").contains(&v)),
            "notice" | "warning" => bytes(v).is_some(),
            "after" => {
                let waits = shipped(kind, "after").is_some();
                waits && bytes(v).is_some_and(|after| after <= number("ALERT_AFTER_MAX"))
            }
            "agents" => v
                .as_object()
                .is_some_and(|agents| agents.iter().all(is_own)),
            _ => false,
        })
    })
}

/// Whether the part `field` of a change to the alerts can take `v`.
#[must_use]
pub fn is_part(field: &str, v: &Value) -> bool {
    match field {
        "notify" => v.is_boolean(),
        "kinds" => v.as_object().is_some_and(|kinds| {
            kinds
                .iter()
                .all(|(key, rule)| Kind::from_key(key).is_some_and(|kind| is_rule(kind, rule)))
        }),
        _ => false,
    }
}

/// `kept` with what `change` names set, and what it gives as null forgotten.
pub fn apply(kept: &mut Map<String, Value>, change: &Value) {
    for (key, v) in change.as_object().into_iter().flatten() {
        match (v, kept.get_mut(key)) {
            (Value::Null, _) => {
                kept.remove(key);
            }
            (Value::Object(_), Some(Value::Object(held))) => apply(held, v),
            _ => {
                kept.insert(key.clone(), v.clone());
            }
        }
    }
}

/// The rule of each kind in the app's `settings`.
pub(super) fn of(settings: &Value) -> Vec<(Kind, Rule)> {
    Kind::ALL
        .into_iter()
        .filter_map(|kind| {
            let rule = &settings[BLOCK]["kinds"][kind.key()];
            let most = match rule["shows"].as_str()? {
                shows if shows == value("ALERT_SHOWS", "both") => Some(Level::Warning),
                shows if shows == value("ALERT_SHOWS", "notice") => Some(Level::Notice),
                _ => None,
            };
            let agents = rule["agents"].as_object().into_iter().flatten();
            let agents: BTreeMap<String, Limits> = agents
                .filter_map(|(agent, own)| Some((agent.clone(), limits(own)?)))
                .collect();
            let (limits, after) = (limits(rule)?, rule["after"].as_u64());
            Some((
                kind,
                Rule {
                    most,
                    limits,
                    after,
                    agents,
                },
            ))
        })
        .collect()
}

/// Why the alerts of `settings` cannot stand, and what to enter instead: a warning would come before
/// its notice. `None` when they can.
#[must_use]
pub fn conflict(settings: &Value) -> Option<String> {
    of(settings).into_iter().find_map(|(kind, rule)| {
        let all = std::iter::once(rule.limits).chain(rule.agents.into_values());
        let wrong = all.into_iter().find(|limits| !limits.stand(kind))?;
        let side = if kind == Kind::LowDisk { "above" } else { "below" };
        Some(format!(
            "The notice of {} has to be {side} its warning or the same. They would be {} and {} bytes.",
            kind.key(),
            wrong.notice,
            wrong.warning
        ))
    })
}
