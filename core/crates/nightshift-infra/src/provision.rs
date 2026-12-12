//! A provisioning transaction left on disk: read, checked field by field, and diagnosed without
//! writing anything — whether the recorded baseline can still be restored from what is there.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::punch::digest_bytes;
use serde_json::Value;

use crate::site::Site;

const STAGES: [&str; 7] = [
    "authorize",
    "capture-baseline",
    "apply",
    "smoke",
    "record",
    "commit-tooling",
    "rollback",
];

/// The owner's own state files a transaction may never touch.
const OWNER_FILES: [&str; 7] = [
    "punch-list.md",
    "parking-lot.md",
    "drafting-table.md",
    "work-orders.md",
    "capability-policy.json",
    "shift-policy.json",
    "shift-defaults.json",
];

/// A string this engine wrote: one that needs no JSON escaping.
fn plain(v: &Value) -> Option<&str> {
    let s = v.as_str()?;
    let json = nightshift_domain::json::compact(v);
    (!json[1..json.len() - 1].contains(['\\', '"'])).then_some(s)
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A baseline key this engine is willing to touch: relative, no traversal, never the owner's.
fn rel_ok(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') {
        return false;
    }
    let framed = format!("/{rel}/");
    if framed.contains("/../") || framed.contains("/./") || framed.contains("//") {
        return false;
    }
    let base = rel.rsplit('/').next().unwrap_or(rel);
    !OWNER_FILES.contains(&base)
}

/// One baseline entry: the path, whether it existed, its digest, its stored blob, its inline copy.
struct Entry {
    rel: String,
    existed: bool,
    digest: String,
    blob: String,
    content: Option<String>,
}

/// A transaction that read and checked out.
pub struct Transaction {
    pub stage: String,
    pub capability: String,
    pub target: PathBuf,
    entries: Vec<Entry>,
}

/// Why a transaction does not read: the field it fails on.
pub type Malformed = String;

fn entry(rel: String, v: &Value) -> Result<Entry, Malformed> {
    let at = |field: &str| {
        if field.is_empty() {
            format!("baseline[\"{rel}\"]")
        } else {
            format!("baseline[\"{rel}\"].{field}")
        }
    };
    if !v.is_object() || !rel_ok(&rel) {
        return Err(at(""));
    }
    let existed = v
        .get("existed")
        .and_then(Value::as_bool)
        .ok_or_else(|| at("existed"))?;
    let digest = if existed {
        plain(v.get("digest").unwrap_or(&Value::Null))
            .filter(|d| !d.is_empty())
            .ok_or_else(|| at("digest"))?
            .to_owned()
    } else {
        String::new()
    };
    let blob = match v.get("blob").unwrap_or(&Value::Null) {
        Value::Null => String::new(),
        b => plain(b)
            .filter(|b| hex64(b))
            .ok_or_else(|| at("blob"))?
            .to_owned(),
    };
    let content = v
        .get("content")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .map(str::to_owned);
    Ok(Entry {
        rel,
        existed,
        digest,
        blob,
        content,
    })
}

fn entries(baseline: &Value) -> Result<Vec<Entry>, Malformed> {
    let Some(map) = baseline.as_object() else {
        return if baseline.is_null() {
            Ok(Vec::new())
        } else {
            Err("baseline".into())
        };
    };
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let rel = plain(&Value::String(key.clone()))
                .ok_or("baseline")?
                .to_owned();
            entry(rel, &map[key])
        })
        .collect()
}

/// Read the transaction text. `workspace_target` is the work target a transaction that names
/// none applies to.
///
/// # Errors
/// The field the transaction is malformed in.
pub fn read(text: &str, workspace_target: &Path) -> Result<Transaction, Malformed> {
    let doc: Value = serde_json::from_str(text).map_err(|_| "document".to_owned())?;
    if !doc.is_object() {
        return Err("document".into());
    }
    let field = |k: &str| doc.get(k).unwrap_or(&Value::Null);
    let stage = plain(field("stage"))
        .filter(|s| STAGES.contains(s))
        .ok_or("stage")?
        .to_owned();
    let capability = plain(field("capabilityId"))
        .filter(|c| !c.is_empty())
        .ok_or("capabilityId")?
        .to_owned();
    if !matches!(field("failed"), Value::Null | Value::Bool(_)) {
        return Err("failed".into());
    }
    let target = match field("workTarget") {
        Value::Null => workspace_target.to_path_buf(),
        t => PathBuf::from(
            plain(t)
                .filter(|t| t.starts_with('/'))
                .ok_or("workTarget")?,
        ),
    };
    let target = fs::canonicalize(&target)
        .ok()
        .filter(|t| t.is_dir())
        .ok_or("workTarget")?;
    match field("touched") {
        Value::Null => {}
        Value::Array(a) if a.iter().all(|t| plain(t).is_some()) => {}
        _ => return Err("touched".into()),
    }
    let entries = entries(field("baseline"))?;
    Ok(Transaction {
        stage,
        capability,
        target,
        entries,
    })
}

impl Transaction {
    /// Whether every recorded path can still be put back from the stored bytes.
    #[must_use]
    pub fn provable(&self, store: &Path) -> bool {
        self.entries.iter().all(|e| {
            let abs = self.target.join(&e.rel);
            let a_folder = fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_dir());
            if !e.existed {
                return !a_folder;
            }
            if a_folder {
                return false;
            }
            let bytes = if !e.blob.is_empty() && store.join(&e.blob).is_file() {
                fs::read(store.join(&e.blob)).ok()
            } else {
                e.content
                    .as_deref()
                    .and_then(nightshift_domain::base64::decode)
            };
            bytes.is_some_and(|b| digest_bytes(&b) == e.digest)
        })
    }
}

/// The diagnosis line for a transaction on disk; `None` when there is none.
#[must_use]
pub fn diagnose(site: &Site) -> Option<String> {
    let tx = site.path("provision-transaction")?;
    let malformed =
        |field: &str| format!("malformed\tprovision-transaction.json is malformed ({field})");
    if fs::symlink_metadata(&tx).is_ok_and(|m| m.file_type().is_symlink()) {
        return Some(malformed("document"));
    }
    if !tx.is_file() {
        return None;
    }
    let target =
        crate::work_target::work_target(site).unwrap_or_else(|_| site.workspace().to_path_buf());
    let text = fs::read_to_string(&tx).unwrap_or_default();
    match read(&text, &target) {
        Err(field) => Some(malformed(&field)),
        Ok(t) => {
            let store = site.path("provision-baseline").unwrap_or_default();
            let state = if t.provable(&store) {
                "provable"
            } else {
                "unprovable"
            };
            Some(format!(
                "{state}\tprovision transaction stage={} capability={} baseline={state}",
                t.stage, t.capability
            ))
        }
    }
}
