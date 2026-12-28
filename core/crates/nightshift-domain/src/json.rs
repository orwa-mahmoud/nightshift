//! JSON as Nightshift writes it: canonical (sorted keys, compact, ASCII with `\uXXXX` escapes) for
//! what programs compare, and pretty (sorted keys, two-space indent, UTF-8) for files people read;
//! and its text fields read back, each one that is wrong named.

use std::fmt::Write as _;

use serde_json::Value;

use crate::rules::canonical as canonical_string;

/// The value as canonical JSON.
#[must_use]
pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::String(s) => out.push_str(&canonical_string(s)),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&canonical_string(key));
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The value as a person reads it: sorted keys, two spaces a level, strings in UTF-8.
#[must_use]
pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(&sorted(value)).unwrap_or_default()
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sorted(&map[k])))
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// The value as `jq -aS --indent 2` writes it: sorted keys, two spaces a level, every string in
/// ASCII with `\uXXXX` escapes.
#[must_use]
pub fn pretty_ascii(value: &Value) -> String {
    let mut out = String::new();
    write_pretty_ascii(value, 0, &mut out);
    out
}

fn write_pretty_ascii(value: &Value, depth: usize, out: &mut String) {
    let pad = |n: usize| "  ".repeat(n);
    match value {
        Value::String(s) => out.push_str(&canonical_string(s)),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Array(items) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&pad(depth + 1));
                write_pretty_ascii(item, depth + 1, out);
            }
            put!(out, "\n{}]", pad(depth));
        }
        Value::Object(map) => {
            out.push_str("{\n");
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                put!(out, "{}{}: ", pad(depth + 1), canonical_string(key));
                write_pretty_ascii(&map[key], depth + 1, out);
            }
            put!(out, "\n{}}}", pad(depth));
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The value as compact JSON in its own key order, strings in UTF-8 with control characters and
/// DEL escaped: the text a ledger value is compared and spliced by.
#[must_use]
pub fn compact(value: &Value) -> String {
    let mut out = String::new();
    write_compact(value, &mut out);
    out
}

/// One JSON string literal.
#[must_use]
pub fn string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    push_string(s, &mut out);
    out
}

/// The short escape JSON has for `c`, when it has one.
pub(crate) fn escaped(c: char) -> Option<&'static str> {
    Some(match c {
        '"' => "\\\"",
        '\\' => "\\\\",
        '\n' => "\\n",
        '\r' => "\\r",
        '\t' => "\\t",
        '\u{8}' => "\\b",
        '\u{c}' => "\\f",
        _ => return None,
    })
}

fn push_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        if let Some(short) = escaped(c) {
            out.push_str(short);
        } else if (c as u32) < 0x20 || c == '\u{7f}' {
            put!(out, "\\u{:04x}", c as u32);
        } else {
            out.push(c);
        }
    }
    out.push('"');
}

fn write_compact(value: &Value, out: &mut String) {
    match value {
        Value::String(s) => push_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (key, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_string(key, out);
                out.push(':');
                write_compact(v, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_json_sorts_keys_and_escapes_non_ascii() {
        let value: Value =
            serde_json::from_str(r#"{"b":[1,{"z":"é","a":null}],"a":true}"#).expect("reads");
        assert_eq!(
            canonical(&value),
            r#"{"a":true,"b":[1,{"a":null,"z":"\u00e9"}]}"#
        );
        assert_eq!(pretty(&value), "{\n  \"a\": true,\n  \"b\": [\n    1,\n    {\n      \"a\": null,\n      \"z\": \"é\"\n    }\n  ]\n}");
    }
}

#[cfg(test)]
mod pretty_tests {
    use super::*;

    #[test]
    fn pretty_ascii_sorts_indents_and_escapes() {
        let v: Value = serde_json::from_str(r#"{"b":[1,{"z":"é","a":[]}],"a":{}}"#).expect("json");
        assert_eq!(
            pretty_ascii(&v),
            "{\n  \"a\": {},\n  \"b\": [\n    1,\n    {\n      \"a\": [],\n      \"z\": \"\\u00e9\"\n    }\n  ]\n}"
        );
    }
}

/// What `v` holds under `key`; null when it holds nothing there.
#[must_use]
pub fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

/// The text field `field` of `v`, which must be there.
///
/// # Errors
/// The field is missing or is not text.
pub fn text_field(v: &Value, field: &str) -> Result<String, String> {
    v.get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} must be text"))
}

/// The text field `field` of `v`, which may be missing or null.
///
/// # Errors
/// The field is there and is neither text nor null.
pub fn optional_text_field(v: &Value, field: &str) -> Result<Option<String>, String> {
    match v.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{field} must be text or null")),
    }
}
