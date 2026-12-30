//! The targets and the texts a tool call names in its input.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use nightshift_domain::words::pattern;

static PATH_KEY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)((^|_)(path|filepath|file|filename|directory|dir|uri|name)$|^(target|destination|dest|source|src)$)",
    )
});

static COMMAND_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(^|_)(command|cmd|script)$"));

static DIR_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(directory|dir)$"));

static NAME_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(name|filename|file)$"));

/// A file tool's targets, as its payload names them: paths, and commands to read as commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Path(String),
    Command(String),
}

fn all_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| all_strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| all_strings(x, out)),
        _ => {}
    }
}

fn objects<'v>(v: &'v Value, out: &mut Vec<&'v serde_json::Map<String, Value>>) {
    match v {
        Value::Object(o) => {
            out.push(o);
            o.values().for_each(|x| objects(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| objects(x, out)),
        _ => {}
    }
}

/// A file tool's targets from its payload's tool input at `input_path`: every value of a
/// path-like key, every value of a command-like key, and each directory joined with each name,
/// object by object in document order. `None` for a payload that is not JSON.
#[must_use]
pub fn payload_targets(raw: &str, input_path: &str) -> Option<Vec<Target>> {
    let doc: Value = serde_json::from_str(raw).ok()?;
    let Some(at) = input_path
        .trim_start_matches('.')
        .split('.')
        .filter(|k| !k.is_empty())
        .try_fold(&doc, |at, key| at.get(key))
    else {
        return Some(Vec::new());
    };
    let mut objs = Vec::new();
    objects(at, &mut objs);
    let mut out = Vec::new();
    for o in objs {
        out.extend(keyed_strings(o, &PATH_KEY).into_iter().map(Target::Path));
        out.extend(
            keyed_strings(o, &COMMAND_KEY)
                .into_iter()
                .map(Target::Command),
        );
        let (dirs, names) = (keyed_strings(o, &DIR_KEY), keyed_strings(o, &NAME_KEY));
        for d in &dirs {
            out.extend(names.iter().map(|n| Target::Path(format!("{d}/{n}"))));
        }
    }
    Some(out)
}

/// Every text a tool call's payload hands its tool.
#[must_use]
pub fn payload_texts(raw: &str, host: &str) -> Vec<String> {
    let input = crate::host::hosts::field(host, "IN_TOOL_INPUT")
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| ".tool_input".into());
    let mut out = Vec::new();
    if let Ok(doc) = serde_json::from_str::<Value>(raw) {
        let at = input
            .trim_start_matches('.')
            .split('.')
            .filter(|k| !k.is_empty())
            .try_fold(&doc, |at, key| at.get(key));
        if let Some(at) = at {
            all_strings(at, &mut out);
        }
    }
    out
}

/// Every string under the keys of `o` that `re` matches, in document order.
fn keyed_strings(o: &serde_json::Map<String, Value>, re: &Regex) -> Vec<String> {
    let mut v = Vec::new();
    for (_, val) in o.iter().filter(|(k, _)| re.is_match(k)) {
        all_strings(val, &mut v);
    }
    v
}
