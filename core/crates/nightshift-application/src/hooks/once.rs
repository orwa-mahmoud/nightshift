//! One Nightshift copy answers one Cursor event. Cursor also loads the Claude Code copy, so both
//! can fire for the same event. Cursor keeps no record that a copy's hooks will run, and a copy
//! seen earlier may be disabled, half installed or of another version, so neither copy steps
//! aside before the core starts. The first copy whose process is still answering claims the
//! event. The other waits for that copy's reply: it gives the same reply when the reply refuses
//! a tool call, a stop or a prompt, and prints nothing when the reply only adds words. A claim
//! whose process is gone without an answer is taken over, so a crash never leaves the guards
//! with no copy answering. A detached pulse claims nothing.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::host::hook_io;
use crate::host::hosts;
use crate::system::fs::{self, OnDisk as _};
use crate::system::process::{self, Alive};

use super::Hook;

/// How long a finished claim still names this event. The two copies of one event start within
/// this window; a later call with another id is a new one.
const SAME_EVENT: Duration = Duration::from_secs(30);

/// How long a claim is kept, longer than any host lets a hook run.
const KEPT_CLAIM: Duration = Duration::from_hours(1);

/// How long to wait for a claim record to become whole.
const RECORD_WHOLE: Duration = Duration::from_secs(1);

/// How often a waiting copy reads the claim again.
const WAIT_SLICE: Duration = Duration::from_millis(20);

/// Time kept so this copy can still answer before the host's hook limit.
const ANSWER_RESERVE: Duration = Duration::from_secs(1);

const FOLDER: &str = "nightshift-hook-once";
const WORKING: &str = "working";
const DONE: &str = "done";
const ADOPTS: &str = "ADOPTS_LEASE_FROM";
const PROJECT_ENV: &str = "PROJECT_ENV";
const HOOK_SECONDS: &str = "HOOK_SECONDS";
/// The conversation id both the Claude Code and the Cursor descriptors can read.
const CONVERSATION: &str = ".conversation_id // .session_id";

/// What this copy does with the event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turn {
    /// This copy does the work and records the reply.
    Own,
    /// This copy answers, and does not write the claim.
    Also,
    /// The copy that claimed the event has answered.
    Follow { code: u8, reply: String },
}

/// Claim `hook` for this copy, or follow the copy that already claimed it. A claim that cannot
/// be written still lets this copy work, so the guards stay answered.
#[must_use]
pub fn take(hook: &Hook, name: &str) -> Turn {
    if super::pulse::detached() || !overlap(hook) {
        return Turn::Own;
    }
    let Some(path) = claim_path(hook, name) else {
        return Turn::Own;
    };
    match claim(&path, hook) {
        Ok(turn) => turn,
        Err(e) => {
            eprintln!(
                "nightshift: this hook event was not claimed at {}: {e}",
                path.display()
            );
            Turn::Own
        }
    }
}

/// Record that this copy finished the event it claimed, with what it printed and its exit status.
pub fn done(hook: &Hook, name: &str, code: u8, reply: &str) {
    if super::pulse::detached() || !overlap(hook) {
        return;
    }
    let Some(path) = claim_path(hook, name) else {
        return;
    };
    if let Err(e) = crate::system::write::replace(&path, &format!("{DONE}\n{code}\n{reply}")) {
        eprintln!(
            "nightshift: the finished hook event was not recorded at {}: {e}",
            path.display()
        );
    }
    if let Some(folder) = path.parent() {
        forget_old(folder);
    }
}

/// Remove the claims in `folder` that name no event any more, so they never pile up. A copy still
/// answering an event has a claim younger than [`KEPT_CLAIM`].
fn forget_old(folder: &Path) {
    let now = crate::system::clock::epoch_now();
    for path in fs::paths_in(folder).unwrap_or_default() {
        let age = fs::written_at(&path).map_or(0, |at| now.saturating_sub(at));
        if u64::try_from(age).is_ok_and(|age| age > KEPT_CLAIM.as_secs()) {
            if let Err(e) = fs::remove_file(&path) {
                // The other copy of the event forgets the same claims.
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("nightshift: {} was not removed: {e}", path.display());
                }
            }
        }
    }
}

/// Whether a copy installed for `owner` may answer `host`. A Claude Code copy answers Cursor
/// when Cursor calls that copy, because Cursor also loads it. A copy installed for another host
/// still leaves.
#[must_use]
pub fn copy_may_answer(owner: &str, host: &str) -> bool {
    owner == hosts::ANY_HOST
        || owner == host
        || hosts::field(host, ADOPTS).as_deref() == Some(owner)
}

fn overlap(hook: &Hook) -> bool {
    let Some(root) = &hook.plugin_root else {
        return false;
    };
    let owner = hosts::installing_host(root);
    if owner == hosts::ANY_HOST {
        return false;
    }
    hosts::names().into_iter().any(|h| {
        let Some(from) = hosts::field(h, ADOPTS).filter(|f| !f.is_empty()) else {
            return false;
        };
        (owner == h || owner == from) && (hosts::env_names(h) || hook.host == h)
    }) || hook.adapter.session_host(&hook.input.transcript) != hook.host
}

fn claim_path(hook: &Hook, name: &str) -> Option<PathBuf> {
    let folder = crate::system::env::temp_dir().join(FOLDER);
    if let Err(e) = fs::create_dir_all(&folder) {
        eprintln!(
            "nightshift: the folder for hook claims {} was not made: {e}",
            folder.display()
        );
        return None;
    }
    let event = if hook.input.call.is_empty() {
        hook.input.raw.as_str()
    } else {
        hook.input.call.as_str()
    };
    let key = nightshift_domain::digest::sha256_hex(
        format!(
            "{}\n{}\n{}\n{}",
            place(hook),
            name,
            conversation(hook),
            event
        )
        .as_bytes(),
    );
    Some(folder.join(key))
}

/// The conversation id from the payload fields both descriptors can read.
fn conversation(hook: &Hook) -> String {
    let from_payload = serde_json::from_str::<serde_json::Value>(&hook.input.raw)
        .ok()
        .map_or_default(|doc| hook_io::field(&doc, CONVERSATION));
    if from_payload.is_empty() {
        hook.input.session_id.clone()
    } else {
        from_payload
    }
}

/// The project both copies of one event name, from the first project variable any host sets.
fn place(hook: &Hook) -> String {
    for host in hosts::names() {
        let Some(names) = hosts::field(host, PROJECT_ENV) else {
            continue;
        };
        for name in names.split_whitespace() {
            if let Ok(value) = crate::system::env::var(name) {
                if !value.is_empty() {
                    return value;
                }
            }
        }
    }
    hook.host_dir()
}

fn claim(path: &Path, hook: &Hook) -> io::Result<Turn> {
    match write_working(path) {
        Ok(()) => Ok(Turn::Own),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => follow_or_take(path, hook, 3),
        Err(e) => Err(e),
    }
}

fn write_working(path: &Path) -> io::Result<()> {
    let pid = crate::system::env::process_id().to_string();
    let start = process::start_time(&pid);
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let tmp = path.with_file_name(format!(
        "{name}.tmp.{pid}.{}",
        crate::record::ids::random_hex(6)
    ));
    crate::system::write::replace(&tmp, &format!("{WORKING}\n{pid}\n{start}\n"))?;
    let linked = fs::hard_link(&tmp, path);
    if let Err(e) = fs::remove_file(&tmp) {
        eprintln!("nightshift: {} was not removed: {e}", tmp.display());
    }
    linked
}

fn follow_or_take(path: &Path, hook: &Hook, left: u8) -> io::Result<Turn> {
    let began = crate::system::clock::instant();
    loop {
        let text = fs::read_to_string(path).unwrap_or_default();
        if let Some(turn) = turn_by(&text, path, hook, left, began) {
            return turn;
        }
        crate::system::clock::sleep(WAIT_SLICE);
    }
}

/// The turn that the record at `path`, whose text is `text`, gives a hook that `began` to look then;
/// `None` while it has to look again.
fn turn_by(
    text: &str,
    path: &Path,
    hook: &Hook,
    left: u8,
    began: std::time::Instant,
) -> Option<io::Result<Turn>> {
    if let Some(done) = finished(text) {
        return Some(if is_same_event(path) {
            Ok(done)
        } else {
            take_over(path, hook, left)
        });
    }
    let Some((pid, start)) = working(text) else {
        if !path.holds_file() {
            return Some(claim(path, hook));
        }
        let is_late = crate::system::clock::instant() >= began + RECORD_WHOLE;
        return is_late.then(|| take_over(path, hook, left));
    };
    if pid == crate::system::env::process_id().to_string() {
        return Some(Ok(Turn::Own));
    }
    if !matches!(process::recorded(&pid, &start), Alive::Yes) {
        return Some(take_over(path, hook, left));
    }
    wait_would_pass_limit(hook, began).then_some(Ok(Turn::Also))
}

/// Whether the record at `path` was written so lately that it is of the event at hand.
fn is_same_event(path: &Path) -> bool {
    let age = fs::written_at(path).map_or(0, |at| {
        crate::system::clock::epoch_now()
            .saturating_sub(at)
            .try_into()
            .unwrap_or(0)
    });
    age < SAME_EVENT.as_secs()
}

fn finished(text: &str) -> Option<Turn> {
    let rest = text.strip_prefix(DONE)?.strip_prefix('\n')?;
    let (code, reply) = rest.split_once('\n').unwrap_or((rest, ""));
    Some(Turn::Follow {
        code: code.parse().unwrap_or(0),
        reply: reply.to_owned(),
    })
}

fn working(text: &str) -> Option<(String, String)> {
    let mut lines = text.lines();
    if lines.next()? != WORKING {
        return None;
    }
    let pid = lines.next()?.to_owned();
    if pid.is_empty() {
        return None;
    }
    let start = lines.next().unwrap_or("").to_owned();
    Some((pid, start))
}

fn wait_would_pass_limit(hook: &Hook, began: std::time::Instant) -> bool {
    let Some(secs) = hosts::field(hook.host, HOOK_SECONDS).and_then(|s| s.parse::<u64>().ok())
    else {
        return false;
    };
    if secs == 0 {
        return false;
    }
    let limit = Duration::from_secs(secs);
    crate::system::clock::since(began) + ANSWER_RESERVE + WAIT_SLICE >= limit
}

fn take_over(path: &Path, hook: &Hook, left: u8) -> io::Result<Turn> {
    if left == 0 {
        return Ok(Turn::Also);
    }
    if path.holds_file() {
        fs::remove_file(path)?;
    }
    match write_working(path) {
        Ok(()) => Ok(Turn::Own),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => follow_or_take(path, hook, left - 1),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::{forget_old, KEPT_CLAIM};
    use std::fs;
    use std::time::SystemTime;

    #[test]
    fn a_claim_of_an_event_long_over_goes_and_one_still_answered_stays() {
        crate::connect(nightshift_infra::adapters());
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let (old, new) = (scratch.path().join("old"), scratch.path().join("new"));
        fs::write(&old, "done\n0\n").expect("the old claim");
        fs::write(&new, "working\n1\n").expect("the new claim");
        fs::File::options()
            .write(true)
            .open(&old)
            .expect("it opens")
            .set_modified(SystemTime::now() - KEPT_CLAIM - KEPT_CLAIM)
            .expect("its time is set");
        forget_old(scratch.path());
        assert!(!old.exists() && new.exists());
    }
}
