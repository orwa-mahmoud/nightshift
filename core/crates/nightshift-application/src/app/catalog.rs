//! The catalog lives in the open screen. Agents reach it through the server: the screen reports
//! what it offers, the server forwards each call over the live stream, and the screen posts the
//! receipt back.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use serde_json::{json, Map, Value};

use nightshift_domain::chat::ApprovalAnswered;
use nightshift_domain::delegation::{ActionKind, Answer, Authority, Request};

use super::contract::{text, value};
use super::no_screen;

/// How long a forwarded call waits for the screen's receipt.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a call the person is asked about waits for their answer, under an agent that waits.
pub const ANSWER_WAIT: Duration = Duration::from_mins(9);
/// The same under any other agent: less than the minute after which many give a tool up.
pub const SHORT_WAIT: Duration = Duration::from_secs(50);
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

/// The conversations whose agents make calls: they hear what became of a change the person was
/// asked about.
pub trait Conversations: Send + Sync {
    /// The person was asked about a change `session`'s agent wanted, and this came of it. `told`
    /// is what to say to the agent when it no longer waits; `None` when it was waiting.
    fn answered(&self, session: &str, answered: ApprovalAnswered, told: Option<String>);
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
    /// How long its agent waits for the person's answer before it goes on without it.
    pub waits: Duration,
}

impl Caller {
    /// The call `key` this caller makes with `args`, as the delegations are asked about it: in the
    /// project of the open record its action is `on`, whatever the call says, or the one the call
    /// names, or else the session's own, and for each conversation it is on or names.
    #[must_use]
    pub fn request(&self, key: &str, args: &Value, on: &Value) -> Request {
        let named = |said: &Value, field: &str| {
            said[field]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        };
        Request {
            representative: self.representative.clone(),
            action: key.to_owned(),
            project_id: named(on, "projectId")
                .or_else(|| named(args, "projectId"))
                .or_else(|| self.project_id.clone()),
            session_ids: named(on, "sessionId")
                .into_iter()
                .chain(named(args, "sessionId"))
                .chain(
                    args["sessionIds"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned),
                )
                .collect(),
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

/// What an agent outside the app is told when the person has not answered yet.
const STILL_ASKED: &str = "the person has not answered yet; execute it again with the same idempotencyKey to wait for their answer";
/// The same for a conversation's agent, which hears the answer whenever it comes.
const STILL_ASKED_HERE: &str = "the person has been asked and has not answered yet. This is not a refusal: they have as long as they need. Do not execute it again and do not look for another way. Go on with what does not depend on it, or say in a few words that it waits for their answer and end your turn; their answer comes to you as a message in this conversation";

/// What a conversation's agent is told of an answer that came after it stopped waiting.
fn late_answer(call: &Value, receipt: &Value, answer: &str) -> String {
    let what = if answer == value("ASK_ANSWERS", "declined") {
        "declined it, so nothing changed; do not try it another way"
    } else if receipt["status"] == json!(value("RECEIPT_STATUSES", "executed")) {
        "allowed it, and it is done"
    } else {
        "allowed it, but it did not go through"
    };
    format!(
        "[Nightshift] The person answered the change you asked for, {} with {}: they {what}. Its receipt: {receipt}. Go on from there, and tell them in a line how it stands.",
        call["key"].as_str().unwrap_or(""),
        call["args"],
    )
}

/// Whether a receipt says the person is being asked.
fn asks_the_person(receipt: &Value) -> bool {
    receipt["status"] == json!(value("RECEIPT_STATUSES", "awaitingApproval"))
}

/// A forwarded call waiting for the screen's receipt, with who stood behind it.
struct Waiting {
    reply: Sender<Value>,
    call: Value,
    /// The session whose agent made the call; `None` for an agent outside the app.
    by: Option<Caller>,
    on_behalf: Option<Value>,
    authority: Option<Value>,
    /// How the screens show it to the person, once they are asked about it.
    held: Option<Value>,
    /// The person's answer, once given, by the contract's name.
    answer: Option<String>,
    at: String,
    /// Its agent stopped waiting: the answer, when it comes, is told to its conversation.
    left: bool,
}

impl Waiting {
    /// The call as the contract's `HeldCall` shapes it; `None` while nobody is asked about it.
    fn to_json(&self, id: &str) -> Option<Value> {
        let held = self.held.as_ref()?;
        Some(json!({
            "callId": id, "call": self.call, "descriptor": held["descriptor"], "mode": held["mode"],
            "about": held["about"], "sessionId": self.by.as_ref().map(|c| &c.session_id),
            "projectId": self.by.as_ref().and_then(|c| c.project_id.as_ref()),
            "onBehalf": self.on_behalf, "at": self.at,
        }))
    }

    /// Whether this is `call` made again by the same agent while the person is asked about it.
    fn is_again(&self, call: &Value, by: Option<&Caller>) -> bool {
        self.held.is_some()
            && self.by.as_ref().map(|c| &c.session_id) == by.map(|c| &c.session_id)
            && (self.call["idempotencyKey"] == call["idempotencyKey"]
                || (by.is_some()
                    && self.call["key"] == call["key"]
                    && self.call["args"] == call["args"]))
    }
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
    conversations: Mutex<Option<Weak<dyn Conversations>>>,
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
            conversations: Mutex::new(None),
        }
    }

    /// Tell `conversations` what the person answers from now on, for as long as it lives.
    pub fn answers_to(&self, conversations: Weak<dyn Conversations>) {
        *self
            .conversations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(conversations);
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
        self.descriptor_of(key)["kind"]
            .as_str()
            .and_then(ActionKind::from_key)
    }

    /// The action `key` as the screen last reported it; null for one it never did.
    fn descriptor_of(&self, key: &str) -> Value {
        self.lock()
            .descriptors
            .iter()
            .find(|d| d["key"] == key)
            .cloned()
            .unwrap_or_default()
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

    /// The screen that runs the calls, while one listens.
    fn screen(&self) -> Option<String> {
        self.lock()
            .screen
            .clone()
            .filter(|_| self.sink.listeners() > 0)
    }

    /// Whether a screen reported its catalog and still listens.
    #[must_use]
    pub fn has_screen(&self) -> bool {
        self.screen().is_some()
    }

    fn publish(&self, kind: &str, mut event: Value) {
        event["type"] = json!(value("EVENT_TYPES", kind));
        event["at"] = json!(nightshift_infra::clock::utc_millis());
        self.sink.publish(&event);
    }

    /// The calls the person is asked about now, oldest first.
    #[must_use]
    pub fn held(&self) -> Vec<Value> {
        let mut all: Vec<Value> = self
            .lock()
            .waiting
            .iter()
            .filter_map(|(id, waiting)| waiting.to_json(id))
            .collect();
        all.sort_by(|a, b| a["at"].as_str().cmp(&b["at"].as_str()));
        all
    }

    /// The person's answer to the held call `id`, by the contract's name, carried out by the
    /// screen that runs calls. `allow` keeps what else the answer allows, before the call goes on;
    /// when it fails, the call waits as before. The first answer counts, and a second changes
    /// nothing.
    ///
    /// # Errors
    /// The call is not held, no screen is open to run it, or what `allow` says.
    pub fn answer<E: From<String>>(
        &self,
        id: &str,
        answer: &str,
        allow: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), E> {
        let screen = self.screen().ok_or_else(|| NO_SCREEN.to_owned())?;
        let held = {
            let mut inner = self.lock();
            let waiting = inner.waiting.get_mut(id);
            let waiting = waiting.ok_or_else(|| format!("no call {id} waits for the person"))?;
            if waiting.answer.is_some() {
                return Ok(());
            }
            waiting.answer = Some(answer.to_owned());
            waiting.to_json(id)
        };
        if let Err(e) = allow() {
            if let Some(waiting) = self.lock().waiting.get_mut(id) {
                waiting.answer = None;
            }
            return Err(e);
        }
        self.publish(
            "catalogAnswer",
            json!({
                "screenId": screen, "held": held,
                "approved": answer != value("ASK_ANSWERS", "declined"),
            }),
        );
        Ok(())
    }

    /// Let the held calls go ahead that something the person allowed since covers.
    ///
    /// # Errors
    /// The delegations cannot be read, or no screen is open to run one.
    pub fn reconsider(&self) -> Result<(), String> {
        let Some(delegated) = self.delegated() else {
            return Ok(());
        };
        let approve = json!(value("APPROVAL_MODES", "approve"));
        let asked: Vec<(String, Request)> = self
            .lock()
            .waiting
            .iter()
            .filter(|(_, w)| w.answer.is_none())
            .filter_map(|(id, w)| {
                let held = w.held.as_ref().filter(|h| h["mode"] == approve)?;
                let key = w.call["key"].as_str().unwrap_or("");
                let on = &held["descriptor"]["on"];
                Some((id.clone(), w.by.as_ref()?.request(key, &w.call["args"], on)))
            })
            .collect();
        for (id, request) in asked {
            let decided = delegated.authority(&request, self.kind_of(&request.action))?;
            if decided.authority == Authority::Run {
                self.answer(&id, value("ASK_ANSWERS", "covered"), || Ok::<_, String>(()))?;
            }
        }
        Ok(())
    }

    /// Withdraw the calls of `session`'s agent the person is asked about: the ones it waits for
    /// as it is stopped, or `all` when the conversation is deleted.
    pub fn withdraw(&self, session: &str, all: bool) {
        let gone: Vec<Waiting> = {
            let mut inner = self.lock();
            let (gone, kept) =
                std::mem::take(&mut inner.waiting)
                    .into_iter()
                    .partition(|(_, w)| {
                        w.held.is_some()
                            && (all || !w.left)
                            && w.by.as_ref().is_some_and(|c| c.session_id == session)
                    });
            inner.waiting = kept;
            let gone: BTreeMap<String, Waiting> = gone;
            gone.into_values().collect()
        };
        if gone.is_empty() {
            return;
        }
        for waiting in &gone {
            // Its agent is ending, so it hears nothing: dropping the call ends its wait.
            self.tell(
                waiting,
                &Value::Null,
                value("ASK_ANSWERS", "withdrawn"),
                None,
            );
        }
        self.publish("catalogAsks", json!({}));
    }

    /// Tell a held call's conversation what came of it, and its agent `told`.
    fn tell(&self, waiting: &Waiting, receipt: &Value, answer: &str, told: Option<String>) {
        let conversations = self
            .conversations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(Weak::upgrade);
        let (Some(caller), Some(conversations)) = (&waiting.by, conversations) else {
            return;
        };
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let held = waiting.held.as_ref().unwrap_or(&Value::Null);
        conversations.answered(
            &caller.session_id,
            ApprovalAnswered {
                key: text(&waiting.call["key"]).unwrap_or_default(),
                description: text(&held["descriptor"]["description"]).unwrap_or_default(),
                about: held["about"].clone(),
                answer: answer.to_owned(),
                done: receipt["status"] == json!(value("RECEIPT_STATUSES", "executed")),
                said: text(&receipt["said"]),
            },
            told,
        );
    }

    /// Forward `call` to the screen and wait for its receipt; `by` names the session that made it.
    /// A session's call carries who stands behind it and what the delegations decide for it now,
    /// and so does its receipt. One the person is asked about waits for their answer.
    ///
    /// # Errors
    /// No screen listens, it does not answer in time, or the delegations cannot be read.
    pub fn call(&self, call: &Value, by: Option<&Caller>) -> Result<Value, String> {
        let key = call
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let (tx, rx) = mpsc::channel();
        if let Some(id) = self.wait_again(call, by, &tx) {
            return Ok(self.answer_of(&id, by, &rx));
        }
        let (on_behalf, authority) = match (by, self.delegated()) {
            (Some(caller), Some(delegated)) => {
                let action = self.descriptor_of(&key);
                let request = caller.request(&key, &call["args"], &action["on"]);
                let answer = delegated.authority(&request, self.kind_of(&key))?;
                (
                    Some(caller.on_behalf(answer.delegation.as_deref())),
                    Some(answer.to_json()),
                )
            }
            (Some(caller), None) => (Some(caller.on_behalf(None)), None),
            (None, _) => (None, None),
        };
        let Some(screen) = self.screen() else {
            return if no_screen::runs(&key) {
                self.run_without_screen(call, on_behalf, authority.as_ref())
            } else {
                Err(NO_SCREEN.to_owned())
            };
        };
        let id = self.next_call_id();
        self.lock().waiting.insert(
            id.clone(),
            Waiting {
                reply: tx,
                call: call.clone(),
                by: by.cloned(),
                on_behalf: on_behalf.clone(),
                authority: authority.clone(),
                held: None,
                answer: None,
                at: nightshift_infra::clock::utc_millis(),
                left: false,
            },
        );
        let mut event = json!({ "callId": id, "screenId": screen, "call": call });
        if let Some(caller) = by {
            event["by"] = json!({ "sessionId": caller.session_id, "title": caller.title });
        }
        if let Some(who) = on_behalf {
            event["onBehalf"] = who;
        }
        if let Some(answer) = authority {
            event["authority"] = answer;
        }
        self.publish("catalogCall", event);
        let Ok(receipt) = rx.recv_timeout(CALL_TIMEOUT) else {
            self.lock().waiting.remove(&id);
            return Err(format!(
                "the screen did not answer the call {key} within {} seconds",
                CALL_TIMEOUT.as_secs()
            ));
        };
        if asks_the_person(&receipt) {
            Ok(self.answer_of(&id, by, &rx))
        } else {
            Ok(receipt)
        }
    }

    /// Wait on the call the person is already asked about when `call` is that one made again.
    fn wait_again(
        &self,
        call: &Value,
        by: Option<&Caller>,
        reply: &Sender<Value>,
    ) -> Option<String> {
        let mut inner = self.lock();
        let (id, waiting) = inner
            .waiting
            .iter_mut()
            .find(|(_, w)| w.is_again(call, by))?;
        waiting.reply = reply.clone();
        waiting.left = false;
        Some(id.clone())
    }

    /// The person's answer to a held call as its receipt, or, when its agent stops waiting first,
    /// a receipt that says they are still asked.
    fn answer_of(&self, id: &str, by: Option<&Caller>, rx: &mpsc::Receiver<Value>) -> Value {
        let mut receipt = self
            .lock()
            .waiting
            .get(id)
            .and_then(|w| w.held.as_ref())
            .map_or_else(|| json!({}), |held| held["receipt"].clone());
        let heard = rx.recv_timeout(by.map_or(SHORT_WAIT, |caller| caller.waits));
        if heard == Err(mpsc::RecvTimeoutError::Timeout) {
            if let Some(waiting) = self.lock().waiting.get_mut(id) {
                waiting.left = true;
            }
        }
        // An answer that came as the wait ended still counts.
        heard.or_else(|_| rx.try_recv()).unwrap_or_else(|_| {
            receipt["detail"] = json!(if by.is_some() {
                STILL_ASKED_HERE
            } else {
                STILL_ASKED
            });
            receipt
        })
    }

    /// Runs a call on the records themselves, when the person allowed it beforehand or its
    /// conversation asks about no such change: with no screen open, nobody is there to ask.
    fn run_without_screen(
        &self,
        call: &Value,
        on_behalf: Option<Value>,
        authority: Option<&Value>,
    ) -> Result<Value, String> {
        if authority.is_none_or(|a| a["authority"] != json!(Authority::Run.key())) {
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
    /// behind it, and is kept with what the delegations decided when it was forwarded. One that
    /// says the person is asked comes with `held`: how the screens show it to them.
    ///
    /// # Errors
    /// No call by that id is waiting, it stopped waiting, or its receipt cannot be kept.
    pub fn resolve(&self, id: &str, mut receipt: Value, held: Option<Value>) -> Result<(), String> {
        let unknown = || format!("no forwarded call {id} is waiting for a receipt");
        let unheard = |_| format!("the call {id} stopped waiting for its receipt");
        if asks_the_person(&receipt) {
            let reply = {
                let mut inner = self.lock();
                let waiting = inner.waiting.get_mut(id).ok_or_else(unknown)?;
                let mut held = held.unwrap_or_else(|| json!({}));
                held["receipt"] = receipt.clone();
                waiting.held = Some(held);
                waiting.reply.clone()
            };
            self.publish("catalogAsks", json!({}));
            return reply.send(receipt).map_err(unheard);
        }
        let waiting = self.lock().waiting.remove(id).ok_or_else(unknown)?;
        let mut kept = Ok(());
        if let Some(mut who) = waiting.on_behalf.clone() {
            // Allowed while it was asked about: the receipt says under which delegation.
            if let Some(since) = receipt["onBehalf"]["delegation"].as_str() {
                who["delegation"] = json!(since);
            }
            receipt["onBehalf"] = who;
            kept = self.keep(id, &receipt, waiting.authority.as_ref());
        }
        if waiting.held.is_some() {
            let answer = waiting
                .answer
                .as_deref()
                .unwrap_or_else(|| value("ASK_ANSWERS", "declined"));
            let told = waiting
                .left
                .then(|| late_answer(&waiting.call, &receipt, answer));
            self.tell(&waiting, &receipt, answer, told);
            self.publish("catalogAsks", json!({}));
        }
        if !waiting.left {
            waiting.reply.send(receipt).map_err(unheard)?;
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{json, Value};

    use super::{session_tools, Caller};

    #[test]
    fn a_change_to_an_open_record_is_weighed_in_that_records_project() {
        let caller = Caller {
            session_id: "s1".into(),
            title: "A talk".into(),
            host: "claude".into(),
            model: None,
            project_id: Some("p1".into()),
            representative: None,
            waits: Duration::ZERO,
        };
        let on = json!({ "projectId": "p2", "councilId": "c1" });
        let project =
            |args: &Value, on: &Value| caller.request("council.stop", args, on).project_id;
        let named = json!({ "projectId": "p3" });
        assert_eq!(project(&json!({}), &on).as_deref(), Some("p2"));
        // Naming another project never moves the change out of its record's own.
        assert_eq!(project(&named, &on).as_deref(), Some("p2"));
        assert_eq!(project(&named, &Value::Null).as_deref(), Some("p3"));
        assert_eq!(project(&json!({}), &Value::Null).as_deref(), Some("p1"));
    }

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
