//! Reading a change to the board from what a screen or an agent sent: each field checked, and a
//! refusal that names the field.

use super::{Change, Map, Mode, Scope, Stage, State, Value};

/// One change and the board revision it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub change: Change,
    pub board_revision: u64,
}

pub(super) fn refused(field: &str) -> String {
    format!("the change's {field} is missing or not one")
}

pub(super) fn text_of(f: &Map<String, Value>, k: &str) -> Result<String, String> {
    f.get(k)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| refused(k))
}

pub(super) fn optional_of(f: &Map<String, Value>, k: &str) -> Result<Option<String>, String> {
    match f.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(refused(k)),
    }
}

pub(super) fn texts_of(f: &Map<String, Value>, k: &str) -> Result<Vec<String>, String> {
    f.get(k)
        .and_then(Value::as_array)
        .and_then(|all| {
            all.iter()
                .map(|v| {
                    v.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                })
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| refused(k))
}

pub(super) fn stages_of(v: &Value) -> Option<Vec<Stage>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().and_then(Stage::of))
        .collect()
}

impl Request {
    /// A change as the contract shapes it.
    ///
    /// # Errors
    /// No such op, or a field it needs that is missing or not one, by its name.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let f = v.as_object().ok_or_else(|| refused("body"))?;
        let board_revision = f
            .get("boardRevision")
            .and_then(Value::as_u64)
            .ok_or_else(|| refused("boardRevision"))?;
        let id = || text_of(f, "id");
        let change = match f.get("op").and_then(Value::as_str).unwrap_or("") {
            "add" => Change::Add {
                title: text_of(f, "title")?,
                text: text_of(f, "text")?,
                scope: f
                    .get("scope")
                    .and_then(Value::as_str)
                    .and_then(Scope::of)
                    .ok_or_else(|| refused("scope"))?,
                target: optional_of(f, "target")?,
            },
            "revise" => Change::Revise {
                id: id()?,
                text: text_of(f, "text")?,
            },
            "route" => Change::Route {
                id: id()?,
                stage: f
                    .get("stage")
                    .and_then(Value::as_str)
                    .and_then(Stage::of)
                    .ok_or_else(|| refused("stage"))?,
                to: texts_of(f, "to")?,
                mode: f
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(Mode::of)
                    .ok_or_else(|| refused("mode"))?,
            },
            "state" => Change::State {
                id: id()?,
                state: f
                    .get("state")
                    .and_then(Value::as_str)
                    .and_then(State::of)
                    .ok_or_else(|| refused("state"))?,
            },
            "move" => Change::Move {
                id: id()?,
                to: f
                    .get("to")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| refused("to"))?,
            },
            "workflow" => Change::Workflow {
                id: optional_of(f, "id")?,
                stages: match f.get("stages") {
                    None | Some(Value::Null) => None,
                    Some(s) => Some(stages_of(s).ok_or_else(|| refused("stages"))?),
                },
            },
            "accept" => Change::Accept {
                id: id()?,
                plan_revision: text_of(f, "planRevision")?,
            },
            "moveItem" => Change::MoveItem {
                item: text_of(f, "itemId")?,
                to: f
                    .get("to")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| refused("to"))?,
                plan_revision: text_of(f, "planRevision")?,
            },
            "combine" => Change::Combine {
                ids: texts_of(f, "ids")?,
                title: text_of(f, "title")?,
                text: text_of(f, "text")?,
            },
            "approve" => Change::Approve {
                plan_revision: text_of(f, "planRevision")?,
            },
            "dispatch" => Change::Dispatch {
                plan_revision: text_of(f, "planRevision")?,
                host: text_of(f, "host")?,
                connection: optional_of(f, "connection")?,
                model: optional_of(f, "model")?,
                effort: optional_of(f, "effort")?,
                representative: optional_of(f, "representative")?,
            },
            _ => return Err(refused("op")),
        };
        Ok(Self {
            change,
            board_revision,
        })
    }
}
