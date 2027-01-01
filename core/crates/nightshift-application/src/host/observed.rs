//! The commands a host reports an agent ran: each one recorded as an event when its post-tool hook
//! fires, read back for an item, listed on a page the item's receipt links when the owner asks for
//! one, and its output fetched from the session it ran in when someone asks for it. Output is never
//! copied into a record.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::events::Kind;
use nightshift_domain::gates::{asked, runs};
use nightshift_domain::hardhat_heredoc::reduce_heredocs_read_as_data;
use nightshift_domain::hardhat_powershell::without_here_strings;
use nightshift_domain::hardhat_text::only_reads;
use nightshift_domain::helpers::Ended;
use nightshift_domain::layout::WORKTREES_FOLDER;
use nightshift_domain::observed::{self, Observation, Outcome, Reported};
use nightshift_domain::shared_text::labels;
use nightshift_domain::shift_choices::{RAN_GATES, STARTED};
use serde_json::Value;

use crate::crew::helpers;
use crate::host::hook_io::field;
use crate::host::hosts;
use crate::project::site::Site;
use crate::receipt::receipt_files;
use crate::record::shared_text::Shared;
use crate::shift::shift_records::receipts;

/// Where a command ran, relative to the work it belongs to: below the shift's worktree when it
/// ran in one, else below the workspace; empty at the root, and the folder's own name for one
/// outside both, so no path of the person's computer is kept.
fn scope(site: &Site, cwd: &str) -> String {
    let cwd = Path::new(cwd);
    let inside = cwd
        .strip_prefix(site.state().root().join(WORKTREES_FOLDER))
        .ok()
        .map(|below| below.components().skip(1).collect::<std::path::PathBuf>())
        .or_else(|| {
            cwd.strip_prefix(site.workspace())
                .ok()
                .map(Path::to_path_buf)
        });
    match inside {
        Some(below) => crate::project::paths::shown(&below),
        None => cwd
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned()),
    }
}

/// Record the command a post-tool payload reports, for the item the session is working. A payload
/// that is not a shell command's, or a host that does not say what ran, records nothing. The
/// event's id is the host's own id for the call, so the same payload seen twice is one event.
pub fn record(site: &Site, host: &str, session: &str, payload: &str) {
    let Ok(doc) = serde_json::from_str::<Value>(payload) else {
        return;
    };
    let of = |name: &str| field(&doc, &hosts::field(host, name).unwrap_or_default());
    let tool = of("IN_TOOL");
    if tool.is_empty() || !hosts::listed(host, "SHELL_TOOLS", &tool) {
        return;
    }
    let command = of("IN_COMMAND");
    if command.trim().is_empty() {
        return;
    }
    let event = of("IN_EVENT");
    let output = [of("IN_OUTPUT"), of("IN_ERROR_OUTPUT")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let (output, exit_inside) = observed::opened(output);
    let (outcome, exit) = observed::outcome(&Reported {
        failure_event: hosts::listed(host, "FAILED_EVENTS", &event),
        success_event: hosts::listed(host, "SUCCESS_EVENTS", &event),
        interrupted: of("IN_INTERRUPTED") == "true",
        output: &output,
        exit: of("IN_EXIT").parse().ok().or(exit_inside),
    });
    // The whole command is known only here: what is kept to show is its first line.
    let listed = asked(&crate::shift::punch_file::text(site));
    // The receipt a command writes names gates and runs none.
    let typed = without_here_strings(&reduce_heredocs_read_as_data(&command));
    // A shared list names a gate's paths as shared records do.
    let placed = if listed.is_empty() {
        String::new()
    } else {
        Shared::of(site).paths(&typed)
    };
    let gates: Vec<Value> = listed
        .into_iter()
        .filter(|gate| runs(&typed, gate) || runs(&placed, gate))
        .map(Value::from)
        .collect();
    let call = of("IN_CALL");
    let seen = Observation {
        at: crate::system::clock::epoch_now(),
        tool,
        shown: observed::describe(&command),
        scope: scope(site, &of("IN_CWD")),
        outcome,
        exit,
        result: observed::summary(&output),
        call: call.clone(),
        session: session.to_owned(),
        failed_tests: observed::failed_tests(&output),
        bytes: output.len() as u64,
        looks: gates.is_empty() && only_reads(&command),
    };
    let item = crate::host::usage::active(site).unwrap_or_default();
    let mut data = seen.data();
    if !gates.is_empty() {
        data.insert(RAN_GATES.to_owned(), gates.into());
        data.insert(STARTED.to_owned(), true.into());
    }
    let note = crate::shift::events::Note {
        kind: Kind::Command,
        worker: session,
        item: &item,
        reason: &seen.shown,
        data,
    };
    let writer = crate::shift::events::writer(&format!("session-{session}"));
    let id = (!call.is_empty()).then(|| format!("command-{call}"));
    if let Err(e) = crate::shift::events::append_as(site, &writer, note, id) {
        eprintln!("nightshift: the command was not recorded for {writer}: {e}");
    }
    let left = helpers::Left {
        ended: match outcome {
            Outcome::Passed => Ended::Finished,
            Outcome::Failed => Ended::Failed,
            Outcome::Stopped | Outcome::Unknown => Ended::Unknown,
        },
        output: &output,
        took: of("IN_DURATION").parse().ok().map(|ms: i64| ms / 1000),
    };
    let ran = helpers::Call {
        id: &call,
        command: &command,
    };
    if let Err(e) = helpers::over(site, ran, left) {
        eprintln!("nightshift: the end of the agent this command asked was not recorded: {e}");
    }
}

fn sorted(events: &[nightshift_domain::events::Event], label: &str) -> Vec<Observation> {
    let mut found: Vec<Observation> = events
        .iter()
        .filter(|e| e.kind == Kind::Command && e.item == label)
        .filter_map(Observation::of)
        .collect();
    found.sort_by_key(|o| o.at);
    found
}

/// Every command an events folder holds, whatever item it names.
fn all(events: &[nightshift_domain::events::Event]) -> Vec<Observation> {
    events.iter().filter_map(Observation::of).collect()
}

/// The commands observed for the item `label`, in the order they ran: the shift's own, and those
/// of each agent that was given the item, whose whole work is that item.
#[must_use]
pub fn of_item(site: &Site, label: &str) -> Vec<Observation> {
    let mut found = sorted(&crate::shift::events::read(site).events, label);
    let punch = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    let id = nightshift_domain::punch::items(&punch)
        .into_iter()
        .find(|i| i.label == label)
        .map(|i| i.id)
        .filter(|id| !id.is_empty());
    if let (Some(id), Some(run)) = (id, site.selected_shift()) {
        for agent in crate::crew::agents::of(site, &run) {
            if site.layout().agent_field(&agent, "item").as_deref() == Some(id.as_str()) {
                found.extend(all(
                    &crate::shift::events::read(&site.for_shift(&agent)).events
                ));
            }
        }
        found.sort_by_key(|o| o.at);
    }
    found
}

/// Every command the events folder `dir` holds, in the order they ran: an agent works one item.
#[must_use]
pub fn whole_folder(dir: &Path) -> Vec<Observation> {
    let mut found = all(&crate::shift::events::read_folder(dir).events);
    found.sort_by_key(|o| o.at);
    found
}

/// The commands the events folder `dir` holds for the item `label`, in the order they ran.
#[must_use]
pub fn in_folder(dir: &Path, label: &str) -> Vec<Observation> {
    sorted(&crate::shift::events::read_folder(dir).events, label)
}

/// The session that made the call `call`, by the events folder `dir`; `None` when no command
/// recorded there carries that id.
#[must_use]
pub fn session_of(dir: &Path, call: &str) -> Option<String> {
    crate::shift::events::read_folder(dir)
        .events
        .iter()
        .filter_map(Observation::of)
        .find(|o| !call.is_empty() && o.call == call)
        .map(|o| o.session)
}

/// The folder that remembers where each session's transcript is. It is the person's own, beside
/// what Nightshift installs for them, since a transcript's place names their home folder and is
/// no part of a record.
#[must_use]
pub fn transcripts() -> Option<PathBuf> {
    crate::installed::core_release::user_data().map(|d| d.join("sessions"))
}

/// A session id that is safe as a file name.
pub(crate) fn named(session: &str) -> bool {
    !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Remember where the session's transcript is, so its commands' output can be read later.
pub fn remember_transcript(session: &str, transcript: &str) {
    let (true, false, Some(dir)) = (named(session), transcript.is_empty(), transcripts()) else {
        return;
    };
    let file = dir.join(session);
    if fs::read_to_string(&file).is_ok_and(|held| held.trim_end() == transcript) {
        return;
    }
    let kept =
        fs::create_dir_all(&dir).and_then(|()| crate::system::write::replace(&file, transcript));
    if let Err(e) = kept {
        eprintln!(
            "nightshift: the transcript of {session} was not remembered in {}: {e}",
            file.display()
        );
    }
}

/// Whether the transcript of the session with the id `session` is remembered.
#[must_use]
pub fn remembered(session: &str) -> bool {
    named(session) && transcripts().is_some_and(|dir| dir.join(session).holds_file())
}

/// The remembered session that `session` is the id or the label of, and where its transcript was
/// last seen; `None` for one never remembered, and for a label two sessions have.
#[must_use]
pub fn transcript_named(session: &str) -> Option<(String, PathBuf)> {
    if !named(session) {
        return None;
    }
    let dir = transcripts()?;
    let id = if remembered(session) {
        session.to_owned()
    } else {
        let mut alike = fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
            .filter(|id| labels(session, id));
        alike.next().filter(|_| alike.next().is_none())?
    };
    let held = fs::read_to_string(dir.join(&id)).ok()?;
    let transcript = PathBuf::from(held.trim_end());
    (!transcript.as_os_str().is_empty()).then_some((id, transcript))
}

/// Where the transcript of `session`, by its id or its label, was last seen; `None` when it was
/// never remembered.
#[must_use]
pub fn transcript_of(session: &str) -> Option<PathBuf> {
    transcript_named(session).map(|(_, transcript)| transcript)
}

/// The text of the receipt at `receipt` to hold what was `seen` against. Where Git shares it, both
/// are told as a shared record tells them.
#[must_use]
pub fn beside(site: &Site, receipt: &Path, text: &str, seen: &mut [Observation]) -> String {
    let Some(mut shared) = Shared::at(site, receipt) else {
        return text.to_owned();
    };
    for one in seen {
        one.shown = shared.text(&one.shown);
        one.result = shared.text(&one.result);
        for name in one.failed_tests.iter_mut().flatten() {
            *name = shared.text(name);
        }
    }
    shared.text(text)
}

/// Whether the owner asked for a page of what ran beside each receipt.
#[must_use]
pub fn listed(site: &Site) -> bool {
    receipts(site, "evidence.commands") == "on"
}

/// List the item's observed commands on the page beside its receipt and link it at the receipt's
/// foot, when the owner asked for one. A list an earlier version wrote into the receipt goes either
/// way. A receipt that does not exist is left alone.
///
/// # Errors
/// The receipt is there and could not be read, or it or its page could not be written.
pub fn redraw(site: &Site, receipt: &Path, label: &str) -> std::io::Result<()> {
    if !receipt.holds_file() || fs::symlink_metadata(receipt)?.file_type().is_symlink() {
        return Ok(());
    }
    let text = fs::read_to_string(receipt)?;
    let page = if listed(site) {
        page(site, receipt, label, &text)
    } else {
        String::new()
    };
    let link = if page.is_empty() {
        String::new()
    } else {
        let folder = receipt_files::write_beside(receipt, observed::PAGE, page.as_bytes())?;
        observed::link(&folder)
    };
    let next = observed::redraw(&text, &link);
    if next == text {
        return Ok(());
    }
    receipt_files::rewrite_keeping_time(receipt, &next)
}

/// The page of what ran for the item `label`, whose receipt reads `text`; empty when nothing did.
fn page(site: &Site, receipt: &Path, label: &str, text: &str) -> String {
    let mut seen = of_item(site, label);
    let told = beside(site, receipt, text, &mut seen);
    let groups = observed::groups(&seen);
    let found = observed::discrepancies(&told, &groups);
    observed::page(&told, &groups, &found, &|at| {
        crate::system::clock::local_time(at, crate::system::clock::Precision::Minute)
            .unwrap_or_default()
    })
}

/// A part of what a command printed, fetched from the session it ran in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub text: String,
    /// Where this part starts in the whole output, in characters.
    pub offset: usize,
    /// How long the whole output is, in characters.
    pub total: usize,
    /// Whether the host itself cut the output short before it kept it.
    pub cut_by_host: bool,
}

/// The text a transcript line keeps as the result of the call `call`; `None` for any other line.
fn result_of(line: &Value, call: &str) -> Option<String> {
    let blocks = line.get("message")?.get("content")?.as_array()?;
    let block = blocks.iter().find(|b| {
        b.get("type").and_then(Value::as_str) == Some("tool_result")
            && b.get("tool_use_id").and_then(Value::as_str) == Some(call)
    })?;
    Some(match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    })
}

/// Up to `limit` characters, from `offset`, of what the command with the host's call id `call`
/// printed, read from the session `transcript`. `None` when the transcript is gone, is not one
/// this reads, or holds no result for that call: the output is then unavailable, not empty.
#[must_use]
pub fn output(transcript: &Path, call: &str, offset: usize, limit: usize) -> Option<Output> {
    if call.is_empty() || !crate::project::state_dir::is_plain_file(transcript) {
        return None;
    }
    let whole = crate::record::growing_file::first_to_last(transcript, |lines| {
        lines
            // Only a line that names the call is worth parsing: a session holds thousands of others.
            .filter(|line| line.contains(call))
            .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
            .find_map(|line| result_of(&line, call))
    })
    .ok()??;
    let total = whole.chars().count();
    Some(Output {
        text: whole.chars().skip(offset).take(limit).collect(),
        offset: offset.min(total),
        total,
        cut_by_host: whole.contains("characters truncated]"),
    })
}
