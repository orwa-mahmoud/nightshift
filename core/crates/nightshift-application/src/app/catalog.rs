//! The catalog lives in the open screen. Agents reach it through the server: the screen reports
//! what it offers, the server forwards each call over the live stream, and the screen posts the
//! receipt back.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::contract::value;

/// How long a forwarded call waits for the screen's receipt; a held write answers at once as
/// awaiting approval.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Why a call cannot reach a screen.
pub const NO_SCREEN: &str =
    "no screen of the app is open to run this action; open the app in the browser and try again";

/// Where the server sends what the open screens hear.
pub trait Sink: Send + Sync {
    fn publish(&self, event: &Value);
    /// How many screens are listening.
    fn listeners(&self) -> usize;
}

#[derive(Default)]
struct Inner {
    screen: Option<String>,
    descriptors: Vec<Value>,
    waiting: BTreeMap<String, Sender<Value>>,
    counter: u64,
}

/// The bridge between agents and the open screen's catalog.
pub struct Bridge {
    sink: Arc<dyn Sink>,
    inner: Mutex<Inner>,
}

/// A catalog action a session may call, with the arguments it fills in itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub descriptor: Value,
    pub bound: Map<String, Value>,
    /// The schema the agent sees, without the bound arguments.
    pub schema: Value,
}

/// The actions a session may call: every action for the assistant; for a project session each
/// action with its project argument bound to the session's project, so it cannot act on another.
#[must_use]
pub fn session_tools(descriptors: &[Value], project: Option<&str>) -> Vec<Tool> {
    descriptors
        .iter()
        .map(|d| {
            let schema = d.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let arg = d.get("projectArgument").and_then(Value::as_str);
            match (project, arg) {
                (Some(p), Some(a)) => {
                    let mut narrowed = schema.clone();
                    if let Some(props) = narrowed
                        .get_mut("properties")
                        .and_then(Value::as_object_mut)
                    {
                        props.remove(a);
                    }
                    if let Some(req) = narrowed.get_mut("required").and_then(Value::as_array_mut) {
                        req.retain(|r| r.as_str() != Some(a));
                    }
                    let mut bound = Map::new();
                    bound.insert(a.to_owned(), json!(p));
                    Tool {
                        descriptor: d.clone(),
                        bound,
                        schema: narrowed,
                    }
                }
                _ => Tool {
                    descriptor: d.clone(),
                    bound: Map::new(),
                    schema,
                },
            }
        })
        .collect()
}

impl Bridge {
    #[must_use]
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        Self {
            sink,
            inner: Mutex::new(Inner::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The screen that reported last runs the calls agents make.
    pub fn report(&self, screen: &str, descriptors: Vec<Value>) {
        let mut inner = self.lock();
        inner.screen = Some(screen.to_owned());
        inner.descriptors = descriptors;
    }

    /// What the open screen offers; nothing once no screen listens.
    #[must_use]
    pub fn descriptors(&self) -> Vec<Value> {
        if self.sink.listeners() == 0 {
            Vec::new()
        } else {
            self.lock().descriptors.clone()
        }
    }

    /// Whether a screen reported its catalog and still listens.
    #[must_use]
    pub fn has_screen(&self) -> bool {
        self.lock().screen.is_some() && self.sink.listeners() > 0
    }

    /// Forward `call` to the screen and wait for its receipt; `by` names the session that made it.
    ///
    /// # Errors
    /// No screen listens, or it does not answer in time.
    pub fn call(&self, call: &Value, by: Option<(&str, &str)>) -> Result<Value, String> {
        let (tx, rx) = mpsc::channel();
        let (id, screen) = {
            let mut inner = self.lock();
            let Some(screen) = inner.screen.clone().filter(|_| self.sink.listeners() > 0) else {
                return Err(NO_SCREEN.to_owned());
            };
            inner.counter += 1;
            let id = format!(
                "call-{}-{}",
                nightshift_infra::clock::epoch_now(),
                inner.counter
            );
            inner.waiting.insert(id.clone(), tx);
            (id, screen)
        };
        let key = call
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut event = json!({ "type": value("EVENT_TYPES", "catalogCall"), "callId": id, "screenId": screen, "call": call, "at": nightshift_infra::clock::utc_millis() });
        if let Some((session, title)) = by {
            event["by"] = json!({ "sessionId": session, "title": title });
        }
        self.sink.publish(&event);
        let receipt = rx.recv_timeout(CALL_TIMEOUT);
        self.lock().waiting.remove(&id);
        receipt.map_err(|_| {
            format!(
                "the screen did not answer the call {key} within {} seconds",
                CALL_TIMEOUT.as_secs()
            )
        })
    }

    /// The screen's receipt for a forwarded call.
    ///
    /// # Errors
    /// No call by that id is waiting.
    pub fn resolve(&self, call_id: &str, receipt: Value) -> Result<(), String> {
        let waiting = self
            .lock()
            .waiting
            .remove(call_id)
            .ok_or_else(|| format!("no forwarded call {call_id} is waiting for a receipt"))?;
        waiting
            .send(receipt)
            .map_err(|_| format!("the call {call_id} stopped waiting for its receipt"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::session_tools;

    #[test]
    fn a_project_session_binds_the_project_argument_and_hides_it() {
        let d = json!({ "key": "runs.open", "projectArgument": "projectId", "arguments": {
            "type": "object", "properties": { "projectId": { "type": "string" }, "runId": { "type": "string" } }, "required": ["projectId", "runId"],
        } });
        let tools = session_tools(std::slice::from_ref(&d), Some("p1"));
        assert_eq!(tools[0].bound.get("projectId"), Some(&json!("p1")));
        assert_eq!(tools[0].schema["required"], json!(["runId"]));
        assert!(tools[0].schema["properties"].get("projectId").is_none());
        assert!(session_tools(&[d], None)[0].bound.is_empty());
    }
}
