//! The catalog lives in the open screen. Agents reach it through the server: the screen reports
//! what it offers, the server forwards each call over the live stream, and the screen posts the
//! receipt back.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use serde_json::{json, Map, Value};

use nightshift_domain::delegation::{ActionKind, Answer, Authority, Request};

use super::contract::{text, value};
use super::no_screen;

/// How long a forwarded call waits for the screen's receipt.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a call the person is asked about waits for their answer, under an agent that waits.
const ANSWER_WAIT: Duration = Duration::from_mins(9);
/// The same under any other agent: less than the minute after which many give a tool up.
const SHORT_WAIT: Duration = Duration::from_secs(50);
/// Why a call cannot reach a screen.
pub const NO_SCREEN: &str =
    "no screen of the app is open to run this action; open the app in the browser and try again";

/// Why a change that needs the person's yes cannot run while no screen is open.
const NOBODY_TO_ASK: &str = "no screen of the app is open to ask the person whether this may run, and they have not allowed it beforehand; ask them to open the app";

/// Where the server sends what the open screens hear.
pub trait Sink: Send + Sync {
    fn publish(&self, event: &Value);
    /// How many screens are listening.
    fn listeners(&self) -> usize;
}

/// What the person's delegations decide for an agent's call, and where the receipts of calls made
/// for the person are kept.
pub trait Delegated: Send + Sync {
    /// What the delegations decide for `request` now; `kind` is the action's, when the screen
    /// reported it.
    ///
    /// # Errors
    /// The delegations cannot be read.
    fn authority(&self, request: &Request, kind: Option<ActionKind>) -> Result<Answer, String>;
    /// Keep `record`, the receipt of the call `call_id` with who stood behind it.
    ///
    /// # Errors
    /// The record cannot be kept.
    fn keep(&self, call_id: &str, record: &Value) -> Result<(), String>;
}

/// The session whose agent makes a call, and the representative it acts as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub session_id: String,
    pub title: String,
    pub host: String,
    pub model: Option<String>,
    pub project_id: Option<String>,
    /// The character the session acts as; `None` for the assistant with no character.
    pub representative: Option<String>,
    /// Whether its agent waits for a call as long as the person takes to answer it.
    pub waits: bool,
}

impl Caller {
    /// The call `key` this caller makes with `args`, as the delegations are asked about it: in the
    /// project the call names, or else the session's own, and for the session it names, when it
    /// relays to one.
    #[must_use]
    pub fn request(&self, key: &str, args: &Value) -> Request {
        let named = |field: &str| {
            args[field]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        };
        Request {
            representative: self.representative.clone(),
            action: key.to_owned(),
            project_id: named("projectId").or_else(|| self.project_id.clone()),
            session_id: named("sessionId"),
            conversation: Some(self.session_id.clone()),
        }
    }

    /// Who stood behind the call, as the contract's `OnBehalf` shapes it: the owner asked, this
    /// caller's representative acted, under `delegation` when one decided it, and its session's
    /// agent ran it.
    #[must_use]
    pub fn on_behalf(&self, delegation: Option<&str>) -> Value {
        json!({
            "requester": text("REQUESTER"),
            "representative": self.representative,
            "delegation": delegation,
            "agent": { "sessionId": self.session_id, "host": self.host, "model": self.model },
        })
    }
}

/// What an agent is told when the person has not answered yet.
const STILL_ASKED: &str = "the person has not answered yet; execute it again with the same idempotencyKey to wait for their answer";

/// Whether a receipt says the person is being asked.
fn asks_the_person(receipt: &Value) -> bool {
    receipt["status"] == json!(value("RECEIPT_STATUSES", "awaitingApproval"))
}

/// A forwarded call waiting for the screen's receipt, with who stood behind it.
struct Waiting {
    reply: Sender<Value>,
    on_behalf: Option<Value>,
    authority: Option<Value>,
    /// Nobody waits for it any more: the person's answer, when it comes, is only kept.
    left: bool,
}

#[derive(Default)]
struct Inner {
    screen: Option<String>,
    descriptors: Vec<Value>,
    waiting: BTreeMap<String, Waiting>,
    counter: u64,
}

/// The bridge between agents and the open screen's catalog.
pub struct Bridge {
    sink: Arc<dyn Sink>,
    inner: Mutex<Inner>,
    delegated: Mutex<Option<Weak<dyn Delegated>>>,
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
            delegated: Mutex::new(None),
        }
    }

    /// Ask `delegated` about every session's call from now on, for as long as it lives.
    pub fn delegate_to(&self, delegated: Weak<dyn Delegated>) {
        *self
            .delegated
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(delegated);
    }

    fn delegated(&self) -> Option<Arc<dyn Delegated>> {
        self.delegated
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(Weak::upgrade)
    }

    /// The kind of the action `key` as the screen last reported it, whether or not it still
    /// listens: the kind is the action's own, not the screen's.
    #[must_use]
    pub fn kind_of(&self, key: &str) -> Option<ActionKind> {
        self.lock()
            .descriptors
            .iter()
            .find(|d| d.get("key").and_then(Value::as_str) == Some(key))
            .and_then(|d| d.get("kind").and_then(Value::as_str))
            .and_then(ActionKind::from_key)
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

    /// What the open screen offers; once no screen listens, only what runs without one.
    #[must_use]
    pub fn descriptors(&self) -> Vec<Value> {
        let mut all = self.lock().descriptors.clone();
        if self.sink.listeners() == 0 {
            all.retain(|d| d["key"].as_str().is_some_and(no_screen::runs));
        }
        all
    }

    /// Whether a screen reported its catalog and still listens.
    #[must_use]
    pub fn has_screen(&self) -> bool {
        self.lock().screen.is_some() && self.sink.listeners() > 0
    }

    /// Forward `call` to the screen and wait for its receipt; `by` names the session that made it.
    /// A session's call carries who stands behind it and what the delegations decide for it now,
    /// and so does its receipt.
    ///
    /// # Errors
    /// No screen listens, it does not answer in time, or the delegations cannot be read.
    pub fn call(&self, call: &Value, by: Option<&Caller>) -> Result<Value, String> {
        let key = call
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let (on_behalf, authority) = match (by, self.delegated()) {
            (Some(caller), Some(delegated)) => {
                let answer = delegated
                    .authority(&caller.request(&key, &call["args"]), self.kind_of(&key))?;
                (
                    Some(caller.on_behalf(answer.delegation.as_deref())),
                    Some(answer.to_json()),
                )
            }
            (Some(caller), None) => (Some(caller.on_behalf(None)), None),
            (None, _) => (None, None),
        };
        if !self.has_screen() && no_screen::runs(&key) {
            return self.run_without_screen(call, on_behalf, authority.as_ref());
        }
        let (tx, rx) = mpsc::channel();
        let id = self.next_call_id();
        let screen = {
            let mut inner = self.lock();
            let Some(screen) = inner.screen.clone().filter(|_| self.sink.listeners() > 0) else {
                return Err(NO_SCREEN.to_owned());
            };
            inner.waiting.insert(
                id.clone(),
                Waiting {
                    reply: tx,
                    on_behalf: on_behalf.clone(),
                    authority: authority.clone(),
                    left: false,
                },
            );
            screen
        };
        let mut event = json!({ "type": value("EVENT_TYPES", "catalogCall"), "callId": id, "screenId": screen, "call": call, "at": nightshift_infra::clock::utc_millis() });
        if let Some(caller) = by {
            event["by"] = json!({ "sessionId": caller.session_id, "title": caller.title });
        }
        if let Some(who) = on_behalf {
            event["onBehalf"] = who;
        }
        if let Some(answer) = authority {
            event["authority"] = answer;
        }
        self.sink.publish(&event);
        let Ok(receipt) = rx.recv_timeout(CALL_TIMEOUT) else {
            self.lock().waiting.remove(&id);
            return Err(format!(
                "the screen did not answer the call {key} within {} seconds",
                CALL_TIMEOUT.as_secs()
            ));
        };
        if !asks_the_person(&receipt) {
            return Ok(receipt);
        }
        // The person is being asked: their answer comes as a second receipt.
        let wait = if by.is_some_and(|caller| caller.waits) {
            ANSWER_WAIT
        } else {
            SHORT_WAIT
        };
        Ok(rx.recv_timeout(wait).unwrap_or_else(|_| {
            if let Some(waiting) = self.lock().waiting.get_mut(&id) {
                waiting.left = true;
            }
            let mut receipt = receipt;
            receipt["detail"] = json!(STILL_ASKED);
            receipt
        }))
    }

    /// Runs a call on the records themselves, when the person allowed it beforehand: with no screen
    /// open, nobody is there to ask.
    fn run_without_screen(
        &self,
        call: &Value,
        on_behalf: Option<Value>,
        authority: Option<&Value>,
    ) -> Result<Value, String> {
        let decided =
            |as_: Authority| authority.is_some_and(|a| a["authority"] == json!(as_.key()));
        let allowed =
            decided(Authority::Run) || (decided(Authority::Ask) && super::settings::never_asks());
        if !allowed {
            return Err(NOBODY_TO_ASK.to_owned());
        }
        let args = call["args"].as_object().cloned().unwrap_or_default();
        let ran = no_screen::run(call["key"].as_str().unwrap_or(""), &args);
        let mut receipt = no_screen::receipt(call, ran);
        if let Some(who) = on_behalf {
            receipt["onBehalf"] = who;
        }
        let id = self.next_call_id();
        self.keep(&id, &receipt, authority)?;
        Ok(receipt)
    }

    /// A name no other call has.
    fn next_call_id(&self) -> String {
        let mut inner = self.lock();
        inner.counter += 1;
        format!(
            "call-{}-{}",
            nightshift_infra::clock::epoch_now(),
            inner.counter
        )
    }

    /// Keep the receipt of a call made for the person, with what the delegations decided for it.
    fn keep(&self, id: &str, receipt: &Value, authority: Option<&Value>) -> Result<(), String> {
        self.delegated().map_or(Ok(()), |delegated| {
            delegated.keep(
                id,
                &json!({
                    "callId": id, "receipt": receipt, "authority": authority,
                    "at": nightshift_infra::clock::utc_millis(),
                }),
            )
        })
    }

    /// The screen's receipt for a forwarded call. A session's call's receipt carries who stood
    /// behind it, and is kept with what the delegations decided when it was forwarded.
    ///
    /// # Errors
    /// No call by that id is waiting, it stopped waiting, or its receipt cannot be kept.
    pub fn resolve(&self, call_id: &str, mut receipt: Value) -> Result<(), String> {
        let asked = asks_the_person(&receipt);
        let (reply, on_behalf, authority, left) = {
            let mut inner = self.lock();
            let waiting = inner
                .waiting
                .get(call_id)
                .ok_or_else(|| format!("no forwarded call {call_id} is waiting for a receipt"))?;
            let parts = (
                waiting.reply.clone(),
                waiting.on_behalf.clone(),
                waiting.authority.clone(),
                waiting.left,
            );
            if !asked {
                inner.waiting.remove(call_id);
            }
            parts
        };
        if let Some(mut who) = on_behalf {
            // Allowed while it was asked about: the receipt says under which delegation.
            if let Some(since) = receipt["onBehalf"]["delegation"].as_str() {
                who["delegation"] = json!(since);
            }
            receipt["onBehalf"] = who;
            self.keep(call_id, &receipt, authority.as_ref())?;
        }
        if left {
            return Ok(());
        }
        reply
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
        let d = json!({ "key": "shift.open", "projectArgument": "projectId", "arguments": {
            "type": "object", "properties": { "projectId": { "type": "string" }, "shiftId": { "type": "string" } }, "required": ["projectId", "shiftId"],
        } });
        let tools = session_tools(std::slice::from_ref(&d), Some("p1"));
        assert_eq!(tools[0].bound.get("projectId"), Some(&json!("p1")));
        assert_eq!(tools[0].schema["required"], json!(["shiftId"]));
        assert!(tools[0].schema["properties"].get("projectId").is_none());
        assert!(session_tools(&[d], None)[0].bound.is_empty());
    }
}
