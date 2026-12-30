//! A chat yes bound to one shown act: the agent writes what will be signed, the person's yes
//! leaves a one-use pass, and the command that saves the act consumes it. A leftover yes, a
//! changed record, or a host that cannot show the person's line never signs as the person.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::digest::sha256_hex;
use nightshift_domain::json::pretty;
use nightshift_domain::owner_request::{Heard, Since, WAITS_FOR};
use nightshift_domain::owner_words;
use serde_json::{json, Value};

use crate::host::hook_io;
use crate::project::person;
use crate::project::site::Site;
use crate::record::attestation::{revision_of, whole_of, Revision};
use crate::rules::owner_request;
use crate::system::clock;
use crate::system::lock::PidLock;
use crate::system::write;

use super::actions::ActionRequest;

/// How long a shown act and its pass wait, in seconds.
const WAITS: i64 = WAITS_FOR;

/// The layout key of the folder that holds shown acts and their passes.
pub const FOLDER: &str = "sign-asks";

/// The words a host is told when a yes stands and the host can carry them.
const BOUND: &str = "nightshift: the person's yes is bound to the act that was shown. Run ns sign-ask --answered now to sign it, or, for an act that is not saved yet, the command that saves it.";

/// One act as it was shown to the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub action: String,
    pub targets: Vec<String>,
    pub revision: String,
    pub outcome: String,
    pub question: String,
    /// The whole record as it stood when it was shown, its answer included.
    pub record: String,
    pub digest: String,
    pub at: i64,
    pub until: i64,
}

impl Shown {
    fn of(action: &str, targets: &[String], revision: &str, outcome: &str, question: &str) -> Self {
        let at = clock::epoch_now();
        let digest = digest_of(action, targets, revision, outcome);
        Self {
            action: action.to_owned(),
            targets: targets.to_vec(),
            revision: revision.to_owned(),
            outcome: outcome.to_owned(),
            question: question.to_owned(),
            record: String::new(),
            digest,
            at,
            until: at + WAITS,
        }
    }

    fn from_json(v: &Value) -> Option<Self> {
        let text = |k: &str| v.get(k)?.as_str().map(str::to_owned);
        Some(Self {
            action: text("action")?,
            targets: v
                .get("targets")?
                .as_array()?
                .iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect(),
            revision: text("revision")?,
            outcome: text("outcome")?,
            question: text("question")?,
            record: text("record").unwrap_or_default(),
            digest: text("digest")?,
            at: v.get("at")?.as_i64()?,
            until: v.get("until")?.as_i64()?,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "action": self.action,
            "targets": self.targets,
            "revision": self.revision,
            "outcome": self.outcome,
            "question": self.question,
            "record": self.record,
            "digest": self.digest,
            "at": self.at,
            "until": self.until,
        })
    }

    fn stands(&self, now: i64) -> bool {
        now <= self.until
    }
}

fn digest_of(action: &str, targets: &[String], revision: &str, outcome: &str) -> String {
    sha256_hex(
        pretty(&json!({
            "action": action,
            "targets": targets,
            "revision": revision,
            "outcome": outcome,
        }))
        .as_bytes(),
    )
}

/// The conversation a shown act is kept under: the app's chat when this process is its agent,
/// else `session`.
fn conversation_key(session: &str) -> String {
    owner_request::app_conversation()
        .map_or_else(|| session.to_owned(), |id| owner_request::chat(&id))
}

/// When the standing shown act of `session` was kept; `None` when none stands.
#[must_use]
pub fn shown_at(site: &Site, session: &str) -> Option<i64> {
    if !person::signing_on() {
        return None;
    }
    let session = conversation_key(session);
    shown_of_session(site, &session).map(|shown| shown.at)
}

fn folder(site: &Site) -> Option<PathBuf> {
    site.path(FOLDER).filter(|p| !p.is_link())
}

fn file(site: &Site, kind: &str, session: &str) -> Option<PathBuf> {
    let digest = sha256_hex(conversation_key(session).as_bytes());
    Some(folder(site)?.join(format!("{kind}-{}.json", &digest[..32])))
}

fn read(at: &Path) -> Option<Value> {
    let text = fs::read_to_string(at).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json(at: &Path, v: &Value) -> Result<(), String> {
    if let Some(dir) = at.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{} cannot be made: {e}", dir.display()))?;
    }
    write::replace_private(at, &format!("{}\n", pretty(v)))
        .map_err(|e| format!("{} cannot be written: {e}", at.display()))
}

fn drop_file(at: &Path) {
    if at.holds_file() {
        if let Err(e) = write::drop_path(at) {
            eprintln!("nightshift: {} was not removed: {e}", at.display());
        }
    }
}

fn hold(site: &Site) -> Option<PidLock> {
    let dir = folder(site)?;
    let _ = fs::create_dir_all(&dir);
    PidLock::acquire(&dir.join(".lock"), crate::system::lock::SHORT_WAIT)
}

fn current_revision(site: &Site, targets: &[String]) -> String {
    targets
        .iter()
        .find_map(|t| match revision_of(site, t) {
            Revision::At(r) => Some(r),
            _ => None,
        })
        .unwrap_or_default()
}

/// The records of `targets` as they stand, their answers included. A revision leaves a decision's
/// answer out, so a change of the answer between the question and the yes is seen by this.
fn whole_record(site: &Site, targets: &[String]) -> String {
    targets
        .iter()
        .filter_map(|target| whole_of(site, target))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether this process answers a chat of the app, which writes the person's line itself.
#[must_use]
pub fn app_hears() -> bool {
    owner_request::app_conversation().is_some()
}

/// The act a standing yes of `session` answers, while its record is still the one that was shown.
#[must_use]
pub fn answered(site: &Site, session: &str) -> Option<ActionRequest> {
    let shown = shown_of_session(site, &conversation_key(session))?;
    let req = ActionRequest {
        action: shown.action,
        targets: shown.targets,
        outcome: shown.outcome,
        ..ActionRequest::default()
    };
    (peek(site, session, &req) && whole_record(site, &req.targets) == shown.record).then_some(req)
}

/// Keep the act the agent showed, so a later yes can bind to it.
///
/// # Errors
/// Signing is off, the records have no place for it, or it cannot be written.
pub fn ask(site: &Site, session: &str, shown: &Shown) -> Result<(), String> {
    if !person::signing_on() {
        return Err("signing is off: nothing is asked and nothing is signed".into());
    }
    let session = conversation_key(session);
    if session.is_empty() {
        return Err("a shown act names the conversation it was asked in".into());
    }
    let _held = hold(site).ok_or_else(|| "the signing asks are busy; run this again".to_owned())?;
    let at = file(site, "shown", &session)
        .ok_or_else(|| "this project's records have no place for a shown act".to_owned())?;
    write_json(&at, &shown.to_json())?;
    if let Some(pass) = file(site, "pass", &session) {
        drop_file(&pass);
    }
    Ok(())
}

/// Build a shown act for `site` from the action, its targets and the question put last.
///
/// # Errors
/// A target whose record is missing.
pub fn shown_of(
    site: &Site,
    action: &str,
    targets: &[String],
    outcome: &str,
    question: &str,
) -> Result<Shown, String> {
    if action.trim().is_empty() || targets.is_empty() || question.trim().is_empty() {
        return Err("a shown act names the action, at least one target and the question".into());
    }
    let revision = current_revision(site, targets);
    if revision.is_empty() {
        return Err(format!(
            "the record {} is not here, so nothing can be shown for it",
            targets.join(", ")
        ));
    }
    Ok(Shown {
        record: whole_record(site, targets),
        ..Shown::of(action, targets, &revision, outcome, question)
    })
}

fn shown_of_session(site: &Site, session: &str) -> Option<Shown> {
    let at = file(site, "shown", session)?;
    let shown = Shown::from_json(&read(&at)?)?;
    shown.stands(clock::epoch_now()).then_some(shown)
}

fn used_of(site: &Site, session: &str) -> Option<Value> {
    file(site, "used", session).and_then(|p| read(&p))
}

fn leave_pass(
    site: &Site,
    session: &str,
    shown: &Shown,
    said: &str,
    transcript: &str,
    from_app: bool,
) -> Result<(), String> {
    let at = file(site, "pass", session)
        .ok_or_else(|| "this project's records have no place for a signing pass".to_owned())?;
    write_json(
        &at,
        &json!({
            "digest": shown.digest,
            "until": clock::epoch_now() + WAITS,
            "said": said,
            "at": clock::epoch_now(),
            "action": shown.action,
            "targets": shown.targets,
            "revision": shown.revision,
            "outcome": shown.outcome,
            "transcript": transcript,
            "app": from_app,
        }),
    )
}

fn repeated(site: &Site, session: &str, said: &str, digest: &str) -> bool {
    let Some(used) = used_of(site, session) else {
        return false;
    };
    used.get("said").and_then(Value::as_str) == Some(said)
        && used.get("digest").and_then(Value::as_str) == Some(digest)
}

fn asked_last(wrote: Option<&str>, question: &str) -> bool {
    wrote.is_some_and(|w| owner_words::puts(w, question))
}

fn take_yes(
    site: &Site,
    session: &str,
    said: &str,
    person_line: Option<bool>,
    wrote: Option<&str>,
    transcript: &str,
    from_app: bool,
) -> bool {
    let Some(shown) = shown_of_session(site, session) else {
        return false;
    };
    if owner_words::answers(said, "sign") != Some(true) {
        return false;
    }
    if !asked_last(wrote, &shown.question) {
        return false;
    }
    if repeated(site, session, said, &shown.digest) {
        return false;
    }
    let revision = current_revision(site, &shown.targets);
    if revision != shown.revision || whole_record(site, &shown.targets) != shown.record {
        return false;
    }
    // The host writes the person's line after this hook. A pass left now is used only when
    // that record later holds the yes as their line. The app writes the line first.
    if from_app && person_line != Some(true) {
        return false;
    }
    leave_pass(site, session, &shown, said, transcript, from_app).is_ok()
}

fn person_said(pass: &Value) -> bool {
    if pass.get("app").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    let transcript = pass
        .get("transcript")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if transcript.is_empty() {
        return false;
    }
    let said = pass.get("said").and_then(Value::as_str).unwrap_or_default();
    let at = pass.get("at").and_then(Value::as_i64).unwrap_or(0);
    owner_request::person_line(Path::new(transcript), &Heard::kept(at, said)) == Some(true)
}

/// Hear a prompt: when signing is on and the message is the person's yes to the shown act,
/// leave a pass. Signing off does nothing. The host is told when it can carry the words.
#[must_use]
pub fn on_prompt(
    site: &Site,
    host: &str,
    hook: &str,
    session: &str,
    transcript: &str,
    prompt: &str,
) -> Option<String> {
    if !person::signing_on() {
        return None;
    }
    if session.is_empty() || !owner_request::person_prompt(host, hook, prompt) {
        return None;
    }
    let said = nightshift_domain::owner_request::words_of(prompt)?;
    let session = conversation_key(session);
    let shown = shown_of_session(site, &session)?;
    let at = clock::epoch_now();
    let heard = Heard::kept(at, said);
    let record = Path::new(transcript);
    let person_line = if transcript.is_empty() {
        None
    } else {
        owner_request::person_line(record, &heard)
    };
    let wrote = if transcript.is_empty() {
        None
    } else {
        owner_request::agent_wrote_since(
            record,
            Since {
                at: shown.at,
                record: 0,
            },
        )
    };
    let _held = hold(site);
    if !take_yes(
        site,
        &session,
        said,
        person_line,
        wrote.as_deref(),
        transcript,
        false,
    ) {
        return None;
    }
    let told = hook_io::context(host, "UserPromptSubmit", BOUND);
    (!told.is_empty()).then_some(told)
}

/// Hear a message of the app's own chat. A yes counts only when the send was the person's.
pub fn on_app_message(
    site: &Site,
    session: &str,
    said: &str,
    by_person: bool,
    wrote: Option<&str>,
) {
    if !person::signing_on() || !by_person {
        return;
    }
    let session = conversation_key(session);
    if session.is_empty() {
        return;
    }
    let _held = hold(site);
    let _ = take_yes(site, &session, said, Some(true), wrote, "", true);
}

/// Whether a standing pass matches `req` and the record as it stands. The pass is not used up.
/// A host pass counts only when that host's record holds the yes as the person's line.
#[must_use]
pub fn peek(site: &Site, session: &str, req: &ActionRequest) -> bool {
    if !person::signing_on() {
        return false;
    }
    let session = conversation_key(session);
    if session.is_empty() {
        return false;
    }
    let Some(at) = file(site, "pass", &session) else {
        return false;
    };
    let Some(pass) = read(&at) else {
        return false;
    };
    let until = pass.get("until").and_then(Value::as_i64).unwrap_or(0);
    if clock::epoch_now() > until {
        return false;
    }
    if !person_said(&pass) {
        return false;
    }
    let revision = current_revision(site, &req.targets);
    pass.get("digest").and_then(Value::as_str)
        == Some(digest_of(&req.action, &req.targets, &revision, &req.outcome).as_str())
        && pass.get("action").and_then(Value::as_str) == Some(req.action.as_str())
        && pass.get("outcome").and_then(Value::as_str) == Some(req.outcome.as_str())
        && pass.get("revision").and_then(Value::as_str) == Some(revision.as_str())
}

/// Use up the pass of `session` that matches `req`, after the act was saved. `true` when it matched.
#[must_use]
pub fn consume_in(site: &Site, session: &str, req: &ActionRequest) -> bool {
    if !peek(site, session, req) {
        return false;
    }
    let session = conversation_key(session);
    let _held = hold(site);
    if !peek(site, &session, req) {
        return false;
    }
    if let Some(pass) = file(site, "pass", &session).and_then(|p| read(&p)) {
        if let Some(used) = file(site, "used", &session) {
            if let Err(e) = write_json(
                &used,
                &json!({
                    "digest": pass.get("digest"),
                    "said": pass.get("said"),
                    "at": clock::epoch_now(),
                }),
            ) {
                eprintln!("nightshift: the used signing pass was not kept: {e}");
            }
        }
    }
    if let Some(at) = file(site, "pass", &session) {
        drop_file(&at);
    }
    if let Some(at) = file(site, "shown", &session) {
        drop_file(&at);
    }
    true
}
