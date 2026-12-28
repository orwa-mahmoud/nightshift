//! The evidence comparison read from the workspace: the live findings ledger, and the completion
//! mode and selected debt of tonight's shift policy.

use crate::rules::policy_view::shift_policy;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use nightshift_domain::evidence_compare::{compare, Comparison, Record, Refusal, SELECTED_DEBT};
use nightshift_domain::json::compact;
use nightshift_domain::policy::ShiftPolicy;
use serde_json::Value;

use crate::project::site::Site;

/// The findings ledger file.
#[must_use]
pub fn ledger_path(site: &Site) -> Option<PathBuf> {
    site.path("evidence")
        .map(|d| d.join(nightshift_domain::layout::FINDINGS_FILE))
}

/// Tonight's completion mode: `no-regression-plus-selected-debt` when the policy says so, else
/// `clear-all`.
#[must_use]
pub fn completion_mode(site: &Site) -> String {
    match shift_policy(site) {
        ShiftPolicy::Ok(s)
            if s.document.get("completionMode").and_then(Value::as_str) == Some(SELECTED_DEBT) =>
        {
            SELECTED_DEBT.to_owned()
        }
        _ => "clear-all".to_owned(),
    }
}

/// The finding ids the owner accepted as tonight's debt, each as compact JSON.
#[must_use]
pub fn selected_debt(site: &Site) -> Vec<String> {
    match shift_policy(site) {
        ShiftPolicy::Ok(s) => s
            .document
            .get("selectedDebt")
            .and_then(Value::as_array)
            .map_or_default(|a| a.iter().filter(|v| v.is_string()).map(compact).collect()),
        _ => Vec::new(),
    }
}

const BLANK: &[char] = &[' ', '\t', '\n', '\r', '\u{b}', '\u{c}'];

/// The ledger's records, one per non-blank line.
///
/// # Errors
/// The ledger cannot be read (2), or a line is not JSON (1).
pub fn records(text: &str) -> Result<Vec<Record>, Refusal> {
    let mut out = Vec::new();
    for (n, line) in text.split_terminator('\n').enumerate() {
        let line = line.trim_matches(BLANK);
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return Err((1, format!("malformed JSON on line {}", n + 1)));
        };
        out.push(Record::read(n + 1, &value));
    }
    Ok(out)
}

/// Score the baseline `id` against the workspace's ledger.
///
/// # Errors
/// No ledger, a line that is not JSON, or what the comparison refuses.
pub fn run(site: &Site, id: &str) -> Result<Comparison, Refusal> {
    let path = ledger_path(site).unwrap_or_default();
    if !path.holds_file() {
        return Err((2, format!("no ledger at {}", path.display())));
    }
    let text = fs::read_to_string(&path).map_err(|_| (2, "cannot read the ledger".to_owned()))?;
    compare(
        &records(&text)?,
        id,
        &completion_mode(site),
        &selected_debt(site),
    )
}
