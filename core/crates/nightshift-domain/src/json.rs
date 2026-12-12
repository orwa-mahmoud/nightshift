//! JSON as Nightshift writes it: canonical (sorted keys, compact, ASCII with `\uXXXX` escapes) for
//! what programs compare, and pretty (sorted keys, two-space indent, UTF-8) for files people read.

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
