//! The session-start hook. A conversation that owns the shift and was compacted or resumed gets a
//! `.context-reset` marker for the next clock-out block, so it carries the whole contract again, and
//! the contract and the gates themselves, with one line telling the model to reload the skill and its receipt. Every conversation in
//! the project, one that works a shift included, is told once, and again after a compaction, where
//! decisions and drafts are kept and how to record one, unless the project's `conversations.recordDecisions` is off. Every start puts the ready-made
//! catalog entries of a newer copy where the person's other agents read them, and has a shared event history take in the
//! project's signed actions and keys.

use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;

use crate::crew::agents;
use crate::crew::cast;
use crate::crew::subagent_work;
use crate::host::hook_io;
use crate::host::open_calls::Over;
use crate::host::pulse;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::receipt::receipts;
use crate::record::sharing;
use crate::rules::prefs;
use crate::shift::active;
use crate::shift::shift_records;

use super::Hook;

/// The project's setting that has conversations record decisions, by its block and its own name.
const BLOCK: &str = "conversations";
const SETTING: &str = "recordDecisions";

pub fn run(hook: &Hook) -> u8 {
    crate::rules::catalog::share_or_say(hook.plugin_root.as_deref());
    if let Some(site) = hook
        .workspace()
        .and_then(|workspace| Site::open(&workspace, None).ok())
    {
        sharing::share_whole_history(&site);
    }
    let line = [reloads(hook), records(hook)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
    Hook::say(&hook_io::context(hook.host, "SessionStart", &line));
    0
}

/// What the conversation that owns the shift is told after a compaction or a resume; `None` for any
/// other conversation or start.
fn reloads(hook: &Hook) -> Option<String> {
    let site = hook.at_work()?;
    if !site.path("armed").is_some_and(|a| a.holds_file()) {
        return None;
    }
    if !matches!(hook.input.source.as_str(), "compact" | "resume") {
        return None;
    }
    let session = &hook.input.session_id;
    let record = shift_records::session_line(&site, 1);
    if record.is_empty() || session.is_empty() || *session != record {
        return None;
    }
    // A conversation resumed runs in a new process: the calls and subagents of the last one are gone.
    if hook.input.source == "resume" {
        subagent_work::session_over(&site, session);
        super::cut_calls(hook, &site, Over::Session);
    }
    super::shortened(&site);
    let mut line = String::from(
        "nightshift: context was compacted — reload the nightshift skill and the active receipt under receipts/ before continuing.",
    );
    if let Some(item) = active::item(&site) {
        nightshift_domain::put!(
            line,
            " Receipts: one file per item under {}/; the current item is {item} → {}.md.",
            site.name("receipts"),
            receipts::base(&site, &item, None)
        );
    }
    if !agents::is_agent(&site) && pulse::hands_out(&site) {
        nightshift_domain::put!(line, " {}", pulse::STARTS_AGENTS);
    }
    line.push_str(&cast::reminder(&site));
    let contract = pulse::contract::notice(&site, session, hook.host);
    if !contract.is_empty() {
        nightshift_domain::put!(line, "\n{contract}");
    }
    Some(line)
}

/// What a conversation of the project is told about recording what the person decides in it. `None`
/// for one that has been told: a resumed or a forked one keeps the words it began with. `None` for a
/// subagent too, which no person talks to.
fn records(hook: &Hook) -> Option<String> {
    let has_been_told = matches!(hook.input.source.as_str(), "resume" | "fork");
    let session = &hook.input.session_id;
    if has_been_told || session.is_empty() || !hook.input.agent_id.is_empty() {
        return None;
    }
    let site = Site::open(&hook.workspace()?, None).ok()?;
    if site.path("decision-index").is_none() || site.path("drafts").is_none() {
        return None;
    }
    if prefs::pref_read_only(&site, BLOCK, SETTING) == "false" {
        return None;
    }
    let ns = plugin::ns_command(hook.plugin_root.as_deref());
    // A host that names no conversation to a command is told what to say it with.
    let conversation = if hook.adapter.names_conversation() {
        String::new()
    } else {
        format!(" --conversation {session}")
    };
    Some(format!(
        "nightshift: this project keeps the person's decisions, listed in {decisions}, and work for later as drafts, in {drafts}/. When the person decides something in this conversation that later work has to know, such as a choice between ways, a rule or a scope, record it with `{ns} decide record --title \"<what it is about>\" --decision \"<what they decided>\" --why \"<their reason>\" --rejected \"<what they turned down, and why>\"{conversation}`, and tell them so in one line. When they ask you to choose, add `--asked-to-choose`. Leave out a reason or a rejected way they did not give. When they put work off for later, write it with `{ns} draft new --title \"<the work>\" --text \"<what is to be done>\"`, and tell them so in one line. A bug you find and leave unfixed goes in the snag log: write it with `{ns} snag add \"<what is wrong>\" --evidence \"<where, and what shows it>\"{conversation}`, and tell them so in one line. Record what the person decided, never a suggestion of your own that they have not taken up. A question leaves no record, nor does a small step of the work in hand. While you work a shift, record what they decide about its work the same way, even about one item. While you plan with the person, their decisions and later work go in the plan's own records, and a bug still in the snag log.",
        decisions = site.name("decision-index"),
        drafts = site.name("drafts"),
    ))
}
