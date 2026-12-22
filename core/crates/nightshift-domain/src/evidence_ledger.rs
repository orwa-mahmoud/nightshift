//! The findings ledger: one JSON record per line, each checked against the v1 finding schema.
//! It validates records; it does not verify a tick or interpret what a finding means.

use serde_json::{Map, Value};

use crate::json::canonical;

/// The ladder a finding climbs, lowest first.
pub const LADDER: [&str; 6] = [
    "declared",
    "observed",
    "reproduced",
    "measured",
    "verified-after-change",
    "human-accepted",
];

/// The columns `render` and `export-tsv` read, in export order.
pub const COLS: [&str; 12] = [
    "id",
    "domain",
    "sourceClass",
    "source",
    "scope",
    "severity",
    "confidence",
    "impact",
    "status",
    "ladder",
    "locator",
    "host",
];

/// What the v1 schema names: the required keys and the values each enumerated field takes.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    pub required: Vec<String>,
    pub severity: Vec<Value>,
    pub confidence: Vec<Value>,
    pub impact: Vec<Value>,
    pub status: Vec<Value>,
    pub ladder: Vec<Value>,
}

impl Schema {
    /// The schema from its JSON text; `None` when a list it names is missing.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let doc: Value = serde_json::from_str(text).ok()?;
        let list = |k: &str| doc.get(k).and_then(Value::as_array).cloned();
        Some(Self {
            required: list("required")?
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            severity: list("severity")?,
            confidence: list("confidence")?,
            impact: list("impact")?,
            status: list("status")?,
            ladder: list("ladder")?,
        })
    }
}

/// The truth Python gives a value: null, false, zero and empty strings, lists and objects are
/// false.
#[must_use]
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => false,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Bool(true) => true,
    }
}

fn field<'a>(rec: &'a Value, key: &str) -> &'a Value {
    rec.get(key).unwrap_or(&Value::Null)
}

/// An evidence id: a letter or digit, then letters, digits, `_` or `-`.
#[must_use]
pub fn id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(c))
}

fn sorted(map: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<(&String, &Value)> = map.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

fn pyrepr(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(pyrepr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            sorted(o)
                .iter()
                .map(|(k, v)| format!("'{}': {}", quote(k), pyrepr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::String(s) => format!("'{}'", quote(s)),
        other => pystr(other),
    }
}

fn quote(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// A value as Python's `str()` prints it.
#[must_use]
pub fn pystr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => pyrepr(v),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
    }
}

fn rank(ladder: &Value) -> Option<usize> {
    ladder
        .as_str()
        .and_then(|l| LADDER.iter().position(|r| *r == l))
}

/// The ladder of the last earlier record that carries record `i`'s id, when its id is set.
#[must_use]
pub fn previous_ladder(records: &[Value], i: usize) -> Option<Value> {
    let id = field(&records[i], "id");
    records[..i]
        .iter()
        .filter(|r| field(r, "id") == id && truthy(field(r, "id")))
        .map(|r| field(r, "ladder").clone())
        .next_back()
}

/// Every contract failure of `rec`, in schema order; `prev` is the ladder an earlier record of the
/// same id stood at.
#[must_use]
pub fn validate(rec: &Value, prev: Option<&Value>, schema: &Schema) -> Vec<String> {
    if !rec.is_object() {
        return vec!["record is not an object".into()];
    }
    let mut errors: Vec<String> = schema
        .required
        .iter()
        .filter(|k| rec.get(k.as_str()).is_none())
        .map(|k| format!("missing {k}"))
        .collect();
    if field(rec, "schemaVersion") != &Value::from(1) {
        errors.push("unsupported schemaVersion".into());
    }
    for (key, list) in [
        ("severity", &schema.severity),
        ("confidence", &schema.confidence),
        ("impact", &schema.impact),
        ("status", &schema.status),
        ("ladder", &schema.ladder),
    ] {
        if !list.contains(field(rec, key)) {
            let words: Vec<String> = list.iter().map(pystr).collect();
            errors.push(format!("invalid {key}: it is one of {}", words.join(", ")));
        }
    }
    if let Some(id) = field(rec, "id").as_str() {
        if !id_ok(id) {
            errors.push("invalid id".into());
        }
    }
    let locator = serde_json::to_string(field(rec, "locator")).unwrap_or_default();
    if locator.contains("://") && !truthy(field(rec, "untrusted")) {
        errors.push("remote locator requires untrusted=true".into());
    }
    if let Some(prev) = prev {
        let promoted =
            matches!((rank(prev), rank(field(rec, "ladder"))), (Some(old), Some(new)) if new > old);
        if promoted && field(rec, "promoteBy") == "prose" {
            errors.push("ladder must not be promoted by prose".into());
        }
    }
    errors
}

/// A new record with the defaults `append` supplies for every key it lacks: schema version,
/// first seen and last checked, a digest of the record so far, empty action, fix, verification,
/// disposition and rollback, and its source and source class taken from the command and tool
/// when it names none.
#[must_use]
pub fn with_defaults(rec: &Map<String, Value>, now: &str) -> Map<String, Value> {
    let had = |k: &str| rec.contains_key(k);
    let mut r = rec.clone();
    if !had("schemaVersion") {
        r.insert("schemaVersion".into(), Value::from(1));
    }
    if !had("firstSeen") {
        r.insert("firstSeen".into(), Value::from(now));
    }
    if !had("lastChecked") {
        let first = r.get("firstSeen").cloned().unwrap_or(Value::Null);
        r.insert("lastChecked".into(), first);
    }
    if !had("digest") {
        let text = canonical(&Value::Object(r.clone()));
        r.insert(
            "digest".into(),
            Value::from(crate::punch::digest_bytes(text.as_bytes())),
        );
    }
    for k in [
        "action",
        "fix",
        "verificationLocator",
        "disposition",
        "rollback",
    ] {
        if !had(k) {
            r.insert(k.into(), Value::from(""));
        }
    }
    let given = |k: &str| rec.get(k).is_some_and(truthy);
    if !given("source") {
        let v = if given("sourceCommand") {
            rec["sourceCommand"].clone()
        } else {
            Value::from("")
        };
        r.insert("source".into(), v);
    }
    if !given("sourceClass") {
        let v = if given("sourceTool") {
            rec["sourceTool"].clone()
        } else {
            Value::from("unknown")
        };
        r.insert("sourceClass".into(), v);
    }
    r
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|")
        .replace("\r\n", "<br>")
        .replace(['\n', '\r'], "<br>")
}

/// The ledger as the Markdown page `render` writes.
#[must_use]
pub fn render(records: &[Value]) -> String {
    let mut md = String::from(
        "# Evidence ledger\n\nMachine source: `evidence/findings.jsonl`. Nightshift checks the records' shape; it does not\nverify a Nightshift tick or interpret domain meaning.\n\n| ID | Domain | Severity | Ladder | Status | Locator |\n| --- | --- | --- | --- | --- | --- |\n",
    );
    for rec in records {
        md.push('|');
        for key in ["id", "domain", "severity", "ladder", "status", "locator"] {
            md.push(' ');
            md.push_str(&md_cell(&pystr(field(rec, key))));
            md.push_str(" |");
        }
        md.push('\n');
    }
    if records.is_empty() {
        md.push_str("| — | — | — | — | — | empty |\n");
    }
    md
}

/// The ledger as tab-separated columns: a header, then one row per record, a key the record lacks
/// left empty.
#[must_use]
pub fn export_tsv(records: &[Value]) -> String {
    let mut out = COLS.join("\t");
    out.push('\n');
    for rec in records {
        let cells: Vec<String> = COLS
            .iter()
            .map(|k| {
                if rec.get(*k).is_some() {
                    pystr(field(rec, k)).replace('\t', " ")
                } else {
                    String::new()
                }
            })
            .collect();
        out.push_str(&cells.join("\t"));
        out.push('\n');
    }
    out
}

/// The label a record's failures are named by: its id, or `?` when it has none.
#[must_use]
pub fn label(rec: &Value) -> String {
    let id = field(rec, "id");
    if truthy(id) {
        pystr(id)
    } else {
        "?".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Schema {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../plugins/nightshift/config/schemas/v1/finding.json"
        ))
        .expect("the schema reads");
        Schema::parse(&text).expect("the schema parses")
    }

    #[test]
    fn a_new_finding_gets_its_defaults_and_passes() {
        let rec = json!({"id": "f1", "domain": "tests", "scope": "repo", "severity": "low", "confidence": "high", "impact": "developer", "status": "open", "ladder": "observed", "locator": "src/a.rs:1", "host": "claude", "workTarget": "/w", "sourceCommand": "cargo test"});
        let full = Value::Object(with_defaults(
            rec.as_object().expect("an object"),
            "2026-12-12T00:00:00Z",
        ));
        assert_eq!(full["source"], "cargo test");
        assert_eq!(full["sourceClass"], "unknown");
        assert_eq!(full["lastChecked"], "2026-12-12T00:00:00Z");
        assert_eq!(full["digest"].as_str().map(str::len), Some(64));
        assert_eq!(validate(&full, None, &schema()), Vec::<String>::new());
    }

    #[test]
    fn prose_cannot_climb_the_ladder() {
        let mut rec = json!({"schemaVersion": 1, "id": "f1", "ladder": "measured", "promoteBy": "prose", "locator": "https://x"});
        let errors = validate(&rec, Some(&json!("observed")), &schema());
        assert!(errors.contains(&"ladder must not be promoted by prose".to_owned()));
        assert!(errors.contains(&"remote locator requires untrusted=true".to_owned()));
        rec["promoteBy"] = json!("command");
        assert!(!validate(&rec, Some(&json!("observed")), &schema())
            .contains(&"ladder must not be promoted by prose".to_owned()));
    }
}
