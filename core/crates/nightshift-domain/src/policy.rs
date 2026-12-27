//! The shift policy: the snapshot Start freezes for one shift, `shift-policy.json`.
//!
//! A snapshot is read whole and checked field by field, in the order the plugin always has, so the
//! first problem found is the one reported, worded as the owner has seen it.

use serde_json::{Map, Value};

/// Every top-level field a snapshot may carry.
pub const SHIFT_FIELDS: &[&str] = &[
    "schemaVersion",
    "shiftId",
    "createdAt",
    "source",
    "deadlineEpoch",
    "verificationLevel",
    "toolingPolicy",
    "launchScope",
    "launchProvenance",
    "budgets",
    "completionMode",
    "selectedDebt",
    "allowances",
    "gatesDigest",
    "contractDigest",
    "itemsDigest",
    "shift",
    "recovery",
    "handoff",
    "archive",
    "receipts",
    "catalogs",
    crate::rules::AGENTS_BLOCK,
];

const REQUIRED: &[&str] = &[
    "schemaVersion",
    "shiftId",
    "createdAt",
    "source",
    "verificationLevel",
    "toolingPolicy",
];

const CATALOGS: &[&str] = &[
    "edge-cases",
    "evidence",
    "gates",
    "morning-reports",
    "plan-contracts",
    "plan-items",
    "priorities",
    "profiles",
    "receipts",
    "shifts",
    "tags",
];

/// What reading a snapshot found.
#[derive(Debug, Clone, PartialEq)]
pub enum ShiftPolicy {
    /// No snapshot file.
    Absent,
    /// A snapshot that cannot be used, with the reason as the owner reads it.
    Malformed(String),
    /// A valid snapshot.
    Ok(Snapshot),
}

/// A valid snapshot and the facts read from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub shift_id: String,
    pub document: Map<String, Value>,
}

impl Snapshot {
    /// The snapshot as canonical JSON, the form `shift-policy get` prints.
    #[must_use]
    pub fn canonical(&self) -> String {
        crate::json::canonical(&Value::Object(self.document.clone()))
    }
}

impl ShiftPolicy {
    /// Read a snapshot from its text, or `None` when there is no file.
    #[must_use]
    pub fn read(text: Option<&str>) -> Self {
        let Some(text) = text else {
            return Self::Absent;
        };
        // A document with nothing in it reads as an empty object, so it names what is missing.
        let text = if text.trim().is_empty() { "{}" } else { text };
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return Self::Malformed("the document is not JSON".to_owned());
        };
        let Value::Object(document) = value else {
            return Self::Malformed("the document is not a JSON object".to_owned());
        };
        match validate(&document) {
            Ok(shift_id) => Self::Ok(Snapshot { shift_id, document }),
            Err(reason) => Self::Malformed(reason),
        }
    }

    /// The deadline a valid snapshot records, as a UNIX epoch.
    #[must_use]
    pub fn deadline_epoch(&self) -> Option<i64> {
        match self {
            Self::Ok(snapshot) => snapshot.document.get("deadlineEpoch")?.as_i64(),
            _ => None,
        }
    }

    /// The shift id of a valid snapshot.
    #[must_use]
    pub fn shift_id(&self) -> Option<&str> {
        match self {
            Self::Ok(snapshot) => Some(&snapshot.shift_id),
            _ => None,
        }
    }
}

fn fail<T>(field: &str, problem: &str) -> Result<T, String> {
    Err(format!("{field} {problem}"))
}

fn is_lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex_field(value: Option<&Value>, len: usize) -> bool {
    matches!(value, Some(Value::String(s)) if is_lower_hex(s, len))
}

/// A whole number written as plain digits.
fn is_uint(value: &Value) -> bool {
    value.as_u64().is_some()
}

fn text_in(value: Option<&Value>, allowed: &[&str]) -> bool {
    matches!(value, Some(Value::String(s)) if allowed.contains(&s.as_str()))
}

/// The value at a dotted path inside an object, `None` when a step is missing or not an object.
fn dig<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(value, |v, part| v.as_object()?.get(part))
}

/// A field of an optional preference block: absent block or field reads as unset.
fn optional_in(block: Option<&Value>, path: &str, ok: impl Fn(&Value) -> bool) -> bool {
    match block.and_then(|b| dig(b, path)) {
        None | Some(Value::Null) => true,
        Some(v) => ok(v),
    }
}

fn validate(doc: &Map<String, Value>) -> Result<String, String> {
    let shift_id = check_identity(doc)?;
    check_budgets(doc)?;
    check_receipts_and_catalogs(doc)?;
    check_debt_and_allowances(doc)?;
    Ok(shift_id)
}

/// The fields every snapshot carries, and the scalar choices it records.
fn check_identity(doc: &Map<String, Value>) -> Result<String, String> {
    if let Some(key) = doc.keys().find(|k| !SHIFT_FIELDS.contains(&k.as_str())) {
        return fail(key, "is not a shift-policy field");
    }
    if let Some(key) = REQUIRED.iter().find(|k| !doc.contains_key(**k)) {
        return fail(key, "is missing");
    }
    if doc.get("schemaVersion") != Some(&Value::from(1)) {
        return fail("schemaVersion", "must be 1");
    }
    let shift_id = shift_id(doc)?;
    if !matches!(doc.get("createdAt"), Some(Value::String(s)) if !s.is_empty()) {
        return fail("createdAt", "must be a UTC timestamp");
    }
    if !text_in(doc.get("source"), &["composition", "start-defaults"]) {
        return fail("source", "must be composition or start-defaults");
    }
    if !text_in(
        doc.get("verificationLevel"),
        &["none", "final", "per-item", "custom"],
    ) {
        return fail(
            "verificationLevel",
            "must be none, final, per-item, or custom",
        );
    }
    if !text_in(
        doc.get("toolingPolicy"),
        &["existing-tools", "review-missing", "auto-add"],
    ) {
        return fail(
            "toolingPolicy",
            "must be existing-tools, review-missing, or auto-add",
        );
    }
    if !matches!(
        doc.get("launchScope"),
        None | Some(Value::Null | Value::String(_))
    ) {
        return fail(
            "launchScope",
            "must be the host's own name for the scope, as a string",
        );
    }
    let provenance = doc.get("launchProvenance");
    if !(matches!(provenance, None | Some(Value::Null))
        || text_in(provenance, &["observed", "unavailable"]))
    {
        return fail("launchProvenance", "must be observed or unavailable");
    }
    if !matches!(doc.get("deadlineEpoch"), None | Some(Value::Null))
        && !doc.get("deadlineEpoch").is_some_and(is_uint)
    {
        return fail("deadlineEpoch", "must be a UNIX epoch or null");
    }
    check_digests(doc)?;
    Ok(shift_id)
}

/// The shift's id: 16 lowercase hex characters or a UUID.
fn shift_id(doc: &Map<String, Value>) -> Result<String, String> {
    match doc.get("shiftId") {
        Some(Value::String(s))
            if (s.len() == 16 || s.len() == 36)
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-') =>
        {
            Ok(s.clone())
        }
        _ => fail("shiftId", "must be 16 lowercase hex characters or a UUID"),
    }
}

/// The digests a snapshot records, each unset or 64 lowercase hex characters.
fn check_digests(doc: &Map<String, Value>) -> Result<(), String> {
    for key in ["gatesDigest", "contractDigest", "itemsDigest"] {
        let value = doc.get(key);
        let unset = matches!(value, None | Some(Value::Null))
            || matches!(value, Some(Value::String(s)) if s.is_empty());
        if !unset && !hex_field(value, 64) {
            return fail(key, "must be 64 lowercase hex characters");
        }
    }
    Ok(())
}

fn check_budgets(doc: &Map<String, Value>) -> Result<(), String> {
    match doc.get("budgets") {
        None | Some(Value::Null) => {}
        Some(Value::Object(budgets)) => {
            for (name, value) in budgets {
                let usable = !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                if !usable {
                    return fail("budgets", &format!("has an unusable name: {name}"));
                }
                if !is_uint(value) {
                    return fail(&format!("budgets.{name}"), "must be a whole number");
                }
            }
        }
        Some(_) => return fail("budgets", "must be an object of whole numbers"),
    }
    Ok(())
}

fn check_receipts_and_catalogs(doc: &Map<String, Value>) -> Result<(), String> {
    let receipts = doc.get("receipts");
    for key in ["fileMap", "architecture", "commands", "ownPictures"] {
        if !optional_in(receipts, &format!("evidence.{key}"), |v| {
            text_in(Some(v), &["off", "on"])
        }) {
            return fail(&format!("receipts.evidence.{key}"), "must be off or on");
        }
    }
    if !optional_in(receipts, "evidence.default", Value::is_string) {
        return fail("receipts.evidence.default", "must be text");
    }
    if !optional_in(receipts, "evidence.check", |v| {
        text_in(Some(v), &["off", "report", "block"])
    }) {
        return fail("receipts.evidence.check", "must be off, report, or block");
    }
    if !optional_in(receipts, "evidence.review", |v| {
        text_in(Some(v), &["off", "on"])
    }) {
        return fail("receipts.evidence.review", "must be off or on");
    }
    let catalogs = doc.get("catalogs");
    for name in CATALOGS {
        if !optional_in(catalogs, &format!("{name}.paths"), Value::is_array) {
            return fail(
                &format!("catalogs.{name}.paths"),
                "must be a list of folders",
            );
        }
        if !optional_in(catalogs, &format!("{name}.template"), Value::is_string) {
            return fail(&format!("catalogs.{name}.template"), "must be text");
        }
    }
    if !optional_in(receipts, "evidence.unavailable", |v| {
        text_in(Some(v), &["", "hold", "park", "note"])
    }) {
        return fail(
            "receipts.evidence.unavailable",
            "must be hold, park, note, or empty",
        );
    }
    Ok(())
}

fn check_debt_and_allowances(doc: &Map<String, Value>) -> Result<(), String> {
    let mode = doc.get("completionMode");
    if !(matches!(mode, None | Some(Value::Null))
        || text_in(mode, &["clear-all", "no-regression-plus-selected-debt"]))
    {
        return fail(
            "completionMode",
            "must be clear-all or no-regression-plus-selected-debt",
        );
    }
    match doc.get("selectedDebt") {
        None | Some(Value::Null) => {}
        Some(Value::Array(debt)) => {
            for (i, one) in debt.iter().enumerate() {
                if !matches!(one, Value::String(s) if !s.is_empty()) {
                    return fail(&format!("selectedDebt[{i}]"), "must be a finding id");
                }
            }
        }
        Some(_) => return fail("selectedDebt", "must be an array of finding ids"),
    }
    match doc.get("allowances") {
        None | Some(Value::Null) => {}
        Some(Value::Array(allowances)) => {
            for (i, allowance) in allowances.iter().enumerate() {
                check_allowance(i, allowance)?;
            }
        }
        Some(_) => return fail("allowances", "must be an array of allowances"),
    }
    Ok(())
}

fn check_allowance(i: usize, allowance: &Value) -> Result<(), String> {
    let ap = format!("allowances[{i}]");
    let Value::Object(fields) = allowance else {
        return fail(&ap, "must be an object");
    };
    if let Some(key) = fields
        .keys()
        .find(|k| !["category", "scope", "provenance", "plan"].contains(&k.as_str()))
    {
        return fail(&ap, &format!("has an unknown field: {key}"));
    }
    let categories = [
        "sudo",
        "containers",
        "global-packages",
        "daemons",
        "external-services",
    ];
    if !text_in(fields.get("category"), &categories) {
        return fail(
            &format!("{ap}.category"),
            "must be sudo, containers, global-packages, daemons, or external-services",
        );
    }
    if !text_in(fields.get("scope"), &["category", "exact-plan"]) {
        return fail(&format!("{ap}.scope"), "must be category or exact-plan");
    }
    if !text_in(fields.get("provenance"), &["rules", "one-shift"]) {
        return fail(&format!("{ap}.provenance"), "must be rules or one-shift");
    }
    let plan = fields.get("plan");
    if text_in(fields.get("scope"), &["category"]) {
        if !matches!(plan, None | Some(Value::Null)) {
            return fail(
                &format!("{ap}.plan"),
                "belongs only to an exact-plan allowance",
            );
        }
        return Ok(());
    }
    let Some(Value::Object(plan)) = plan else {
        return fail(
            &format!("{ap}.plan"),
            "is required by an exact-plan allowance",
        );
    };
    check_plan(&ap, plan)
}

fn normalize_command(text: &str) -> String {
    text.split([' ', '\t', '\n', '\u{b}', '\u{c}', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn check_plan(ap: &str, plan: &Map<String, Value>) -> Result<(), String> {
    let pp = format!("{ap}.plan");
    let known = ["commands", "workTarget", "digest", "writeSurface", "expiry"];
    if let Some(key) = plan.keys().find(|k| !known.contains(&k.as_str())) {
        return fail(&pp, &format!("has an unknown field: {key}"));
    }
    if !matches!(plan.get("workTarget"), Some(Value::String(s)) if !s.is_empty()) {
        return fail(
            &format!("{pp}.workTarget"),
            "must be the resolved work target path",
        );
    }
    if !hex_field(plan.get("digest"), 64) {
        return fail(
            &format!("{pp}.digest"),
            "must be 64 lowercase hex characters",
        );
    }
    let expiry = plan.get("expiry");
    if !matches!(expiry, None | Some(Value::Null)) && !expiry.is_some_and(is_uint) {
        return fail(&format!("{pp}.expiry"), "must be a UNIX epoch or null");
    }
    match plan.get("writeSurface") {
        None | Some(Value::Null) => {}
        Some(Value::Array(paths)) if paths.iter().all(Value::is_string) => {}
        Some(_) => return fail(&format!("{pp}.writeSurface"), "must be an array of paths"),
    }
    let Some(Value::Array(commands)) = plan.get("commands") else {
        return fail(&format!("{pp}.commands"), "must be an array of commands");
    };
    if commands.is_empty() {
        return fail(&format!("{pp}.commands"), "must list at least one command");
    }
    let usable = commands
        .iter()
        .all(|c| matches!(c, Value::String(s) if !normalize_command(s).is_empty()));
    if !usable {
        return fail(
            &format!("{pp}.commands"),
            "must hold non-empty command strings",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"schemaVersion":1,"shiftId":"0123456789abcdef","createdAt":"2026-12-12T00:00:00Z","source":"composition","verificationLevel":"final","toolingPolicy":"existing-tools"}"#;

    fn reason(text: &str) -> String {
        match ShiftPolicy::read(Some(text)) {
            ShiftPolicy::Malformed(r) => r,
            other => panic!("expected a malformed snapshot, read {other:?}"),
        }
    }

    #[test]
    fn a_valid_snapshot_gives_its_shift_id() {
        assert_eq!(
            ShiftPolicy::read(Some(GOOD)).shift_id(),
            Some("0123456789abcdef")
        );
        assert_eq!(ShiftPolicy::read(None), ShiftPolicy::Absent);
    }

    #[test]
    fn the_first_problem_is_reported_as_the_owner_reads_it() {
        assert_eq!(reason("{"), "the document is not JSON");
        assert_eq!(reason("[]"), "the document is not a JSON object");
        assert_eq!(
            reason(&GOOD.replace("\"source\"", "\"odd\"")),
            "odd is not a shift-policy field"
        );
        assert_eq!(reason(r#"{"schemaVersion":1}"#), "shiftId is missing");
        assert_eq!(
            reason(&GOOD.replace("0123456789abcdef", "XYZ")),
            "shiftId must be 16 lowercase hex characters or a UUID"
        );
        let plan = GOOD.replace(
            '}',
            r#","allowances":[{"category":"sudo","scope":"exact-plan","provenance":"rules","plan":{"workTarget":"/w","digest":"x","commands":["a"]}}]}"#,
        );
        assert_eq!(
            reason(&plan),
            "allowances[0].plan.digest must be 64 lowercase hex characters"
        );
    }
}
