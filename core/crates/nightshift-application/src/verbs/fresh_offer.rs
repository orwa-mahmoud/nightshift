//! The fresh-session offer a host's own hooks show the owner: one record for each conversation,
//! the Start line they paste, and whether this conversation may start a shift yet.

use crate::system::fs;
use std::path::PathBuf;

use nightshift_domain::layout;
use nightshift_domain::owner_request::after_start;
use nightshift_domain::punch::{count_boxes, shift_name};

use crate::casting::Casting;
use crate::checkout::work_target;
use crate::crew::cast;
use crate::host::hook_io;
use crate::host::host_adapter::{self, HooksState};
use crate::host::hosts;
use crate::installed::plugin;
use crate::planning::plans;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::shift_records;
use crate::verbs::start_shift::goes_on_with;
use nightshift_domain::assignment_places::{Misread, Place};

use super::fresh_session::{ChosenAgent, ChosenBy, Measured};

/// What this conversation has already been shown of the offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The owner has not been shown the offer here.
    None,
    /// The owner has the offer, and has not yet sent Start again to stay.
    Offered,
    /// The owner sent Start again, so this conversation stays.
    Stay,
}

/// Whether `host`'s hooks show the offer themselves, and this copy's hooks are running.
#[must_use]
pub(crate) fn holds(host: &str) -> bool {
    let Some(adapter) = host_adapter::for_host(host) else {
        return false;
    };
    if !adapter.shows_offer_itself() {
        return false;
    }
    plugin::root().is_some_and(|root| host_adapter::hooks_state(host, &root) == HooksState::On)
}

/// Whether this start is a revival, which goes through as today.
#[must_use]
pub(crate) fn revival() -> bool {
    crate::system::env::var("NIGHTSHIFT_REVIVAL").as_deref() == Ok("1")
}

/// The conversation this command runs in, when its host names one.
#[must_use]
pub(crate) fn conversation_of(host: &str) -> Option<String> {
    host_adapter::for_host(host).and_then(host_adapter::HostAdapter::conversation)
}

/// What `site` holds of the offer for `conversation`.
#[must_use]
pub(crate) fn shown(site: &Site, conversation: &str) -> Shown {
    let Some(path) = record_path(site, conversation) else {
        return Shown::None;
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Shown::None;
    };
    match text.lines().next().unwrap_or("").trim() {
        "stay" => Shown::Stay,
        "offered" => Shown::Offered,
        _ => Shown::None,
    }
}

/// The Start line kept with the offer, when one was kept.
#[must_use]
pub(crate) fn kept_paste(site: &Site, conversation: &str) -> Option<String> {
    let path = record_path(site, conversation)?;
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("paste=").map(str::to_owned))
        .filter(|p| !p.is_empty())
}

/// Keep that the owner was shown the offer in `conversation`, with the Start line `paste`.
pub(crate) fn record_offered(site: &Site, conversation: &str, paste: &str) {
    write_record(site, conversation, "offered", paste);
}

/// Keep that the owner sent Start again in `conversation`, so this conversation stays.
pub(crate) fn record_stay(site: &Site, conversation: &str, paste: &str) {
    write_record(site, conversation, "stay", paste);
}

/// The refusal of a start in a conversation that has the offer and has not stayed.
#[must_use]
pub(crate) fn refuse_until_stay() -> u8 {
    super::refuse(
        "offer the owner has the fresh-session offer, and this conversation has not stayed",
        Some(
            "wait until the owner sends Start again to stay here, or they start it in a new chat; \
             nothing starts here until then",
        ),
    )
}

/// The offer the owner reads for a typed Start, when this conversation is above the threshold and
/// work is open to start. `None` when the hook should let the prompt through.
#[must_use]
pub(crate) fn typed_start(host: &str, site: &Site, session: &str, prompt: &str) -> Option<String> {
    if revival() || session.is_empty() || site.is_live() {
        return None;
    }
    if !host_adapter::for_host(host).is_some_and(host_adapter::HostAdapter::shows_offer_itself) {
        return None;
    }
    if hosts::field(host, "PROMPT_BLOCK")
        .unwrap_or_default()
        .is_empty()
    {
        return None;
    }
    after_start(prompt)?;
    match shown(site, session) {
        Shown::Stay => None,
        Shown::Offered => {
            let paste = kept_paste(site, session).unwrap_or_else(|| paste_of_prompt(host, prompt));
            record_stay(site, session, &paste);
            None
        }
        Shown::None => {
            let work = work_for(site, prompt)?;
            let measured = Measured::read_of(host, &work.site, session).filter(Measured::is_above)?;
            let agent = agent_of(&work.site, &work.text, host);
            let works_in = work_target::work_target(&work.site)
                .unwrap_or_else(|_| work.site.workspace().to_path_buf());
            let offer = measured
                .offer(&[work.site.for_start("")], agent.as_ref(), &works_in)
                .ok()?;
            let paste = paste_of_prompt(host, prompt);
            let text = offer.for_owner(&paste);
            record_offered(site, session, &paste);
            Some(text)
        }
    }
}

/// The owner-facing offer after `start-shift` stopped for it, and what the model is told.
#[must_use]
pub(crate) fn after_stop(
    host: &str,
    site: &Site,
    session: &str,
    command: &str,
    output: &str,
    exit: &str,
) -> Option<(String, String)> {
    if !host_adapter::for_host(host).is_some_and(host_adapter::HostAdapter::shows_offer_itself) {
        return None;
    }
    if session.is_empty() || !is_start_shift(command) || !stopped_for_offer(output, exit) {
        return None;
    }
    let paste = kept_paste(site, session).unwrap_or_else(|| paste_of_command(host, command));
    let work = work_of_command(site, command)?;
    let measured = Measured::read_of(host, &work.site, session).filter(Measured::is_above)?;
    let text = owner_from_start(host, &work, &measured, &paste)?;
    if shown(site, session) == Shown::None {
        record_offered(site, session, &paste);
    }
    let model = "nightshift: the owner has the fresh-session offer, in the words above. Wait for \
                 their answer. Do not run start-shift until they send Start again to stay here, or \
                 they start it in a new chat."
        .to_owned();
    Some((text, model))
}

/// The owner-facing offer for `work`.
fn owner_from_start(host: &str, work: &Work, measured: &Measured, paste: &str) -> Option<String> {
    let agent = agent_of(&work.site, &work.text, host);
    let works_in =
        work_target::work_target(&work.site).unwrap_or_else(|_| work.site.workspace().to_path_buf());
    let offer = measured
        .offer(&[work.site.for_start("")], agent.as_ref(), &works_in)
        .ok()?;
    Some(offer.for_owner(paste))
}

/// Whether `command` runs `start-shift`.
fn is_start_shift(command: &str) -> bool {
    command.split_whitespace().any(|word| {
        word == "start-shift" || word.ends_with("/start-shift") || word.ends_with("\\start-shift")
    })
}

/// Whether `start-shift` stopped for the owner: exit 3, or the offer lines when the host gives no
/// exit status.
fn stopped_for_offer(output: &str, exit: &str) -> bool {
    if exit == "3" {
        return true;
    }
    output.contains("ok conversation-size ")
        && output.contains("before anything else")
        && output.contains("ok next ")
}

/// The work a typed Start would start, when that is one plan or one paused shift.
struct Work {
    site: Site,
    text: String,
}

fn work_for(site: &Site, prompt: &str) -> Option<Work> {
    let rest = after_start(prompt).unwrap_or("").trim();
    if rest.is_empty() {
        return unique_open_work(site);
    }
    named_work(site, rest).or_else(|| {
        rest.split_whitespace()
            .next()
            .and_then(|first| named_work(site, first))
    })
}

fn named_work(site: &Site, name: &str) -> Option<Work> {
    if let Some(plan) = plans::find(site, name) {
        return waiting_work(site, &plan);
    }
    if let Some(work) = open_shift(site, name) {
        return Some(work);
    }
    let mut found = Vec::new();
    for run in layout::shifts(site.state()) {
        if site.layout().agent_field(&run, "parent").is_some() {
            continue;
        }
        let Some(work) = open_shift(site, &run) else {
            continue;
        };
        let title = shift_name(&work.text);
        if plans::was(site, &run, &title, name).is_some() {
            found.push(work);
        }
    }
    (found.len() == 1).then(|| found.pop()).flatten()
}

fn waiting_work(site: &Site, plan: &plans::Waiting) -> Option<Work> {
    let text = crate::shift::punch_file::read(&plan.list(site)).ok()?;
    (count_boxes(&text, ' ') > 0).then_some(Work {
        site: site.for_waiting(&plan.key, &plan.dir),
        text,
    })
}

fn open_shift(site: &Site, name: &str) -> Option<Work> {
    if site.layout().agent_field(name, "parent").is_some() {
        return None;
    }
    let shift = site.for_shift(name);
    if shift.is_live()
        || shift
            .path("ended")
            .is_some_and(|ended| is_plain_file(&ended))
    {
        return None;
    }
    let path = shift.path("punch-list").filter(|p| is_plain_file(p))?;
    let text = crate::shift::punch_file::read(&path).ok()?;
    (count_boxes(&text, ' ') > 0).then_some(Work { site: shift, text })
}

fn unique_open_work(site: &Site) -> Option<Work> {
    let mut found = Vec::new();
    for plan in plans::waiting(site) {
        if let Some(work) = waiting_work(site, &plan) {
            found.push(work);
        }
    }
    for name in layout::shifts(site.state()) {
        if let Some(work) = open_shift(site, &name) {
            found.push(work);
        }
    }
    (found.len() == 1).then(|| found.pop()).flatten()
}

fn work_of_command(site: &Site, command: &str) -> Option<Work> {
    if let Some(name) = flag_value(command, "--plan") {
        return named_work(site, &name);
    }
    let name = flag_value(command, "--shift")?;
    named_work(site, &name)
}

fn flag_value(command: &str, flag: &str) -> Option<String> {
    let mut words = command.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if word == flag {
            return take_value(&mut words);
        }
        if let Some(value) = word.strip_prefix(&format!("{flag}=")) {
            return Some(unquote(value));
        }
    }
    None
}

fn take_value<'a, I>(words: &mut std::iter::Peekable<I>) -> Option<String>
where
    I: Iterator<Item = &'a str>,
{
    let first = words.next()?;
    if let Some(rest) = first.strip_prefix('"') {
        if let Some(done) = rest.strip_suffix('"') {
            return Some(done.to_owned());
        }
        let mut value = rest.to_owned();
        for word in words.by_ref() {
            value.push(' ');
            if let Some(done) = word.strip_suffix('"') {
                value.push_str(done);
                return Some(value);
            }
            value.push_str(word);
        }
        return Some(value);
    }
    Some(unquote(first))
}

fn unquote(value: &str) -> String {
    value.trim_matches('"').to_owned()
}

fn agent_of(site: &Site, text: &str, host: &str) -> Option<ChosenAgent> {
    let (placed, misread) = cast::places_in(site, text);
    if misread.iter().any(Misread::is_coordinators) {
        return None;
    }
    let ran = shift_records::coordinator_seat(site);
    let has_line = placed
        .iter()
        .any(|p| p.place == Place::Coordinator && !p.lines.is_empty());
    if !has_line {
        let ran_here = ran.filter(|seat| seat.host == host)?;
        return ChosenAgent::on(ran_here, ChosenBy::Record, host);
    }
    let casting = Casting::of(site).ok()?;
    let said = casting.coordinator(&placed, None).ok()?.assignment();
    let seat = goes_on_with(said.seat.clone(), ran);
    Some(ChosenAgent {
        by: ChosenBy::MainLine,
        said: nightshift_domain::assignment::Assignment { seat, ..said },
    })
}

fn paste_of_prompt(host: &str, prompt: &str) -> String {
    let trimmed = prompt.trim();
    if after_start(trimmed).is_some() {
        let start = hosts::typed_skill(host, "start");
        let rest = after_start(trimmed).unwrap_or("");
        if rest.is_empty() {
            start
        } else {
            format!("{start} {rest}")
        }
    } else {
        hosts::typed_skill(host, "start")
    }
}

fn paste_of_command(host: &str, command: &str) -> String {
    let start = hosts::typed_skill(host, "start");
    if let Some(plan) = flag_value(command, "--plan") {
        let mut line = format!("{start} {plan}");
        if let Some(branch) = flag_value(command, "--branch") {
            line.push_str(&format!(" --branch {branch}"));
        }
        return line;
    }
    if let Some(shift) = flag_value(command, "--shift") {
        return format!("{start} {shift}");
    }
    start
}

fn record_path(site: &Site, conversation: &str) -> Option<PathBuf> {
    let id = safe_id(conversation)?;
    Some(
        site.state()
            .root()
            .join(nightshift_domain::layout::RUNTIME_FOLDER)
            .join("fresh-session")
            .join(id),
    )
}

fn safe_id(conversation: &str) -> Option<String> {
    let id: String = conversation
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (!id.is_empty()).then_some(id)
}

fn write_record(site: &Site, conversation: &str, state: &str, paste: &str) {
    let Some(path) = record_path(site, conversation) else {
        return;
    };
    if let Some(dir) = path.parent() {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!(
                "nightshift: the fresh-session offer was not recorded in {}: {e}",
                dir.display()
            );
            return;
        }
    }
    if let Err(e) = fs::write(&path, format!("{state}\npaste={paste}\n")) {
        eprintln!(
            "nightshift: the fresh-session offer was not recorded in {}: {e}",
            path.display()
        );
    }
}

/// The payload fields a pulse reads of the command that just ended.
#[must_use]
pub(crate) fn call_said(host: &str, raw: &str) -> (String, String, String) {
    let doc = serde_json::from_str(raw).unwrap_or_default();
    let command = hook_io::field(&doc, &hosts::field(host, "IN_COMMAND").unwrap_or_default());
    let output = hook_io::field(&doc, &hosts::field(host, "IN_OUTPUT").unwrap_or_default());
    let exit = hook_io::field(&doc, &hosts::field(host, "IN_EXIT").unwrap_or_default());
    (command, output, exit)
}

/// The conversation a hook names: the payload's, else the one the host puts in the environment.
#[must_use]
pub(crate) fn hook_conversation(host: &str, session: &str) -> String {
    if !session.is_empty() {
        return session.to_owned();
    }
    conversation_of(host).unwrap_or_default()
}
