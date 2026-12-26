//! The app's MCP servers, as JSON-RPC requests in and responses out: the catalog's three tools for
//! any agent outside the browser, and on a chat session's own endpoint the permission tool its
//! agent asks through. Each request stands alone; a local agent needs no session.

use serde_json::{json, Map, Value};

use super::catalog::{Tool, NO_SCREEN};
use super::contract::{replaced, value};

/// The protocol versions the servers speak, newest first.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const SERVER_VERSION: &str = "1";
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// What a server reaches the open screen through, and the permission it may ask.
pub trait Door {
    fn has_screen(&self) -> bool;
    fn tools(&self) -> Vec<Tool>;
    /// Run `call` on the screen; its receipt.
    ///
    /// # Errors
    /// The screen cannot be reached or does not answer.
    fn call(&self, call: Value) -> Result<Value, String>;
    /// Ask the person whether `tool` may run with `input`; `None` on a server without the
    /// permission tool. Blocks until they answer.
    fn ask(&self, tool: &str, input: &Value) -> Option<Value>;
    /// Tools the server itself runs for this door's agent, beside the screen's catalog: each an
    /// MCP tool descriptor.
    fn own_tools(&self) -> Vec<Value> {
        Vec::new()
    }
    /// Run one of [`Door::own_tools`]: `None` when `name` is none of them. The text answers the
    /// agent; an error is told to it as one, with what to do.
    fn own_call(&self, _name: &str, _args: &Map<String, Value>) -> Option<Result<Value, String>> {
        None
    }
}

/// `tool` marked as one that only reads, by the protocol's own hint: a host whose agent is in its plan
/// mode then runs it without asking the person.
pub(super) fn reads_only(mut tool: Value) -> Value {
    tool["annotations"] = json!({ "readOnlyHint": true });
    tool
}

fn text(value: &Value, is_error: bool) -> Value {
    let shown = value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned);
    let mut out = json!({ "content": [{ "type": "text", "text": shown }] });
    if is_error {
        out["isError"] = json!(true);
    }
    out
}

fn tool_list(door: &dyn Door, permission: bool) -> Vec<Value> {
    let mut tools = door.own_tools();
    if permission {
        tools.push(json!({
            "name": super::contract::text("PERMISSION_TOOL"),
            "description": "Asks the person whether a tool call may run, or puts a question to them.",
            "inputSchema": { "type": "object", "properties": { "tool_name": { "type": "string" }, "input": {}, "tool_use_id": { "type": "string" } }, "required": ["tool_name"] },
        }));
    }
    tools.push(reads_only(json!({
        "name": value("CATALOG_TOOLS", "catalog"),
        "description": "Lists the actions the open screen offers right now, each with its key, kind and one sentence. The list changes as the screen changes, so read it again after a page changes. Describe one, then execute it.",
        "inputSchema": { "type": "object", "properties": {} },
    })));
    tools.push(reads_only(json!({
        "name": value("CATALOG_TOOLS", "describe"),
        "description": "Returns one action's kind and arguments. key is an action key from catalog.",
        "inputSchema": { "type": "object", "properties": { "key": { "type": "string", "description": "The action key from catalog, such as dock.move." } }, "required": ["key"] },
    })));
    tools.push(json!({
        "name": value("CATALOG_TOOLS", "execute"),
        "description": "Runs one action on the open screen and returns its receipt. Pass expectedRevision from the last receipt so a stale call is refused, and your own idempotencyKey so the same key runs once. A change waits while the person is asked in the app, and its receipt says what became of it; one that still says awaiting-approval is executed again with the same idempotencyKey to go on waiting.",
        "inputSchema": { "type": "object", "properties": {
            "key": { "type": "string", "description": "The action key from catalog." },
            "args": { "type": "object", "additionalProperties": {}, "description": "The action's arguments. Omit them when it takes none." },
            "expectedRevision": { "type": "integer", "description": "The revision from the last receipt. An older one is refused." },
            "idempotencyKey": { "type": "string", "description": "Your replay id. The same key runs once." },
        }, "required": ["key", "idempotencyKey"] },
    }));
    tools
}

fn entries(tools: &[Tool]) -> Vec<Value> {
    let mut out: Vec<Value> = tools
        .iter()
        .map(|t| json!({ "key": t.descriptor["key"], "kind": t.descriptor["kind"], "description": t.descriptor["description"] }))
        .collect();
    out.sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
    out
}

fn invalid(tool: &str, why: &str) -> Value {
    text(
        &json!(format!("Invalid arguments for tool {tool}: {why}")),
        true,
    )
}

fn call_tool(
    door: &dyn Door,
    permission: bool,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Value, (i64, String)> {
    if let Some(ran) = door.own_call(name, args) {
        return Ok(ran.map_or_else(|e| text(&json!(e), true), |answer| text(&answer, false)));
    }
    if permission && name == super::contract::text("PERMISSION_TOOL") {
        return Ok(ask_permission(door, name, args));
    }
    if name == value("CATALOG_TOOLS", "catalog") {
        return Ok(catalog(door));
    }
    if name == value("CATALOG_TOOLS", "describe") {
        return Ok(describe(door, name, args));
    }
    if name == value("CATALOG_TOOLS", "execute") {
        return Ok(execute(door, name, args));
    }
    let why = replaced("REPLACED_TOOLS", name).map_or_else(
        || format!("Tool {name} not found"),
        |now| format!("Tool {name} is now {now}"),
    );
    Err((INVALID_PARAMS, why))
}

/// The text argument `key` of a tool call, when it is text.
fn text_arg<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

/// Asks the person whether a tool may run, through the door's permission tool.
fn ask_permission(door: &dyn Door, name: &str, args: &Map<String, Value>) -> Value {
    let Some(tool) = text_arg(args, "tool_name") else {
        return invalid(name, "tool_name must be text");
    };
    let input = args.get("input").cloned().unwrap_or(Value::Null);
    door.ask(tool, &input).map_or_else(
        || invalid(name, "this server has no permission tool"),
        |a| text(&a, false),
    )
}

/// The actions the open screen offers, or the ones that run without one when no screen is open.
fn catalog(door: &dyn Door) -> Value {
    if door.has_screen() {
        text(
            &json!({ "screenOpen": true, "actions": entries(&door.tools()) }),
            false,
        )
    } else {
        text(
            &json!({ "screenOpen": false, "actions": entries(&door.tools()), "detail": NO_SCREEN }),
            false,
        )
    }
}

/// What a call that names an action by an earlier key is told; `None` for any other key.
fn renamed(key: &str) -> Option<Value> {
    let now = replaced("REPLACED_ACTIONS", key)?;
    let describe = value("CATALOG_TOOLS", "describe");
    Some(text(
        &json!(format!(
            "{key} is now {now}; {describe} {now} says what it takes"
        )),
        true,
    ))
}

/// One action of the open screen with the arguments it takes.
fn describe(door: &dyn Door, name: &str, args: &Map<String, Value>) -> Value {
    let Some(key) = text_arg(args, "key") else {
        return invalid(name, "key must be text");
    };
    if let Some(said) = renamed(key) {
        return said;
    }
    let offered = door
        .tools()
        .into_iter()
        .find(|t| t.descriptor["key"] == key);
    if offered.is_none() && !door.has_screen() {
        return text(&json!(NO_SCREEN), true);
    }
    match offered {
        Some(t) => {
            let mut d = t.descriptor.clone();
            d["arguments"] = t.schema;
            text(&d, false)
        }
        None => text(
            &json!(format!(
                "no action {key} is on the open screen; read catalog again"
            )),
            true,
        ),
    }
}

/// Runs an action on the open screen and answers its receipt.
fn execute(door: &dyn Door, name: &str, args: &Map<String, Value>) -> Value {
    let (Some(key), Some(idem)) = (text_arg(args, "key"), text_arg(args, "idempotencyKey")) else {
        return invalid(name, "key and idempotencyKey must be text");
    };
    if let Some(said) = renamed(key) {
        return said;
    }
    let expected = match args.get("expectedRevision") {
        None => None,
        Some(v) if v.is_i64() || v.is_u64() => Some(v.clone()),
        Some(_) => return invalid(name, "expectedRevision must be a whole number"),
    };
    let offered = door
        .tools()
        .into_iter()
        .find(|t| t.descriptor["key"] == key);
    if offered.is_none() && !door.has_screen() {
        return text(&json!(NO_SCREEN), true);
    }
    // An action the screen does not offer still reaches it, so the answer is its receipt.
    let bound = offered.map_or_default(|t| t.bound);
    let mut sent = args
        .get("args")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    // Bound arguments, such as a project session's own project, always win.
    sent.extend(bound);
    let mut call = json!({ "key": key, "args": sent, "idempotencyKey": idem });
    if let Some(r) = expected {
        call["expectedRevision"] = r;
    }
    door.call(call)
        .map_or_else(|e| text(&json!(e), true), |receipt| text(&receipt, false))
}

fn respond(door: &dyn Door, permission: bool, message: &Value) -> Option<Value> {
    let id = message.get("id").filter(|i| !i.is_null())?.clone();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .copied()
                .unwrap_or(VERSIONS[0]);
            Ok(
                json!({ "protocolVersion": version, "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": super::contract::text("MCP_SERVER_NAME"), "version": SERVER_VERSION } }),
            )
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_list(door, permission) })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let empty = Map::new();
            let args = params
                .get("arguments")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            call_tool(door, permission, name, args)
        }
        other => Err((METHOD_NOT_FOUND, format!("Method not found: {other}"))),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

/// The response to a JSON-RPC body: one message or a batch. `None` when it holds only
/// notifications, which need no answer. `permission` offers the permission tool.
#[must_use]
pub fn handle(door: &dyn Door, permission: bool, body: &Value) -> Option<Value> {
    match body {
        Value::Array(batch) => {
            let out: Vec<Value> = batch
                .iter()
                .filter_map(|m| respond(door, permission, m))
                .collect();
            (!out.is_empty()).then_some(Value::Array(out))
        }
        message => respond(door, permission, message),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use serde_json::{json, Map, Value};

    use super::{handle, Door, Tool};
    use crate::app::contract::entries;

    /// A door with no action of its own, which counts the calls that reach the screen.
    struct Screen {
        open: bool,
        reached: Cell<usize>,
    }

    impl Door for Screen {
        fn has_screen(&self) -> bool {
            self.open
        }
        fn tools(&self) -> Vec<Tool> {
            Vec::new()
        }
        fn call(&self, call: Value) -> Result<Value, String> {
            self.reached.set(self.reached.get() + 1);
            Ok(call)
        }
        fn ask(&self, _: &str, _: &Value) -> Option<Value> {
            None
        }
    }

    fn call(door: &Screen, tool: &str, args: &Value) -> Value {
        let asked = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args } });
        handle(door, false, &asked).expect("an answer")
    }

    #[test]
    fn a_tool_that_only_reads_says_so_and_one_that_acts_does_not() {
        let door = Screen {
            open: true,
            reached: Cell::new(0),
        };
        let listed = handle(
            &door,
            true,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .expect("an answer");
        let marked: Vec<(&str, bool)> = listed["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .map(|t| {
                let reads = t["annotations"]["readOnlyHint"] == true;
                (t["name"].as_str().expect("a name"), reads)
            })
            .collect();
        assert_eq!(
            marked,
            [
                ("permission", false),
                ("catalog", true),
                ("describe", true),
                ("execute", false)
            ]
        );
    }

    #[test]
    fn a_call_by_an_earlier_name_is_told_the_current_one_and_changes_nothing() {
        for open in [true, false] {
            let door = Screen {
                open,
                reached: Cell::new(0),
            };
            for (earlier, now) in entries("REPLACED_ACTIONS") {
                for (tool, more) in [("describe", None), ("execute", Some("k1"))] {
                    let mut args = Map::from_iter([("key".to_owned(), json!(earlier))]);
                    args.extend(more.map(|k| ("idempotencyKey".to_owned(), json!(k))));
                    let said = call(&door, tool, &Value::Object(args));
                    assert_eq!(said["result"]["isError"], true, "{earlier}: {said}");
                    let text = said["result"]["content"][0]["text"].as_str().unwrap_or("");
                    assert!(
                        text.starts_with(&format!("{earlier} is now {now};")),
                        "{text}"
                    );
                }
            }
            assert_eq!(door.reached.get(), 0);
        }
        let door = Screen {
            open: true,
            reached: Cell::new(0),
        };
        let said = call(&door, "runs", &json!({}));
        assert_eq!(said["error"]["message"], "Tool runs is now shifts");
    }
}
