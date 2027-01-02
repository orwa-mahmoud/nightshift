//! Waking a conversation where it is open in Codex. Codex starts a turn in it for a message put in
//! its queue. The conversation counts as woken only once it works on the shift; when it does not, the
//! message is taken back, so it starts nothing later beside whoever goes on with the shift.

use std::path::Path;
use std::time::Duration;

use crate::host::codex_chat;
use crate::host::limits::{self, CodexTurn};
use crate::rules::owner_request;
use crate::shift::idle;
use crate::shift::progress;
use crate::shift::shift_records;
use crate::shift::watch;
use crate::system::agent_records;
use crate::system::clock;
use nightshift_domain::progress::Snapshot;

use super::watched::Watch;

/// How often a woken conversation is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// How long Codex may take to begin a turn, in seconds: it takes a few in an idle conversation.
const BEGINS_WITHIN: u64 = 60;

/// What came of waking a conversation.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Woken {
    GoesOn,
    /// The watch ended meanwhile.
    Cut,
    /// It did not go on with the shift, and why.
    Silent(String),
}

/// Whether nobody is to be woken any more: the shift was stopped or disarmed, or this watchman
/// replaced.
fn is_cut(w: &Watch) -> bool {
    w.exists("stop") || !w.exists("armed") || !watch::holds(&w.pidfile)
}

fn begins_within() -> Duration {
    let seconds = crate::system::env::var("NIGHTSHIFT_WAKE_WITHIN")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(BEGINS_WITHIN);
    Duration::from_secs(seconds)
}

/// Whether the turn in `rollout` wrote nothing for the idle window.
pub(super) fn is_stuck(w: &Watch, rollout: &Path) -> bool {
    let quiet = crate::system::fs::modified(agent_records::kept(rollout));
    let window = u64::try_from(idle::window(&w.site) * 60).unwrap_or(u64::MAX);
    quiet
        .and_then(|at| crate::system::clock::age(at).ok())
        .is_some_and(|quiet| quiet.as_secs() >= window)
}

/// Take `message` back, which began no turn in `chat`, and say why the conversation was silent;
/// `None` when a turn took it at the last moment.
fn give_up(chat: &str, message: &str) -> Option<String> {
    let waited = "Codex began no turn in it";
    match codex_chat::withdraw(chat, message) {
        Ok(0) => None,
        Ok(_) => Some(waited.to_owned()),
        Err(e) => Some(format!(
            "{waited}, and the message to it could not be taken back: {e}"
        )),
    }
}

/// Why `chat` was silent once the time to begin a turn has passed; `None` when a turn took `message`
/// at the last moment. `is_taken` says that one was already given that time again.
fn overdue(chat: &str, message: &str, is_taken: bool) -> Option<String> {
    if is_taken {
        Some("Codex took the message and began no turn".to_owned())
    } else {
        give_up(chat, message)
    }
}

/// Whether the shift moved since `before`, or since the message was `asked` for.
fn has_moved(w: &Watch, before: &Snapshot, asked: i64) -> bool {
    w.plain("ended")
        || w.all_done()
        || shift_records::pulse_epoch(&w.site).is_some_and(|at| at > asked)
        || watch::moved_itself(&w.site, before)
}

/// What a turn that began says of the conversation; `None` while it says nothing yet.
fn answer_of(w: &Watch, turn: &CodexTurn, rollout: &Path) -> Option<Woken> {
    let silent = match turn {
        CodexTurn::Works => return Some(Woken::GoesOn),
        CodexTurn::Ended(error) if error.is_empty() => {
            "its turn ended without going on with the shift".to_owned()
        }
        CodexTurn::Ended(error) => format!("its turn ended on an error ({error})"),
        CodexTurn::Began if is_stuck(w, rollout) => "its turn stands still".to_owned(),
        CodexTurn::Began | CodexTurn::Waited => return None,
    };
    Some(Woken::Silent(silent))
}

/// Take `message` back from `chat` once nobody is to be woken any more, when no turn took it.
fn cut_off(chat: &str, message: &str, turn: &CodexTurn) -> Woken {
    let left = (*turn == CodexTurn::Waited)
        .then(|| give_up(chat, message))
        .flatten();
    if let Some(why) = left {
        super::watched::detail(&format!("watchman: {why}"));
    }
    Woken::Cut
}

/// Put `words` in the queue of `chat`, which is open in Codex, and wait until it works on the shift
/// or is known not to.
pub(super) fn wake(w: &Watch, chat: &str, words: &str) -> Woken {
    let Some(rollout) = codex_chat::rollout(chat) else {
        return Woken::Silent("Codex keeps no record of it".to_owned());
    };
    let before = progress::read(&w.site).snapshot;
    let from = match agent_records::length(&rollout) {
        Ok(length) => length,
        Err(why) => return Woken::Silent(format!("Codex's record of it cannot be read: {why}")),
    };
    let asked = clock::epoch_now();
    let message = format!("{} {words}", owner_request::WATCHMAN);
    if let Err(why) = codex_chat::queue(chat, &message) {
        return Woken::Silent(why);
    }
    let mut until = crate::system::clock::instant() + begins_within();
    let mut is_taken = false;
    loop {
        crate::system::clock::sleep(LOOK);
        let turn = limits::codex_turn_since(&rollout, from);
        if is_cut(w) {
            return cut_off(chat, &message, &turn);
        }
        if has_moved(w, &before, asked) {
            return Woken::GoesOn;
        }
        if let Some(answer) = answer_of(w, &turn, &rollout) {
            return answer;
        }
        if turn != CodexTurn::Waited || crate::system::clock::instant() < until {
            continue;
        }
        if let Some(why) = overdue(chat, &message, is_taken) {
            return Woken::Silent(why);
        }
        is_taken = true;
        until = crate::system::clock::instant() + begins_within();
    }
}
