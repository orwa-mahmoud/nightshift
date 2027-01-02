//! Signed actions on disk. Ed25519 signatures are made and checked by the system's own
//! `ssh-keygen -Y sign` and `-Y verify`; a person's private keys stay in the keychain, or in files
//! readable by them alone in their own user folder, never in a workspace. The roster is a folder of
//! append-only streams, one per writer and machine, as the event logs are; actions are lines of
//! the writer's own event stream, a shift's or the workspace's.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::attestation::{Current, Payload, Signed};
use nightshift_domain::events::{merge, Event, Kind, Merged};
use nightshift_domain::roster::{HandTrust, KeyKind, Line, Op};
use serde_json::{json, Value};

use crate::project::scratch::Scratch;
use crate::project::site::Site;
use crate::record::older_records::ShiftAt;
use crate::record::sharing::share_whole_history;
use crate::shift::events::{append_in, Note};

/// The program every signature goes through.
const KEYGEN: &str = "ssh-keygen";
/// The keychain account a private key is filed under: this prefix and the key's id.
const KEYCHAIN_PREFIX: &str = "signing-";
/// The folder of the person's user folder that holds their keys and the index of them.
const KEYS_FOLDER: &str = "signing";
const KEYS_INDEX: &str = "keys.json";
/// The person's own trust store in their user folder.
const TRUST_FILE: &str = "trust.json";
/// The layout keys of the roster and of the workspace's own event stream.
pub const ROSTER_KEY: &str = "roster";
pub const WORKSPACE_EVENTS_KEY: &str = "workspace-events";
/// The most of a stream's Git history read to say where its lines came from.
const HISTORY_LIMIT: usize = 64 * 1024 * 1024;

/// Where a private key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Keychain,
    File,
}

impl Store {
    fn word(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::File => "file",
        }
    }
}

/// A person's keys and trust: their user folder, and the keychain when it keeps keys between launches.
#[derive(Debug, Clone)]
pub struct Vault {
    folder: PathBuf,
    store: Store,
}

impl Vault {
    /// The vault in `folder`, keeping new keys in the keychain where one answers and lasts.
    #[must_use]
    pub fn for_person(folder: PathBuf) -> Self {
        let store = if crate::system::keychain::persists()
            && crate::system::keychain::available().is_ok()
        {
            Store::Keychain
        } else {
            Store::File
        };
        Self { folder, store }
    }

    /// The vault in `folder` with every key in a file there, readable by its owner alone.
    #[must_use]
    pub fn files(folder: PathBuf) -> Self {
        Self {
            folder,
            store: Store::File,
        }
    }

    /// The person's own vault, in their user folder.
    ///
    /// # Errors
    /// No user folder can be named.
    pub fn here() -> Result<Self, String> {
        crate::project::paths::user_folder()
            .map(Self::for_person)
            .ok_or_else(|| "no user folder: set HOME (APPDATA on Windows)".to_owned())
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn keys_dir(&self) -> PathBuf {
        self.folder.join(KEYS_FOLDER)
    }
}

/// A key whose private half this person holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldKey {
    pub key_id: String,
    pub person: String,
    pub kind: KeyKind,
    pub label: String,
    pub public_key: String,
    /// The agent session an agent's key belongs to.
    pub session: Option<String>,
    pub store: Store,
}

impl HeldKey {
    fn to_json(&self) -> Value {
        json!({ "keyId": self.key_id, "person": self.person, "kind": self.kind.word(), "label": self.label, "publicKey": self.public_key, "session": self.session, "store": self.store.word() })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            key_id: text("keyId")?,
            person: text("person")?,
            kind: KeyKind::parse(&text("kind")?)?,
            label: text("label")?,
            public_key: text("publicKey")?,
            session: text("session"),
            store: if text("store")? == Store::Keychain.word() {
                Store::Keychain
            } else {
                Store::File
            },
        })
    }
}

fn index_file(vault: &Vault) -> PathBuf {
    vault.keys_dir().join(KEYS_INDEX)
}

/// The keys this person holds.
///
/// # Errors
/// The index exists and cannot be read.
pub fn held(vault: &Vault) -> Result<Vec<HeldKey>, String> {
    let file = index_file(vault);
    let Some(v) = crate::project::person::object(&file)? else {
        return Ok(Vec::new());
    };
    v.as_array()
        .ok_or_else(|| format!("{} is not a list of keys", file.display()))?
        .iter()
        .map(|k| {
            HeldKey::from_json(k)
                .ok_or_else(|| format!("{} holds a key it cannot read: {k}", file.display()))
        })
        .collect()
}

fn save_index(vault: &Vault, keys: &[HeldKey]) -> Result<(), String> {
    let file = index_file(vault);
    let text =
        nightshift_domain::json::pretty(&Value::Array(keys.iter().map(HeldKey::to_json).collect()));
    fs::create_dir_all(vault.keys_dir())
        .and_then(|()| crate::system::write::replace_private(&file, &format!("{text}\n")))
        .map_err(|e| format!("{} cannot be written: {e}", file.display()))
}

/// Run `ssh-keygen` with `args`, `input` on its standard input when given.
fn keygen(args: &[&str], input: Option<&Path>) -> Result<crate::system::process::Output, String> {
    let mut cmd = Command::new(KEYGEN);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    match input {
        Some(file) => {
            let f = fs::File::open(file)
                .map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
            cmd.stdin(Stdio::from(f));
        }
        None => {
            cmd.stdin(Stdio::null());
        }
    }
    cmd.output().map_err(|e| {
        format!("{KEYGEN} could not start: {e}; signing needs OpenSSH 8.1 or later on the path")
    })
}

fn failed(what: &str, out: &crate::system::process::Output) -> String {
    format!(
        "{KEYGEN} could not {what} (exit {}): {}",
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).trim()
    )
}

fn private_path(vault: &Vault, key_id: &str) -> PathBuf {
    vault.keys_dir().join(key_id)
}

/// Make a new Ed25519 key for `person`, keep its private half in the vault and its public half in
/// the index, and answer it.
///
/// # Errors
/// `ssh-keygen` fails, or the key cannot be kept.
pub fn generate(
    vault: &Vault,
    person: &str,
    kind: KeyKind,
    label: &str,
    session: Option<&str>,
) -> Result<HeldKey, String> {
    fs::create_dir_all(vault.keys_dir())
        .map_err(|e| format!("{} cannot be made: {e}", vault.keys_dir().display()))?;
    let scratch = Scratch::new(&vault.keys_dir())?;
    let file = scratch.path().join("key");
    let path = file.display().to_string();
    let comment = format!("{person} {label}");
    let out = keygen(
        &["-q", "-t", "ed25519", "-N", "", "-C", &comment, "-f", &path],
        None,
    )?;
    if !out.status.success() {
        return Err(failed("make a key", &out));
    }
    let read = |p: &Path| {
        fs::read_to_string(p).map_err(|e| format!("{} cannot be read: {e}", p.display()))
    };
    let private = read(&file)?;
    let public_key = read(&file.with_extension("pub"))?.trim().to_owned();
    let key_id = nightshift_domain::roster::key_id(&public_key)
        .ok_or_else(|| format!("{KEYGEN} made a public key that cannot be read: {public_key}"))?;
    match vault.store {
        Store::Keychain => {
            crate::system::keychain::save(&format!("{KEYCHAIN_PREFIX}{key_id}"), &private)?;
        }
        Store::File => {
            crate::system::write::replace_private(&private_path(vault, &key_id), &private)
                .map_err(|e| format!("the private key {key_id} cannot be kept: {e}"))?;
        }
    }
    let key = HeldKey {
        key_id,
        person: person.to_owned(),
        kind,
        label: label.to_owned(),
        public_key,
        session: session.map(str::to_owned),
        store: vault.store,
    };
    let mut all = held(vault)?;
    all.push(key.clone());
    save_index(vault, &all)?;
    Ok(key)
}

/// Sign `data` with the held key `key`, under `namespace`; the armored signature.
///
/// # Errors
/// The private key cannot be read, or `ssh-keygen` fails.
pub fn sign(vault: &Vault, key: &HeldKey, namespace: &str, data: &[u8]) -> Result<String, String> {
    let scratch = Scratch::new(&vault.keys_dir())?;
    let key_file = match key.store {
        Store::File => private_path(vault, &key.key_id),
        Store::Keychain => {
            let account = format!("{KEYCHAIN_PREFIX}{}", key.key_id);
            let private = crate::system::keychain::read(&account)?
                .ok_or_else(|| format!("the keychain holds no private key for {}", key.key_id))?;
            let copy = scratch.path().join("key");
            crate::system::write::replace_private(&copy, &private)
                .map_err(|e| format!("the key {} cannot be readied: {e}", key.key_id))?;
            copy
        }
    };
    let message = scratch.path().join("message");
    fs::write(&message, data).map_err(|e| format!("the message cannot be written: {e}"))?;
    let out = keygen(
        &[
            "-Y",
            "sign",
            "-q",
            "-f",
            &key_file.display().to_string(),
            "-n",
            namespace,
            &message.display().to_string(),
        ],
        None,
    )?;
    if !out.status.success() {
        return Err(failed(&format!("sign with {}", key.key_id), &out));
    }
    let sig = message.with_extension("sig");
    fs::read_to_string(&sig).map_err(|e| format!("{} cannot be read: {e}", sig.display()))
}

/// Whether `signature` is `public_key`'s, under `namespace`, over exactly `data`.
///
/// # Errors
/// `ssh-keygen` cannot run.
pub fn verify(
    public_key: &str,
    namespace: &str,
    data: &[u8],
    signature: &str,
) -> Result<bool, String> {
    let scratch = Scratch::new(&crate::system::env::temp_dir())?;
    let (allowed, sig, message) = (
        scratch.path().join("allowed"),
        scratch.path().join("sig"),
        scratch.path().join("message"),
    );
    let written = fs::write(
        &allowed,
        format!("signer namespaces=\"{namespace}\" {public_key}\n"),
    )
    .and_then(|()| fs::write(&sig, signature))
    .and_then(|()| fs::write(&message, data));
    written.map_err(|e| format!("the signature cannot be readied for checking: {e}"))?;
    let out = keygen(
        &[
            "-Y",
            "verify",
            "-f",
            &allowed.display().to_string(),
            "-I",
            "signer",
            "-n",
            namespace,
            "-s",
            &sig.display().to_string(),
        ],
        Some(&message),
    )?;
    Ok(out.status.success())
}

/// The first key a computer saw for a person, kept beside the hand trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenKey {
    pub person: String,
    /// Empty when two keys of that name were first seen together.
    pub key_id: String,
    pub fingerprint: String,
    /// The UTC moment the computer first saw the person.
    pub seen_at: String,
    /// The Git author who brought the key in; empty when Git does not say.
    pub brought_by: String,
}

/// The person's own trust store: the fingerprints they compared by hand, and the first key
/// the computer saw for each person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustStore {
    pub keys: Vec<HandTrust>,
    pub seen: Vec<SeenKey>,
}

fn trust_file(vault: &Vault) -> PathBuf {
    vault.folder.join(TRUST_FILE)
}

/// The person's trust store; empty when they have none yet.
///
/// # Errors
/// It exists and cannot be read.
pub fn trust_store(vault: &Vault) -> Result<TrustStore, String> {
    let Some(v) = crate::project::person::object(&trust_file(vault))? else {
        return Ok(TrustStore::default());
    };
    let keys = v["keys"].as_array().map_or_else(Vec::new, |all| {
        all.iter()
            .filter_map(|k| {
                Some(HandTrust {
                    key_id: k["keyId"].as_str()?.to_owned(),
                    fingerprint: k["fingerprint"].as_str()?.to_owned(),
                })
            })
            .collect()
    });
    let seen = v["seen"].as_array().map_or_else(Vec::new, |all| {
        all.iter()
            .filter_map(|k| {
                Some(SeenKey {
                    person: k["person"].as_str()?.to_owned(),
                    key_id: k["keyId"].as_str().unwrap_or_default().to_owned(),
                    fingerprint: k["fingerprint"].as_str().unwrap_or_default().to_owned(),
                    seen_at: k["seenAt"].as_str()?.to_owned(),
                    brought_by: k["broughtBy"].as_str().unwrap_or_default().to_owned(),
                })
            })
            .collect()
    });
    Ok(TrustStore { keys, seen })
}

/// The name a version without the person's own setting kept in the trust store of the user folder
/// `folder`; empty when there is none.
///
/// # Errors
/// The store exists and cannot be read.
pub(crate) fn earlier_name(folder: &Path) -> Result<String, String> {
    Ok(crate::project::person::object(&folder.join(TRUST_FILE))?
        .and_then(|v| v["person"].as_str().map(str::to_owned))
        .unwrap_or_default())
}

/// Keep `store` as the person's trust store.
///
/// # Errors
/// It cannot be written, or a name it held cannot be kept.
pub fn save_trust(vault: &Vault, store: &TrustStore) -> Result<(), String> {
    crate::project::person::settle(&vault.folder)?;
    let file = trust_file(vault);
    let v = json!({
        "keys": store.keys.iter().map(|k| json!({ "keyId": k.key_id, "fingerprint": k.fingerprint })).collect::<Vec<_>>(),
        "seen": store.seen.iter().map(|k| json!({
            "person": k.person, "keyId": k.key_id, "fingerprint": k.fingerprint,
            "seenAt": k.seen_at, "broughtBy": k.brought_by,
        })).collect::<Vec<_>>(),
    });
    fs::create_dir_all(&vault.folder)
        .and_then(|()| {
            crate::system::write::replace_private(
                &file,
                &format!("{}\n", nightshift_domain::json::pretty(&v)),
            )
        })
        .map_err(|e| format!("{} cannot be written: {e}", file.display()))
}

/// Every `*.jsonl` stream in `dir`, as `(path relative to the state folder, text)`.
fn streams_in(site: &Site, dir: &Path) -> Result<Vec<(String, String)>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} cannot be listed: {e}", dir.display())),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{} cannot be listed: {e}", dir.display()))?;
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        let rel = path
            .strip_prefix(site.state().root())
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, text));
    }
    out.sort();
    Ok(out)
}

/// The roster's lines, oldest stream first, with each line that does not read as `stream:line`.
///
/// # Errors
/// A stream cannot be read.
pub fn roster(site: &Site) -> Result<(Vec<Line>, Vec<String>), String> {
    let Some(dir) = site.path(ROSTER_KEY) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let (mut lines, mut unreadable) = (Vec::new(), Vec::new());
    for (name, text) in streams_in(site, &dir)? {
        for (n, l) in text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
        {
            match Line::parse(l) {
                Ok(line) if !lines.contains(&line) => lines.push(line),
                Ok(_) => {}
                Err(why) => unreadable.push(format!("{name}:{} {why}", n + 1)),
            }
        }
    }
    Ok((lines, unreadable))
}

/// Append `line` to `writer`'s roster stream, ending a line an interruption cut short first. Where the
/// project shares its event history, the roster goes with it.
///
/// # Errors
/// The stream cannot be written.
pub fn append_roster(site: &Site, writer: &str, line: &Line) -> Result<(), String> {
    use std::io::Write as _;
    let dir = site
        .path(ROSTER_KEY)
        .ok_or("this workspace's layout keeps no roster; run ns migrate-state --apply")?;
    let file = dir.join(nightshift_domain::events::stream_name(writer));
    let held = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
    };
    let torn = !held.is_empty() && !held.ends_with('\n');
    fs::create_dir_all(&dir)
        .and_then(|()| {
            if file.is_link() {
                return Err(io::Error::other(format!("{} is a link", file.display())));
            }
            fs::OpenOptions::new().create(true).append(true).open(&file)
        })
        .and_then(|mut f| {
            f.write_all(format!("{}{}\n", if torn { "\n" } else { "" }, line.text()).as_bytes())
        })
        .map_err(|e| format!("{} cannot be written: {e}", file.display()))?;
    share_whole_history(site);
    Ok(())
}

/// The events folders actions live in: the workspace's own and each shift's.
fn action_folders(site: &Site) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = site.path(WORKSPACE_EVENTS_KEY).into_iter().collect();
    for run in nightshift_domain::layout::shifts(site.state()) {
        if let Some(dir) = site.for_shift(&run).path("events") {
            out.push(dir);
        }
    }
    out
}

/// Every action stream, merged, and the stream each action was first read in.
///
/// # Errors
/// A stream cannot be read.
pub fn actions(site: &Site) -> Result<(Merged, BTreeMap<String, String>), String> {
    let mut streams = Vec::new();
    for dir in action_folders(site) {
        streams.extend(streams_in(site, &dir)?);
    }
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    for (name, text) in &streams {
        for line in text.lines() {
            if let Some(e) = Event::parse(line).filter(|e| e.kind == Kind::Action) {
                first.entry(e.id).or_insert_with(|| name.clone());
            }
        }
    }
    let mut merged = merge(&streams);
    merged.events.retain(|e| e.kind == Kind::Action);
    merged.conflicts.retain(|id| first.contains_key(id));
    Ok((merged, first))
}

/// Append `signed` to `writer`'s stream: the shift's when `run` names one, else the workspace's.
/// Recording the same action again changes nothing. Where the project shares its event history, the
/// workspace's stream goes with it.
///
/// # Errors
/// The stream cannot be written, or the layout keeps no such stream.
pub fn append_action(
    site: &Site,
    run: Option<&str>,
    writer: &str,
    signed: &Signed,
) -> Result<bool, String> {
    let dir = match run {
        Some(r) => site.for_shift(r).path("events"),
        None => site.path(WORKSPACE_EVENTS_KEY),
    }
    .ok_or("this workspace's layout keeps no event streams; run ns migrate-state --apply")?;
    let p = &signed.payload;
    let reason = format!("{} {}", p.action, p.outcome);
    let note = Note {
        kind: Kind::Action,
        worker: &p.actor,
        item: p.targets.first().map_or("", String::as_str),
        reason: &reason,
        data: signed.data(),
    };
    let recorded = append_in(&dir, writer, note, Some(p.action_id.clone())).map_err(|e| {
        format!(
            "the action {} was not recorded in {}: {e}",
            p.action_id,
            dir.display()
        )
    })?;
    if run.is_none() {
        share_whole_history(site);
    }
    Ok(recorded.is_some())
}

fn plan_files(site: &Site) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = crate::planning::plans::waiting(site)
        .iter()
        .map(|w| w.list(site))
        .collect();
    for run in nightshift_domain::layout::shifts(site.state()) {
        out.extend(site.for_shift(&run).path("punch-list"));
    }
    out
}

/// What a target's record is, where this clone has it.
enum Found {
    /// The target names no record a revision is read from.
    NotARecord,
    /// The record it names is not in this clone.
    Missing,
    Plan(PathBuf),
    File(PathBuf),
    /// A decision: the question as it stands, without the answer written under it.
    Decision(PathBuf),
}

/// Every record a target can name in one project, with the filed shifts read once, when first needed.
pub struct Targets<'a> {
    site: &'a Site,
    filed: OnceCell<Vec<ShiftAt>>,
}

impl<'a> Targets<'a> {
    #[must_use]
    pub fn of(site: &'a Site) -> Self {
        Self {
            site,
            filed: OnceCell::new(),
        }
    }

    /// The filed shifts of the project.
    pub fn filed(&self) -> &[ShiftAt] {
        self.filed.get_or_init(|| {
            let mut all = crate::record::older_records::shifts(self.site);
            all.retain(|s| s.filed);
            all
        })
    }

    /// The revision the plan `target` names is at in the archive; `None` when it names no plan, or
    /// no shift started from it is filed here.
    fn filed_plan(&self, target: &str) -> Option<String> {
        let name = target.strip_prefix("plan:")?;
        self.filed()
            .iter()
            .find(|s| !s.list.is_empty() && s.started_as() == name)
            .map(|s| crate::planning::plan_record::revision(&s.list))
    }

    /// Where the first of `targets` that names a record stands against `revision`: a plan that
    /// waits or runs, else the one its filed shift keeps.
    #[must_use]
    pub fn current(&self, targets: &[String], revision: &str) -> Current {
        for t in targets {
            let at = match revision_of(self.site, t) {
                Revision::NotARecord => continue,
                Revision::Missing => self.filed_plan(t),
                Revision::At(now) => Some(now),
            };
            return match at {
                None => Current::Missing,
                Some(now) if now == revision => Current::Same,
                Some(now) => Current::Moved(now),
            };
        }
        Current::NotARecord
    }

    /// Where the record `payload` names stands now, a decision's answer included.
    #[must_use]
    pub fn of_action(&self, payload: &Payload) -> Current {
        let at = self.current(&payload.targets, &payload.revision);
        let stands = |target: &String| match record_of(self.site, target) {
            Found::Decision(file) => fs::read_to_string(file).map_or(true, |text| {
                nightshift_domain::attestation::answer_stands(
                    &payload.action,
                    &payload.outcome,
                    &text,
                )
            }),
            _ => true,
        };
        if at == Current::Same && !payload.targets.iter().all(stands) {
            return Current::Reworded;
        }
        at
    }
}

/// The punch list of the live shift started from the plan `name`, when that plan no longer waits.
fn started_plan(site: &Site, name: &str) -> Option<PathBuf> {
    nightshift_domain::layout::shifts(site.state())
        .into_iter()
        .find_map(|shift| {
            crate::planning::plans::of_shift(site, &shift)
                .filter(|id| id.left(name) || (id.folders.is_empty() && shift == name))?;
            site.for_shift(&shift)
                .path("punch-list")
                .filter(|p| p.holds_file())
        })
}

/// The question a decision file asks, without the answer written under it.
fn decision_question(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let body = nightshift_domain::record::body(&text);
    let asked = body
        .split(nightshift_domain::decision::ANSWER_HEADING)
        .next()
        .unwrap_or(&body);
    Some(format!(
        "{}\n{asked}",
        nightshift_domain::decision::title(&text)
    ))
}

fn record_of(site: &Site, target: &str) -> Found {
    let Some((kind, id)) = target.split_once(':') else {
        return Found::NotARecord;
    };
    let found = match kind {
        "plan" => crate::planning::plans::list_of(site, id)
            .or_else(|| started_plan(site, id))
            .or_else(|| {
                site.for_shift(id)
                    .path("punch-list")
                    .filter(|p| p.holds_file())
            })
            .map(Found::Plan),
        "item" => {
            let mark = format!("<!-- id: {id} -->");
            plan_files(site)
                .into_iter()
                .find(|p| crate::shift::punch_file::read(p).is_ok_and(|t| t.contains(&mark)))
                .map(Found::Plan)
        }
        "file" if !id.split(['/', '\\']).any(|part| part == "..") => {
            Some(site.workspace().join(id))
                .filter(|p| p.holds_file())
                .map(Found::File)
        }
        "decision" => crate::record::decisions::of_id(site, id).map(Found::Decision),
        _ => return Found::NotARecord,
    };
    found.unwrap_or(Found::Missing)
}

/// Where a target's record stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Revision {
    /// The target names no record.
    NotARecord,
    /// The record is not in this clone.
    Missing,
    /// The record is at this revision.
    At(String),
}

/// The revision the record `target` names is at now: the plan's revision for a plan or one of
/// its items, the question of a decision, a SHA-256 of the file for any other record.
#[must_use]
pub fn revision_of(site: &Site, target: &str) -> Revision {
    let read = match record_of(site, target) {
        Found::NotARecord => return Revision::NotARecord,
        Found::Missing => None,
        Found::Plan(p) => crate::shift::punch_file::read(&p)
            .ok()
            .map(|t| crate::planning::plan_record::revision(&t)),
        Found::File(p) => fs::read(p)
            .ok()
            .map(|b| nightshift_domain::digest::sha256_hex(&b)),
        Found::Decision(p) => {
            decision_question(&p).map(|q| nightshift_domain::digest::sha256_hex(q.as_bytes()))
        }
    };
    read.map_or(Revision::Missing, Revision::At)
}

/// The record a target names as it stands, a decision's answer included; `None` when it is not here.
#[must_use]
pub fn whole_of(site: &Site, target: &str) -> Option<String> {
    match record_of(site, target) {
        Found::Decision(p) => fs::read(p)
            .ok()
            .map(|b| nightshift_domain::digest::sha256_hex(&b)),
        _ => match revision_of(site, target) {
            Revision::At(at) => Some(at),
            _ => None,
        },
    }
}

/// Where an action's line came from in Git, apart from who signed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Introduced {
    pub commit: String,
    pub author: String,
    pub pull_request: Option<String>,
}

/// The pull request a commit subject names: `(#12)` at its end or `Merge pull request #12`.
fn pull_request(subject: &str) -> Option<String> {
    let number = |s: &str| -> Option<String> {
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        (!digits.is_empty()).then(|| format!("#{digits}"))
    };
    if let Some(rest) = subject.strip_prefix("Merge pull request #") {
        return number(rest);
    }
    subject
        .rfind("(#")
        .and_then(|at| number(&subject[at + 2..]))
}

/// The commit that first added each id a stream line names, when the state folder is in a Git
/// repository; empty when it is not, or the stream is not committed.
fn first_commits(
    site: &Site,
    rel: &str,
    id_of: impl Fn(&str) -> Option<String>,
) -> BTreeMap<String, Introduced> {
    let file = site.state().root().join(rel);
    let Some(dir) = file.parent() else {
        return BTreeMap::new();
    };
    let name = file
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if crate::checkout::git::toplevel(dir).is_none() {
        return BTreeMap::new();
    }
    let log = crate::checkout::git::read(
        dir,
        &[
            "log",
            "--reverse",
            "--format=commit\t%H\t%an\t%s",
            "-p",
            "--unified=0",
            "--",
            &name,
        ],
        HISTORY_LIMIT,
    );
    let text = match log {
        Ok((text, _)) => text,
        Err(e) => {
            eprintln!("nightshift: where the lines of {rel} came from was not read: {e}");
            return BTreeMap::new();
        }
    };
    let mut out = BTreeMap::new();
    let mut at: Option<Introduced> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("commit\t") {
            let mut f = rest.splitn(3, '\t');
            let (commit, author, subject) = (
                f.next().unwrap_or_default(),
                f.next().unwrap_or_default(),
                f.next().unwrap_or_default(),
            );
            at = Some(Introduced {
                commit: commit.to_owned(),
                author: author.to_owned(),
                pull_request: pull_request(subject),
            });
        } else if let (Some(added), Some(found)) = (line.strip_prefix('+'), &at) {
            if let Some(id) = id_of(added) {
                out.entry(id).or_insert_with(|| found.clone());
            }
        }
    }
    out
}

/// The commit that first added each action line of the stream `rel`, when the state folder is in
/// a Git repository; empty when it is not, or the stream is not committed.
#[must_use]
pub fn introduced(site: &Site, rel: &str) -> BTreeMap<String, Introduced> {
    first_commits(site, rel, |added| Event::parse(added).map(|e| e.id))
}

/// Who brought `key_id` into the roster through Git; `None` when Git does not say.
#[must_use]
pub fn brought_by(site: &Site, key_id: &str) -> Option<String> {
    let dir = site.path(ROSTER_KEY)?;
    for (rel, text) in streams_in(site, &dir).ok()? {
        let holds = text.lines().any(|l| {
            Line::parse(l)
                .is_ok_and(|line| line.entry.op == Op::Register && line.entry.key_id == key_id)
        });
        if !holds {
            continue;
        }
        return first_commits(site, &rel, |added| {
            Line::parse(added)
                .ok()
                .filter(|l| l.entry.op == Op::Register)
                .map(|l| l.entry.key_id)
        })
        .get(key_id)
        .map(|i| i.author.clone())
        .filter(|author| !author.is_empty());
    }
    None
}

/// The key of every action Nightshift records that can be signed.
#[must_use]
pub fn known_actions() -> Vec<String> {
    let plans = crate::planning::plan_record::ACTIONS.map(crate::planning::plan_record::action_key);
    plans
        .into_iter()
        .chain([nightshift_domain::attestation::DISPUTE.to_owned()])
        .collect()
}

/// What the rules ask of signatures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SigningRules {
    /// The action keys that must carry a verified signature.
    pub require: Vec<String>,
    /// Warn when an action is recorded unsigned.
    pub warn: bool,
    /// Trust only keys the person compared by hand.
    pub confirmed_only: bool,
}

/// The rules' `signing` block; absent means nothing required, no warning, and first-seen trust.
///
/// # Errors
/// The rules cannot be read, or the block is not the accepted shape.
pub fn signing_rules(site: &Site) -> Result<SigningRules, String> {
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Ok(SigningRules::default());
    }
    let rules = crate::rules::rules_loader::load_read_only(
        site,
        crate::rules::rules_loader::Strictness::Lenient,
        &crate::rules::rules_loader::NoNotice,
    )?;
    let require = match rules.get_in("signing", "require") {
        None => Vec::new(),
        Some(raw) => serde_json::from_str::<Vec<String>>(&raw)
            .map_err(|e| format!("rules signing.require must be a list of action keys: {e}"))?,
    };
    let warn = match rules.get_in("signing", "warn").as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => {
            return Err(format!(
                "rules signing.warn must be true or false, not {other}"
            ))
        }
    };
    let confirmed_only = match rules.get_in("signing", "confirmedOnly").as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => {
            return Err(format!(
                "rules signing.confirmedOnly must be true or false, not {other}"
            ))
        }
    };
    Ok(SigningRules {
        require,
        warn,
        confirmed_only,
    })
}

#[cfg(test)]
mod tests {
    use super::pull_request;

    #[test]
    fn a_pull_request_is_read_from_its_merge_or_squash_subject() {
        assert_eq!(
            pull_request("Merge pull request #12 from a/b").as_deref(),
            Some("#12")
        );
        assert_eq!(
            pull_request("feat: approve plans (#305)").as_deref(),
            Some("#305")
        );
        assert_eq!(pull_request("chore: tidy"), None);
    }
}
