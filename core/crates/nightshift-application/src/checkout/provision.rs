//! A provisioning transaction left on disk: read, checked field by field, and diagnosed without
//! writing anything — whether the recorded baseline can still be restored from what is there.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::Run as _;
use std::path::{Path, PathBuf};

use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::own_parts::GATES_FILE;
use serde_json::Value;

use crate::project::site::Site;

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
const OWNER_FILES: [&str; 9] = [
    CONTRACT_FILE,
    GATES_FILE,
    ONE_FILE_LIST,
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

/// A path that is [`plain`], or on Windows one whose only escapes are the backslashes between
/// its parts.
fn plain_path(v: &Value) -> Option<&str> {
    plain(v).or_else(|| {
        let s = v.as_str()?;
        let json = nightshift_domain::json::compact(v);
        let unescaped = json[1..json.len() - 1].replace("\\\\", "");
        (cfg!(windows) && !unescaped.contains(['\\', '"'])).then_some(s)
    })
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A baseline key this engine is willing to touch: relative, no traversal, never the owner's.
fn rel_ok(rel: &str) -> bool {
    if rel.is_empty() || nightshift_domain::path_text::is_absolute(rel) {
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
    /// The paths the install reported touching.
    touched: Vec<String>,
    /// Whether the install recorded that it failed.
    failed: bool,
    /// The recipe the transaction names, as written.
    recipe: Value,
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
    let failed = match field("failed") {
        Value::Null | Value::Bool(false) => false,
        Value::Bool(true) => true,
        _ => return Err("failed".into()),
    };
    let target = match field("workTarget") {
        Value::Null => workspace_target.to_path_buf(),
        t => PathBuf::from(
            plain_path(t)
                .filter(|t| nightshift_domain::path_text::is_absolute(t))
                .ok_or("workTarget")?,
        ),
    };
    let target = crate::system::fs::resolved(&target)
        .ok()
        .filter(|t| t.holds_folder())
        .ok_or("workTarget")?;
    let touched = match field("touched") {
        Value::Null => Vec::new(),
        Value::Array(a) if a.iter().all(|t| plain(t).is_some()) => a
            .iter()
            .filter_map(|t| plain(t).map(str::to_owned))
            .collect(),
        _ => return Err("touched".into()),
    };
    let entries = entries(field("baseline"))?;
    Ok(Transaction {
        stage,
        capability,
        target,
        entries,
        touched,
        failed,
        recipe: field("recipePath").clone(),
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
            let bytes = if !e.blob.is_empty() && store.join(&e.blob).holds_file() {
                fs::read(store.join(&e.blob)).ok()
            } else {
                e.content
                    .as_deref()
                    .and_then(nightshift_domain::base64::decode)
            };
            bytes.is_some_and(|b| nightshift_domain::digest::sha256_hex(&b) == e.digest)
        })
    }
}

/// The stage of the record `ns provision baseline` writes: the files an install may change are kept.
const BASELINE_STAGE: &str = "baseline";

/// What stands for the tool in what is said of such a record, which names none.
const UNNAMED: &str = "unnamed";

/// A file an install may change, as `ns provision baseline` found it.
pub struct Surface {
    /// Where it is in the work target.
    pub rel: String,
    /// The digest its bytes are kept under; `None` when it was not there.
    pub digest: Option<String>,
}

/// The files the list at `manifest` names, one a line: the path, `1` when it was there, and the
/// digest of its bytes.
#[must_use]
pub fn surfaces(manifest: &Path) -> Vec<Surface> {
    fs::read_to_string(manifest)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let rel = fields.next().filter(|rel| !rel.is_empty())?.to_owned();
            let existed = fields.next() == Some("1");
            let digest = existed.then(|| fields.next().unwrap_or_default().to_owned());
            Some(Surface { rel, digest })
        })
        .collect()
}

impl Surface {
    /// Whether the file can still be put back as it was, from the bytes kept in `store`.
    fn provable(&self, target: &Path, store: &Path) -> bool {
        let kept = self.digest.as_ref().is_none_or(|digest| {
            fs::read(store.join(digest))
                .is_ok_and(|bytes| nightshift_domain::digest::sha256_hex(&bytes) == *digest)
        });
        kept && !crate::project::state_dir::is_plain_folder(&target.join(&self.rel))
    }
}

/// What an install record on disk says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnosis {
    /// It does not read; the field that does not.
    Malformed(String),
    /// It reads, at `stage` for `capability`, and its baseline proves the files it changed or not.
    Read {
        stage: String,
        capability: String,
        provable: bool,
    },
}

impl Diagnosis {
    /// The diagnosis line: its kind, a tab, and the sentence.
    #[must_use]
    pub fn line(&self) -> String {
        match self {
            Self::Malformed(field) => {
                format!("malformed\tprovision-transaction.json is malformed ({field})")
            }
            Self::Read {
                stage,
                capability,
                provable,
            } => {
                let state = if *provable { "provable" } else { "unprovable" };
                format!("{state}\tprovision transaction stage={stage} capability={capability} baseline={state}")
            }
        }
    }
}

/// Whether an install was begun for the site's shift and is not settled.
#[must_use]
pub fn is_open(site: &Site) -> bool {
    site.path("provision-transaction")
        .is_some_and(|tx| tx.is_there())
}

/// What the install record on disk says; `None` when there is none.
#[must_use]
pub fn diagnosis(site: &Site) -> Option<Diagnosis> {
    let tx = site.path("provision-transaction")?;
    if tx.is_link() {
        return Some(Diagnosis::Malformed("document".to_owned()));
    }
    if !tx.holds_file() {
        return None;
    }
    let target = crate::checkout::work_target::work_target(site)
        .unwrap_or_else(|_| site.workspace().to_path_buf());
    let store = site.path("provision-baseline").unwrap_or_default();
    if let Some(manifest) = site.path("provision-surface").filter(|m| m.holds_file()) {
        return Some(Diagnosis::Read {
            stage: BASELINE_STAGE.to_owned(),
            capability: UNNAMED.to_owned(),
            provable: surfaces(&manifest)
                .iter()
                .all(|file| file.provable(&target, &store)),
        });
    }
    let text = fs::read_to_string(&tx).unwrap_or_default();
    Some(match read(&text, &target) {
        Err(field) => Diagnosis::Malformed(field),
        Ok(t) => Diagnosis::Read {
            provable: t.provable(&store),
            stage: t.stage.clone(),
            capability: t.capability.clone(),
        },
    })
}

/// The diagnosis line for a transaction on disk; `None` when there is none.
#[must_use]
pub fn diagnose(site: &Site) -> Option<String> {
    diagnosis(site).map(|d| d.line())
}

/// How a settled transaction ended, as the one line of JSON every host prints, and its exit status.
pub struct Settled {
    pub line: String,
    pub code: u8,
}

fn settled(line: String, code: u8) -> Settled {
    Settled { line, code }
}

/// Remove the blob store and the transaction, or the reply that says why they are still there.
fn clear(tx: &Path, store: &Path) -> Result<(), Settled> {
    crate::system::write::drop_path(store)
        .and_then(|()| crate::system::write::drop_path(tx))
        .map_err(|e| {
            let line = format!("provision-recover: cannot clear the transaction: {e}\n");
            settled(line, 1)
        })
}

/// The reply for a transaction that does not read, naming the field.
#[must_use]
pub fn malformed_reply(field: &str) -> Settled {
    let doc = serde_json::json!({
        "detail": format!("malformed transaction: {field}"),
        "malformed": true,
        "ok": false,
        "recovered": false,
    });
    settled(format!("{}\n", nightshift_domain::json::pretty(&doc)), 2)
}

fn unproven(detail: &str) -> Settled {
    settled(
        format!("{{\"detail\":\"{detail}\",\"ok\":false,\"proven\":false,\"rolledBack\":false}}\n"),
        3,
    )
}

impl Transaction {
    fn touched_json(&self) -> String {
        let items: Vec<String> = self.touched.iter().map(|t| format!("\"{t}\"")).collect();
        format!("[{}]", items.join(","))
    }

    /// The baseline bytes of one entry: its stored blob, else its inline copy.
    fn baseline_bytes(e: &Entry, store: &Path) -> Option<Vec<u8>> {
        if !e.blob.is_empty() && store.join(&e.blob).holds_file() {
            return fs::read(store.join(&e.blob)).ok();
        }
        e.content
            .as_deref()
            .and_then(nightshift_domain::base64::decode)
            .filter(|b| !b.is_empty())
    }

    /// Put one existing path back by rename, so a link the install left cannot redirect the
    /// write. Neither source surviving leaves the file for the owner and the proof to report.
    fn restore(&self, e: &Entry, store: &Path) {
        let abs = self.target.join(&e.rel);
        if crate::project::state_dir::is_plain_folder(&abs) {
            return;
        }
        if let Some(parent) = abs.parent() {
            if !parent.holds_folder() && fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        let Some(bytes) = Self::baseline_bytes(e, store) else {
            return;
        };
        let tmp = abs.with_file_name(format!(
            "{}.ns-restore.{}",
            abs.file_name().unwrap_or_default().to_string_lossy(),
            crate::system::env::process_id()
        ));
        if fs::write(&tmp, bytes).is_err() {
            crate::system::write::drop_path(&tmp).ok();
            return;
        }
        if abs.is_link() {
            crate::system::write::drop_path(&abs).ok();
        }
        if fs::rename(&tmp, &abs).is_err() {
            crate::system::write::drop_path(&tmp).ok();
        }
    }

    /// Remove a path the install created, then the empty folders above it, never the target.
    fn remove(&self, rel: &str) {
        let abs = self.target.join(rel);
        if abs.is_link() || abs.holds_file() {
            crate::system::write::drop_path(&abs).ok();
        }
        let mut parent = abs.parent().map(Path::to_path_buf);
        while let Some(dir) = parent {
            if dir == self.target || !dir.starts_with(&self.target) || fs::remove_dir(&dir).is_err()
            {
                break;
            }
            parent = dir.parent().map(Path::to_path_buf);
        }
    }

    /// The first entry, in sorted order, that does not match its baseline.
    fn proof_failure(&self) -> Option<String> {
        self.entries.iter().find_map(|e| {
            let abs = self.target.join(&e.rel);
            if e.existed {
                if crate::project::state_dir::is_plain_folder(&abs) {
                    return Some(format!("a directory blocks the baseline path: {}", e.rel));
                }
                if !abs.holds_file() {
                    return Some(format!("baseline file missing after restore: {}", e.rel));
                }
                let got =
                    fs::read(&abs).map_or_default(|b| nightshift_domain::digest::sha256_hex(&b));
                (got != e.digest)
                    .then(|| format!("restored bytes do not match baseline digest: {}", e.rel))
            } else {
                abs.is_named()
                    .then(|| format!("created path still present: {}", e.rel))
            }
        })
    }

    /// Return every recorded path to its baseline and prove it; only a proven restore clears the
    /// blob store and the transaction.
    #[must_use]
    pub fn rollback(&self, tx: &Path, store: &Path) -> Settled {
        for e in &self.entries {
            if e.existed {
                self.restore(e, store);
            } else {
                self.remove(&e.rel);
            }
        }
        if let Some(detail) = self.proof_failure() {
            return unproven(&detail);
        }
        if let Err(left) = clear(tx, store) {
            return left;
        }
        settled(
            format!(
                "{{\"capabilityId\":\"{}\",\"ok\":true,\"proven\":true,\"rolledBack\":true,\"touched\":{}}}\n",
                self.capability,
                self.touched_json()
            ),
            0,
        )
    }

    /// The recipe's allowed files, when it still names this capability.
    fn recipe_allowed(&self) -> Option<(PathBuf, Value, Vec<String>)> {
        let path = PathBuf::from(plain_path(&self.recipe)?);
        if !path.is_absolute() || !path.holds_file() {
            return None;
        }
        let doc: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
        if plain(doc.get("capabilityId")?)? != self.capability {
            return None;
        }
        let allowed: Vec<String> = doc
            .get("allowedFiles")?
            .as_array()?
            .iter()
            .map(|a| plain(a).map(|p| p.strip_prefix("./").unwrap_or(p).to_owned()))
            .collect::<Option<_>>()?;
        (!allowed.is_empty()).then_some((path, doc, allowed))
    }

    /// Commit the touched paths the recipe allows; the commit, empty when there was nothing to.
    fn commit_tooling(&self, allowed: &[String]) -> Option<String> {
        let git = |args: &[&str]| {
            crate::checkout::git::command(&self.target, args)
                .stderr(crate::system::process::Stdio::null())
                .output()
        };
        let inside = git(&["rev-parse", "--is-inside-work-tree"])
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "true");
        if !inside {
            return Some(String::new());
        }
        let paths: Vec<&str> = self
            .touched
            .iter()
            .filter(|rel| {
                allowed.iter().any(|a| {
                    let a = a.strip_suffix('/').unwrap_or(a);
                    *rel == a || rel.starts_with(&format!("{a}/"))
                })
            })
            .map(String::as_str)
            .collect();
        if paths.is_empty() {
            return Some(String::new());
        }
        for p in &paths {
            if let Err(e) = git(&["add", "--", p]) {
                eprintln!("provision-recover: {p} was not staged: {e}");
            }
        }
        let message = format!("chore(tooling): {}", self.capability);
        let mut commit = vec!["commit", "-m", &message, "--"];
        commit.extend(paths.iter().copied());
        if git(&commit).is_ok_and(|o| o.status.success()) {
            return git(&["rev-parse", "HEAD"])
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
        }
        let mut status = vec!["status", "--porcelain", "--"];
        status.extend(paths.iter().copied());
        git(&status)
            .is_ok_and(|o| o.stdout.is_empty())
            .then(String::new)
    }

    /// Finish a transaction that reached record or commit-tooling: the inventory row and the
    /// tooling commit. Anything the late stages cannot do rolls the transaction back.
    #[must_use]
    pub fn finish(&self, tx: &Path, store: &Path, inventory: &Path) -> Settled {
        let Some((_, recipe, allowed)) = self.recipe_allowed() else {
            return self.rollback(tx, store);
        };
        if self.stage == "record"
            && (write_inventory(inventory, &recipe, &self.capability, "").is_err()
                || advance_stage(tx).is_err())
        {
            return self.rollback(tx, store);
        }
        let Some(setup) = self.commit_tooling(&allowed) else {
            return self.rollback(tx, store);
        };
        if !setup.is_empty()
            && write_inventory(inventory, &recipe, &self.capability, &setup).is_err()
        {
            return self.rollback(tx, store);
        }
        if let Err(left) = clear(tx, store) {
            return left;
        }
        settled(
            format!(
                "{{\"capabilityId\":\"{}\",\"finished\":true,\"ok\":true,\"recovered\":true,\"setupCommit\":\"{setup}\",\"touched\":{}}}\n",
                self.capability,
                self.touched_json()
            ),
            0,
        )
    }

    /// Settle the transaction: finish one that reached its late stages without failing, roll
    /// back everything else.
    #[must_use]
    pub fn settle(&self, tx: &Path, store: &Path, inventory: &Path, rollback: bool) -> Settled {
        if !rollback && !self.failed && matches!(self.stage.as_str(), "record" | "commit-tooling") {
            return self.finish(tx, store, inventory);
        }
        self.rollback(tx, store)
    }
}

/// Rewrite a JSON file as `jq -aS --indent 2` writes it, through a sibling.
fn write_json(path: &Path, doc: &Value) -> std::io::Result<()> {
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    fs::write(
        &tmp,
        format!("{}\n", nightshift_domain::json::pretty_ascii(doc)),
    )?;
    fs::rename(&tmp, path).inspect_err(|_| {
        crate::system::write::drop_path(&tmp).ok();
    })
}

/// The tooling cache with this capability's row in place of any earlier one.
fn write_inventory(
    path: &Path,
    recipe: &Value,
    capability: &str,
    setup: &str,
) -> std::io::Result<()> {
    let base = if crate::project::state_dir::is_plain_file(path) {
        fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| serde_json::json!({"items": []}))
    } else {
        serde_json::json!({"schemaVersion": 1, "source": "default", "items": [], "updatedAt": null, "tickProof": false})
    };
    let text_of = |v: Option<&Value>| match v {
        None | Some(Value::Null | Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let command = match recipe.get("smoke") {
        Some(smoke @ Value::Object(_)) => {
            let pick = |k: &str| {
                smoke
                    .get(k)
                    .filter(|v| !text_of(Some(v)).is_empty())
                    .cloned()
            };
            pick("command")
                .or_else(|| pick("cmd"))
                .unwrap_or_else(|| Value::String(String::new()))
        }
        Some(s @ Value::String(_)) => s.clone(),
        _ => Value::String(String::new()),
    };
    let now = crate::system::clock::utc_moment();
    let item = serde_json::json!({
        "capability": capability,
        "command": command,
        "source": "recipe",
        "verifiedAt": now,
        "configFiles": recipe.get("allowedFiles").filter(|a| a.is_array()).cloned().unwrap_or_else(|| serde_json::json!([])),
        "recipeVersion": recipe.get("recipeVersion").cloned().unwrap_or(Value::Null),
        "setupCommit": setup,
    });
    let mut doc = base;
    let items: Vec<Value> = doc
        .get("items")
        .and_then(Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .filter(|i| {
                    i.is_object() && i.get("capability").and_then(Value::as_str) != Some(capability)
                })
                .cloned()
                .collect()
        });
    let map = doc
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("the cache is not an object"))?;
    let mut items = items;
    items.push(item);
    map.insert("items".into(), Value::Array(items));
    map.insert("schemaVersion".into(), Value::from(1));
    map.insert("updatedAt".into(), Value::String(now));
    map.insert("tickProof".into(), Value::Bool(false));
    write_json(path, &doc)
}

/// Move a transaction from record to commit-tooling.
fn advance_stage(tx: &Path) -> std::io::Result<()> {
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(tx)?)
        .map_err(|e| std::io::Error::other(format!("{} is not JSON: {e}", tx.display())))?;
    let map = doc
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("the transaction is not an object"))?;
    map.insert("stage".into(), Value::String("commit-tooling".into()));
    map.insert(
        "updatedAt".into(),
        Value::String(crate::system::clock::utc_moment()),
    );
    write_json(tx, &doc)
}
