//! The doors onto the catalog a chat session's agent reaches: its own, bound to its session, and the open one.

use std::sync::Arc;

use serde_json::{json, Value};

use super::super::catalog::{session_tools, Bridge, Caller, Tool, ANSWER_WAIT, SHORT_WAIT};
use super::super::mcp::Door;
use super::Chat;

/// A session's own way onto the screen: its project bound, its calls named by it, and its agent's
/// permission asked of the person.
pub struct SessionDoor {
    pub(super) chat: Arc<Chat>,
    pub(super) id: String,
}

impl SessionDoor {
    /// The door of the conversation `id`.
    #[must_use]
    pub fn of(chat: &Arc<Chat>, id: &str) -> Self {
        Self {
            chat: Arc::clone(chat),
            id: id.to_owned(),
        }
    }
}

impl Door for SessionDoor {
    fn has_screen(&self) -> bool {
        self.chat.bridge.has_screen()
    }

    fn tools(&self) -> Vec<Tool> {
        let project = self.chat.session(&self.id).ok().and_then(|s| s.project_id);
        session_tools(&self.chat.bridge.descriptors(), project.as_deref())
    }

    fn call(&self, mut call: Value) -> Result<Value, String> {
        let session = self.chat.session(&self.id).map_err(|e| format!("{e:?}"))?;
        let waits = if crate::host_registry::waits_for_the_person(&session.host) {
            ANSWER_WAIT
        } else {
            SHORT_WAIT
        };
        let caller = Caller {
            session_id: session.id,
            title: session.title,
            host: session.host,
            model: session.model,
            project_id: session.project_id,
            waits,
            representative: session.character.character,
        };
        // The session's id keeps its replay keys apart from every other agent's.
        let key = call
            .get("idempotencyKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        call["idempotencyKey"] = json!(format!("{}:{key}", self.id));
        self.chat.bridge.call(&call, Some(&caller))
    }

    fn ask(&self, tool: &str, input: &Value) -> Option<Value> {
        Some(self.chat.ask(&self.id, tool, input.clone(), None).to_json())
    }

    fn own_tools(&self) -> Vec<Value> {
        self.chat
            .offered()
            .iter()
            .flat_map(|t| t.tools(&self.id))
            .collect()
    }

    fn own_call(
        &self,
        name: &str,
        args: &serde_json::Map<String, Value>,
    ) -> Option<Result<Value, String>> {
        self.chat
            .offered()
            .iter()
            .find_map(|t| t.call(&self.id, name, args))
    }
}

/// The catalog's door for an agent outside the browser.
pub struct OpenDoor(pub Arc<Bridge>);

impl Door for OpenDoor {
    fn has_screen(&self) -> bool {
        self.0.has_screen()
    }

    fn tools(&self) -> Vec<Tool> {
        session_tools(&self.0.descriptors(), None)
    }

    fn call(&self, call: Value) -> Result<Value, String> {
        self.0.call(&call, None)
    }

    fn ask(&self, _: &str, _: &Value) -> Option<Value> {
        None
    }
}
