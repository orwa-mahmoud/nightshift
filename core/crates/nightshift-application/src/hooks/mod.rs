//! `ns hook <host> <hook> [payload]`: the one entry every host's hook manifest calls. The host's
//! wire format comes from its descriptor and its own behaviour from its adapter; the hooks here
//! decide and never name a host.

mod clock_out_gate;
mod hardhat;
mod once;
mod pre_compact;
mod prompt_expansion;
mod prompt_submit;
mod pulse;
mod rearm;
mod session_end;
mod session_start;
mod subagent_stop;

use crate::system::fs::OnDisk as _;
use std::cell::RefCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::host::hook_io::{self, HookInput};
use crate::host::hooks_seen;
use crate::host::host_adapter::{self, HostAdapter};
use crate::host::hosts;
use crate::host::open_calls;
use crate::host::turn;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::project::state_dir;
use crate::project::workspace;
use crate::project::workspace::WorkspaceError;
use nightshift_domain::state_kind::StateKind;

/// What a hook runs with: its host, the payload it read and the plugin copy answering.
pub struct Hook {
    pub host: &'static str,
    pub adapter: &'static dyn HostAdapter,
    pub input: HookInput,
    pub plugin_root: Option<PathBuf>,
}

impl Hook {
    /// The folder the host names for this hook, else the payload's, else the working one.
    pub fn host_dir(&self) -> String {
        hook_io::project_dir(self.host, &self.input)
    }

    /// The workspace the host's folder belongs to, following its link.
    pub fn workspace(&self) -> Option<PathBuf> {
        workspace::workspace_root(Path::new(&self.host_dir())).ok()
    }

    /// The workspace the host's folder belongs to, for a hook that can stop the work. `None` when its
    /// chosen records folder is not there or its link waits for the person: no shift can be at work
    /// there, so the work goes on, as in a project that has never used Nightshift. A link that cannot
    /// be read tells of no shift this conversation has either.
    ///
    /// # Errors
    /// A recovered worker cannot reach the records of its shift; the words say what is wrong and how
    /// to put it right.
    pub fn guarded(&self) -> Result<Option<PathBuf>, String> {
        match workspace::workspace_root(Path::new(&self.host_dir())) {
            Ok(root) => Ok(Some(root)),
            Err(e) if revival() => Err(e.to_string()),
            Err(WorkspaceError::Gone { .. } | WorkspaceError::Unaccepted { .. }) => Ok(None),
            Err(e) => {
                eprintln!("nightshift: {e}");
                Ok(None)
            }
        }
    }

    /// The workspace's site, resolved for this conversation's shift.
    pub fn site(&self, workspace: &Path) -> Option<Site> {
        Site::open(workspace, crate::verbs::named_shift())
            .ok()
            .map(|s| s.for_session(&self.input.session_id))
    }

    /// The site this hook has something to do in: one with a live shift or an open plan room, whose
    /// records this version reads. A recovered worker's hooks always look.
    pub fn at_work(&self) -> Option<Site> {
        let workspace = self.workspace()?;
        let unread = matches!(
            state_dir::kind(&workspace),
            StateKind::Malformed | StateKind::Future
        );
        if unread || !(revival() || live_or_planning(&workspace)) {
            return None;
        }
        self.site(&workspace)
    }

    /// Print a reply for the host, as one write.
    pub fn say(text: &str) {
        if text.is_empty() {
            return;
        }
        SAID.with(|said| said.borrow_mut().push_str(text));
        let mut out = std::io::stdout().lock();
        // A host that closed its end of the pipe has stopped listening; there is no one to tell.
        if out
            .write_all(text.as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            crate::system::env::exit(0);
        }
    }

    /// Drop what this hook has printed so far.
    fn forget_said() {
        SAID.with(|said| said.borrow_mut().clear());
    }

    /// What this hook has printed, and clear the record.
    fn said() -> String {
        SAID.with(|said| std::mem::take(&mut *said.borrow_mut()))
    }
}

thread_local! {
    static SAID: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A hook's entry point.
type Body = fn(&Hook) -> u8;

/// What a hook does in a project with no shift at work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Idle {
    /// It leaves before it reads its payload.
    Leaves,
    /// It lets the host stop, in the host's own words.
    Releases,
    /// It has something to do there too.
    Works,
    /// It works there on a host whose hooks show the fresh-session offer, and leaves on any other.
    Offers,
}

/// Every hook, by the name the manifests use.
const HOOKS: &[(&str, Body, Idle)] = &[
    ("clock-out-gate", clock_out_gate::run, Idle::Releases),
    ("hardhat", hardhat::run, Idle::Leaves),
    ("pre-compact", pre_compact::run, Idle::Leaves),
    ("prompt-expansion", prompt_expansion::run, Idle::Leaves),
    ("prompt-submit", prompt_submit::run, Idle::Works),
    ("pulse", pulse::run, Idle::Offers),
    ("session-end", session_end::run, Idle::Leaves),
    ("session-start", session_start::run, Idle::Works),
    ("subagent-stop", subagent_stop::run, Idle::Leaves),
];

fn word_ok(word: &str, extra: &[u8]) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || extra.contains(&b))
}

/// Whether a revival worker runs this hook: it always reads on.
pub fn revival() -> bool {
    crate::system::env::var("NIGHTSHIFT_REVIVAL").as_deref() == Ok("1")
}

/// The fast path every hook shares. Hosts fire every registered hook on every event; when the host
/// named the project and that site has no armed shift, leave before reading the payload. A stop
/// hook releases in the host's own words; any other stays silent. An open plan room holds whether
/// or not a shift is armed. Revival workers always read on.
fn cold(host: &str, stop: bool) -> bool {
    if revival() {
        return false;
    }
    let named = hosts::field(host, "PROJECT_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .find_map(|n| crate::system::env::var(n).ok().filter(|v| !v.is_empty()));
    let Some(dir) = named else {
        return false;
    };
    let dir = PathBuf::from(dir);
    if workspace::is_chosen(&dir) {
        return false;
    }
    let Ok(site) = Site::open(&dir, crate::verbs::named_shift()) else {
        return false;
    };
    if site.is_live() {
        return false;
    }
    if stop {
        return true;
    }
    !site.path("plan-room").is_some_and(|p| p.holds_file())
}

/// Whether the workspace has a live shift, or an open plan room, which holds whether or not a
/// shift is armed: the check every hook makes once the workspace is known.
pub fn live_or_planning(workspace: &Path) -> bool {
    Site::open(workspace, crate::verbs::named_shift())
        .is_ok_and(|site| site.path("plan-room").is_some_and(|p| p.holds_file()) || site.is_live())
}

/// The conversation that works `site` no longer holds all it was told: the next clock-out block carries
/// the whole message, and the contract and gates are given again.
fn shortened(site: &Site) {
    if let Some(reset) = site.path("context-reset") {
        if let Err(e) = crate::system::write::marker(&reset, "") {
            eprintln!("nightshift: {} was not written: {e}", reset.display());
        }
    }
    crate::host::pulse::contract::again(site);
}

/// `ns hook <host> <hook> [payload]`.
pub fn run(args: &[String]) -> u8 {
    let host_arg = args.first().map_or("", String::as_str);
    let hook_arg = args.get(1).map_or("", String::as_str);
    let host = word_ok(host_arg, b"0123456789-")
        .then(|| hosts::names().into_iter().find(|h| *h == host_arg))
        .flatten();
    let (Some(host), Some(adapter)) = (host, host.and_then(host_adapter::for_host)) else {
        eprintln!(
            "nightshift: hooks/run.sh has no host named \"{host_arg}\" (expected a file in hosts/)"
        );
        return 2;
    };
    let found = (word_ok(hook_arg, b"-") && hook_arg != "run")
        .then(|| HOOKS.iter().find(|(n, _, _)| *n == hook_arg))
        .flatten();
    let Some((_, body, idle)) = found else {
        eprintln!("nightshift: hooks/run.sh has no hook named \"{hook_arg}\" for {host_arg}");
        return 2;
    };
    let plugin_root = plugin::root();
    let owner = plugin_root.as_ref().map_or_else(
        || hosts::ANY_HOST.to_owned(),
        |root| hosts::installing_host(root),
    );
    let pass = || {
        if *idle == Idle::Releases {
            Hook::say(&hook_io::release(host));
        }
        0
    };
    if let Some(root) = &plugin_root {
        if !once::copy_may_answer(&owner, host) {
            return pass();
        }
        if let Err(e) = hooks_seen::note(host, &plugin::version(root, Some(host))) {
            eprintln!("nightshift: that {host} runs these hooks was not recorded: {e}");
        }
    }
    let works = match idle {
        Idle::Works => true,
        Idle::Offers => host_adapter::for_host(host).is_some_and(HostAdapter::shows_offer_itself),
        Idle::Leaves | Idle::Releases => false,
    };
    if !works && cold(host, *idle == Idle::Releases) {
        return pass();
    }
    let handed = pulse::detached_payload();
    let input = hook_io::read_input(
        host,
        handed
            .as_deref()
            .or_else(|| args.get(2).map(String::as_str)),
    );
    let hook = Hook {
        host,
        adapter,
        input,
        plugin_root,
    };
    if never_set_up(&hook) {
        return pass();
    }
    match once::take(&hook, hook_arg) {
        once::Turn::Follow { code, reply } => {
            if hook_io::holds_back(&reply) {
                Hook::say(&reply);
            }
            code
        }
        once::Turn::Own => {
            Hook::forget_said();
            let code = body(&hook);
            let printed = Hook::said();
            once::done(&hook, hook_arg, code, &printed);
            code
        }
        once::Turn::Also => body(&hook),
    }
}

/// Whether the host works in a folder that was never set up for Nightshift. No hook has anything to
/// guard or keep there, and none makes the folder Nightshift's state lives in.
fn never_set_up(hook: &Hook) -> bool {
    !revival()
        && hook
            .workspace()
            .is_some_and(|workspace| state_dir::kind(&workspace) == StateKind::Absent)
}

/// `plan-exit` or `start` when the owner's prompt is an exit command: its first word is
/// `/nightshift:plan-exit` or `/nightshift:start`, or the same name after `$`, the way Codex
/// mentions a skill. Anything else, the same words mid-sentence included, is not.
pub fn plan_room_exit_word(prompt: &str) -> Option<&'static str> {
    let first = prompt.replace('\r', "");
    let first = first.split_whitespace().next()?;
    match first {
        "/nightshift:plan-exit" | "$nightshift:plan-exit" => Some("plan-exit"),
        "/nightshift:start" | "$nightshift:start" => Some("start"),
        _ => None,
    }
}

/// What the conversation is told after the owner's command closed the room.
pub fn plan_room_left_context(word: &str) -> &'static str {
    if word == "start" {
        "nightshift: the owner left the plan room by starting the shift. Nothing is fenced any more."
    } else {
        "nightshift: the owner left the plan room. Nothing is fenced any more; to build the plan, promote it into the punch list and Start."
    }
}

/// The tool call the hook fired for: its id, and who makes it.
pub fn call(hook: &Hook) -> (&str, open_calls::Caller<'_>) {
    let who = open_calls::Caller {
        session: &hook.input.session_id,
        agent: &hook.input.agent_id,
    };
    (&hook.input.call, who)
}

/// Mark the calls of this conversation that are `over` without an end of their own. A record that
/// cannot be written is named on stderr and never stops the hook.
pub fn cut_calls(hook: &Hook, site: &Site, over: open_calls::Over<'_>) {
    if let Err(e) = open_calls::cut(site, &hook.input.session_id, over) {
        eprintln!("nightshift: the calls left open were not all marked: {e}");
    }
}

/// Record that the turn of `session` ended. A record that cannot be written is named on stderr and
/// never stops the hook.
pub fn end_turn(site: &Site, session: &str) {
    if let Err(e) = turn::ended(site, session) {
        eprintln!("nightshift: the end of this turn was not recorded: {e}");
    }
}

/// Record that this plugin copy answered a hook of this conversation. A record that cannot be
/// written is named on stderr and never stops the hook.
pub fn note_copy(hook: &Hook, site: &Site) {
    let Some(root) = &hook.plugin_root else {
        return;
    };
    if let Err(e) =
        crate::shift::shift_records::note_hook_copy(site, hook.host, &hook.input.session_id, root)
    {
        eprintln!("nightshift: the hook-copies record was not written: {e}");
    }
}

/// Keep what the owner wrote, which the hook `name` was handed, as the proof of a change of an
/// armed shift they may ask for.
pub fn hear(hook: &Hook, site: &Site, name: &str, said: &str) {
    use crate::rules::owner_request;
    if site.path("owner-requests").is_none() {
        return;
    }
    let talk = (
        hook.input.session_id.as_str(),
        hook.input.transcript.as_str(),
    );
    if let Err(e) = owner_request::hear(site, hook.host, name, talk, said) {
        eprintln!("nightshift: the owner's message was not kept, so it proves no change of the shift's rules or deadline: {e}");
    }
}

/// What the ownership protocol knows about this hook call: the host, the conversation, its
/// process where the host vouches for its ancestry, and a revival's nonce and generation.
pub fn caller(hook: &Hook, site: &Site) -> crate::host::ownership::Caller {
    let vouches = hosts::field(hook.host, "VOUCHES_ANCESTRY").as_deref() == Some("1");
    let (pid, start) = if vouches {
        crate::host::ownership::host_process(site, hook.host, revival())
    } else {
        (String::new(), String::new())
    };
    crate::host::ownership::Caller {
        host: hook.host.to_owned(),
        session: hook.input.session_id.clone(),
        transcript: hook.input.transcript.clone(),
        pid,
        start,
        nonce: crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default(),
        generation: crate::system::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default(),
        revival: revival(),
    }
}

/// Whether the call belongs to the shift of `site`: only its own conversation is held to its rules.
pub fn on_shift(hook: &Hook, site: &Site, probe: bool) -> bool {
    crate::host::ownership::is_shifts_own(site, &caller(hook, site), probe)
}

/// Whether the host process that runs this hook is the one that works a shift of `site`, for a call
/// that does not say which conversation makes it. A host that does not vouch for its ancestry
/// cannot tell.
pub fn in_shifts_process(hook: &Hook, site: &Site) -> bool {
    if hosts::field(hook.host, "VOUCHES_ANCESTRY").as_deref() != Some("1") {
        return false;
    }
    let Some(pid) = crate::system::process::ancestor(hook.host, crate::system::env::process_id())
    else {
        return false;
    };
    std::iter::once(site.clone())
        .chain(site.each_shift())
        .any(|one| crate::host::ownership::is_shifts_process(&one, &pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_leading_exit_command_leaves_the_room() {
        assert_eq!(plan_room_exit_word("/nightshift:start now"), Some("start"));
        assert_eq!(
            plan_room_exit_word("\n  $nightshift:plan-exit"),
            Some("plan-exit")
        );
        assert_eq!(plan_room_exit_word("please /nightshift:start"), None);
        assert_eq!(plan_room_exit_word(""), None);
    }
}
