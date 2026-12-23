//! `ns evidence --project DIR init|validate|append|disposition|render|export-tsv|migrate`: the
//! versioned findings ledger, one JSON record per line. Exit 0 ok, 1 usage, 2 contract failure.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::evidence_ledger::{self as ledger, Schema};
use nightshift_domain::fits::LEDGER_FINDING;
use nightshift_domain::json::canonical;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::no_records;
use serde_json::Value;

/// How long the ledger lock is waited for: fifty tries, ten seconds.
const LOCK_TRIES: u32 = 50;
const VERBS: &str = "{init|validate|append|disposition|render|export-tsv|migrate}";

/// A failure: its exit status and what to say.
struct Die(u8, String);

fn die(code: u8, message: impl Into<String>) -> Die {
    Die(code, message.into())
}

fn usage() -> Die {
    Die(1, format!("usage: ns evidence --project DIR {VERBS} ..."))
}

enum Cmd {
    Init,
    Validate,
    Append {
        record: String,
        raw: String,
    },
    Disposition {
        id: String,
        disposition: String,
        ladder: String,
    },
    Render,
    Export,
    Migrate,
}

fn parse(args: &[String]) -> Result<(String, Cmd), Die> {
    let mut i = 0;
    let mut project = String::new();
    while args.get(i).map(String::as_str) == Some("--project") {
        project = args.get(i + 1).cloned().ok_or_else(usage)?;
        i += 2;
    }
    if project.is_empty() {
        return Err(usage());
    }
    let rest = &args[i.min(args.len())..];
    let (verb, rest) = rest.split_first().ok_or_else(usage)?;
    let cmd = match verb.as_str() {
        "init" => Cmd::Init,
        "validate" => Cmd::Validate,
        "render" => Cmd::Render,
        "export-tsv" => Cmd::Export,
        "migrate" => Cmd::Migrate,
        "append" => {
            let (mut record, mut raw) = (String::new(), String::new());
            let mut j = 0;
            while j < rest.len() {
                let value = rest.get(j + 1).cloned().ok_or_else(usage)?;
                match rest[j].as_str() {
                    "--record" => record = value,
                    "--raw" => raw = value,
                    _ => return Err(usage()),
                }
                j += 2;
            }
            if record.is_empty() {
                return Err(usage());
            }
            Cmd::Append { record, raw }
        }
        "disposition" => {
            let [id, disposition, more @ ..] = rest else {
                return Err(usage());
            };
            Cmd::Disposition {
                id: id.clone(),
                disposition: disposition.clone(),
                ladder: more.first().cloned().unwrap_or_default(),
            }
        }
        _ => return Err(usage()),
    };
    Ok((project, cmd))
}

/// `PATH` made absolute from the working folder and normalised, as `os.path.abspath` does.
fn abspath(p: &str) -> PathBuf {
    let joined = if nightshift_domain::path_text::is_absolute(p) {
        p.to_owned()
    } else {
        let cwd = std::env::current_dir()
            .and_then(nightshift_infra::paths::resolved)
            .unwrap_or_default();
        format!("{}/{p}", cwd.display().to_string().trim_end_matches('/'))
    };
    PathBuf::from(nightshift_domain::archive::normalize_path(&joined))
}

/// The ledger's files for one workspace.
struct Ledger {
    ns: PathBuf,
    rel: String,
    dir: PathBuf,
    jsonl: PathBuf,
    md: PathBuf,
    raw: PathBuf,
    version: PathBuf,
}

/// `ns evidence ...`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|(project, cmd)| act(&project, &cmd)) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(Die(code, message)) => {
            if message.starts_with("usage:") {
                eprintln!("{message}");
            } else if !message.is_empty() {
                eprintln!("evidence: {message}");
            }
            code
        }
    }
}

fn open(project_arg: &str, cmd: &Cmd) -> Result<Ledger, Die> {
    let project = abspath(project_arg);
    let site = Site::open(&project, super::named_shift())
        .map_err(|e| die(2, format!("the layout table cannot be read: {e}")))?;
    let rel = site
        .layout()
        .relative("evidence", "")
        .unwrap_or_else(|| "evidence".into());
    let ns = site.state().root().to_path_buf();
    let dir = site.path("evidence").unwrap_or_else(|| ns.join(&rel));
    let l = Ledger {
        jsonl: dir.join(nightshift_domain::layout::FINDINGS_FILE),
        md: dir.join("findings.md"),
        raw: dir.join("raw"),
        version: dir.join("schema-version"),
        ns,
        rel,
        dir,
    };
    if !l.ns.is_dir() {
        return Err(die(1, no_records(Path::new(project_arg))));
    }
    let kind = nightshift_infra::state_dir::kind(&project);
    if matches!(kind, StateKind::Malformed | StateKind::Future) {
        return Err(die(2, refuse_message(kind)));
    }
    if l.rel.starts_with(&format!(
        "{}/{}/",
        nightshift_domain::layout::SHIFTS_FOLDER,
        nightshift_domain::layout::UNNAMED_SHIFT
    )) {
        let runs: String = site
            .planned_shifts()
            .iter()
            .fold(String::new(), |s, r| s + r + " ");
        return Err(die(1, format!("the ledger belongs to one shift and none is named - set NIGHTSHIFT_SHIFT to one of: {runs}")));
    }
    let present = l.jsonl.exists() || l.jsonl.is_symlink();
    if present && (!l.jsonl.is_file() || l.jsonl.is_symlink()) {
        return Err(die(
            2,
            format!("{} is not a regular file", l.jsonl.display()),
        ));
    }
    if !matches!(cmd, Cmd::Migrate) && l.version.is_file() {
        let v = strip(&fs::read_to_string(&l.version).unwrap_or_default()).to_owned();
        if !matches!(v.as_str(), "" | "0" | "1") {
            return Err(die(
                2,
                format!("unsupported evidence schema-version {v}; this plugin reads version 1"),
            ));
        }
    }
    Ok(l)
}

/// The text with ASCII whitespace trimmed, as Python's `str.strip()` does.
fn strip(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}'])
}

fn act(project_arg: &str, cmd: &Cmd) -> Result<String, Die> {
    let l = open(project_arg, cmd)?;
    let _held = if matches!(cmd, Cmd::Validate | Cmd::Export) {
        None
    } else {
        let lock = PathBuf::from(format!("{}.lock", l.jsonl.display()));
        Some(PidLock::acquire(&lock, LOCK_TRIES).ok_or_else(|| {
            die(
                2,
                format!(
                    "the ledger {} stayed locked by another writer for ten seconds",
                    l.jsonl.display()
                ),
            )
        })?)
    };
    match cmd {
        Cmd::Init => init(&l).map(|()| format!("{}\n", l.jsonl.display())),
        Cmd::Validate => validate(&l),
        Cmd::Append { record, raw } => append(&l, record, raw),
        Cmd::Disposition {
            id,
            disposition,
            ladder,
        } => disposition_of(&l, id, disposition, ladder),
        Cmd::Render => {
            let md = ledger::render(&read(&l)?);
            fs::create_dir_all(&l.dir)
                .and_then(|()| nightshift_infra::write::replace(&l.md, &md))
                .map_err(|_| die(2, format!("cannot write {}", l.md.display())))?;
            Ok(md)
        }
        Cmd::Export => Ok(ledger::export_tsv(&read(&l)?)),
        Cmd::Migrate => migrate(&l),
    }
}

fn init(l: &Ledger) -> Result<(), Die> {
    let made = fs::create_dir_all(&l.raw).is_ok()
        && (l.jsonl.is_file() || fs::write(&l.jsonl, "").is_ok())
        && (l.version.is_file() || fs::write(&l.version, "1\n").is_ok());
    if made && l.raw.is_dir() && l.jsonl.is_file() && l.version.is_file() {
        Ok(())
    } else {
        Err(die(
            2,
            format!("cannot create the ledger at {}", l.dir.display()),
        ))
    }
}

fn schema() -> Result<Schema, Die> {
    let root = nightshift_infra::plugin::root().unwrap_or_default();
    let path = root.join("config/schemas/v1/finding.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|t| Schema::parse(&t))
        .ok_or_else(|| {
            die(
                2,
                format!("cannot read the finding schema at {}", path.display()),
            )
        })
}

/// Every record of the ledger, canonical; a line that is not JSON fails with its number.
fn read(l: &Ledger) -> Result<Vec<Value>, Die> {
    if !l.jsonl.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&l.jsonl)
        .map_err(|_| die(2, format!("cannot read the ledger {}", l.jsonl.display())))?;
    let mut records = Vec::new();
    for (n, line) in text.split_terminator('\n').enumerate() {
        let line = strip(line);
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|_| die(1, format!("malformed JSON on line {}", n + 1)))?;
        records.push(value);
    }
    Ok(records)
}

fn write_ledger(l: &Ledger, records: &[Value]) -> Result<(), Die> {
    let text: String = records.iter().map(|r| canonical(r) + "\n").collect();
    nightshift_infra::write::replace(&l.jsonl, &text)
        .map_err(|_| die(2, format!("cannot write the ledger {}", l.jsonl.display())))
}

fn validate(l: &Ledger) -> Result<String, Die> {
    if !l.jsonl.is_file() {
        return Ok("evidence: no ledger (valid empty workspace)\n".into());
    }
    let schema = schema()?;
    let records = read(l)?;
    let mut failed = false;
    for (i, rec) in records.iter().enumerate() {
        let errors = ledger::validate(rec, ledger::previous_ladder(&records, i).as_ref(), &schema);
        let label = ledger::label(rec);
        for e in &errors {
            eprintln!("evidence: {label}: {e}");
        }
        failed |= !errors.is_empty();
    }
    if failed {
        // Each failure was named on its own line above.
        return Err(Die(2, String::new()));
    }
    Ok(String::new())
}

fn now() -> String {
    std::env::var("NIGHTSHIFT_EVIDENCE_NOW")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(nightshift_infra::clock::utc_moment)
}

fn append(l: &Ledger, record: &str, raw: &str) -> Result<String, Die> {
    init(l)?;
    let schema = schema()?;
    let value: Value =
        serde_json::from_str(record).map_err(|_| die(1, "--record is not one JSON value"))?;
    let Value::Object(map) = value else {
        return Err(die(1, "record is not an object"));
    };
    let mut rec = Value::Object(ledger::with_defaults(&map, &now()));
    let mut records = read(l)?;
    records.push(rec.clone());
    let errors = ledger::validate(
        &rec,
        ledger::previous_ladder(&records, records.len() - 1).as_ref(),
        &schema,
    );
    if !errors.is_empty() {
        for e in &errors {
            eprintln!("evidence: {e}");
        }
        return Err(Die(2, String::new()));
    }
    if !raw.is_empty() {
        let Some(id) = rec["id"].as_str().map(str::to_owned) else {
            return Err(die(1, "raw output needs a string id"));
        };
        let (rel, abs) = raw_path(l, &id).ok_or_else(|| die(2, "invalid id"))?;
        let text = if raw.ends_with('\n') {
            raw.to_owned()
        } else {
            format!("{raw}\n")
        };
        nightshift_infra::write::replace(&abs, &text)
            .map_err(|_| die(2, format!("cannot write {}", abs.display())))?;
        rec["rawPath"] = Value::from(rel);
        rec["rawDigest"] = Value::from(nightshift_domain::punch::digest_bytes(text.as_bytes()));
        *records.last_mut().expect("the new record is there") = rec.clone();
    }
    write_ledger(l, &records)?;
    Ok(format!("{}\n", ledger::pystr(&rec["id"])))
}

/// Where a finding's raw output goes: its path from the state folder, and that file, refused for
/// an id that is not one or a folder that leads out of the state folder.
fn raw_path(l: &Ledger, id: &str) -> Option<(String, PathBuf)> {
    if !ledger::id_ok(id) {
        return None;
    }
    let base = if l.rel.is_empty() || l.rel.ends_with('/') {
        l.rel.clone()
    } else {
        format!("{}/", l.rel)
    };
    let rel = format!("{base}raw/{id}.txt");
    if nightshift_domain::path_text::is_absolute(&rel) || rel.contains('\\') || rel.contains("..") {
        return None;
    }
    fs::create_dir_all(&l.raw).ok()?;
    let ns_real = nightshift_infra::paths::resolved(&l.ns).ok()?;
    let parent = nightshift_infra::paths::resolved(l.ns.join(&rel).parent()?).ok()?;
    parent
        .starts_with(&ns_real)
        .then(|| (rel, parent.join(format!("{id}.txt"))))
}

fn disposition_of(l: &Ledger, id: &str, disposition: &str, ladder: &str) -> Result<String, Die> {
    let schema = schema()?;
    let mut records = read(l)?;
    let now = now();
    let mut found = false;
    for rec in records
        .iter_mut()
        .filter(|r| r.get("id").and_then(Value::as_str) == Some(id))
    {
        found = true;
        let old = rec.get("ladder").cloned().unwrap_or(Value::Null);
        rec["disposition"] = Value::from(disposition);
        rec["lastChecked"] = Value::from(now.as_str());
        if !ladder.is_empty() {
            rec["ladder"] = Value::from(ladder);
        }
        let errors = ledger::validate(rec, Some(&old), &schema);
        if !errors.is_empty() {
            for e in &errors {
                eprintln!("evidence: {e}");
            }
            return Err(Die(2, String::new()));
        }
    }
    if !found {
        let there = records.iter().map(ledger::label);
        return Err(die(2, LEDGER_FINDING.refusal(id, there)));
    }
    write_ledger(l, &records)?;
    Ok(String::new())
}

fn migrate(l: &Ledger) -> Result<String, Die> {
    if !l.dir.is_dir() && !l.jsonl.is_file() {
        return Ok("evidence: nothing to migrate\n".into());
    }
    let version = if l.version.is_file() {
        strip(&fs::read_to_string(&l.version).unwrap_or_default()).to_owned()
    } else {
        String::new()
    };
    let version = if version.is_empty() {
        "0".to_owned()
    } else {
        version
    };
    if !matches!(version.as_str(), "0" | "1") {
        return Err(die(
            2,
            format!("unsupported evidence schema-version {version}"),
        ));
    }
    let ok = fs::create_dir_all(&l.raw).is_ok()
        && fs::write(&l.version, "1\n").is_ok()
        && (l.jsonl.is_file() || fs::write(&l.jsonl, "").is_ok());
    if !ok {
        return Err(die(
            2,
            format!("cannot create the ledger at {}", l.dir.display()),
        ));
    }
    Ok("evidence: schema-version 1\n".into())
}
