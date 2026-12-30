//! An agent's folder and its record: claimed for it, written, and gone on with.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::Path;

use crate::crew::agents;
use crate::crew::cast;
use crate::crew::resources;
use crate::crew::worker;
use crate::host::allowance;
use crate::system::lock::PidLock;
use nightshift_domain::agent_line;
use nightshift_domain::layout::AGENT_RECORD;
use nightshift_domain::leaving::Why;
use nightshift_domain::shift_records::{agent_name, AgentRole};

use super::worktrees::remove;
use super::{ok, Agent, AGENT_ROLE};

/// How many times the site lock is tried, 0.2 seconds apart, before a start is refused.
pub(super) const LOCK_TRIES: u32 = 150;

/// An ended agent with work is resumed in place: its ending and stop order lifted, armed again.
pub(super) fn resume(h: &mut Agent, running: &str) -> Result<(), u8> {
    if h.site.is_live() {
        return Err(crate::verbs::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    let Some(rel) = nightshift_domain::layout::shift_dir(h.site.state(), &h.name) else {
        return Err(crate::verbs::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    };
    h.resume = true;
    let lock_dir = h
        .site
        .state()
        .root()
        .join(rel)
        .join(nightshift_domain::layout::RUNTIME_FOLDER)
        .join(".resume-lock");
    let Some(held) = PidLock::acquire(&lock_dir, 20) else {
        h.resume = false;
        return Err(crate::verbs::refuse(
            &format!("agent {} is being started by another command", h.words()),
            Some("check its status and try again"),
        ));
    };
    if h.site.is_live() {
        drop(held);
        h.resume = false;
        return Err(crate::verbs::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    h.before = ["ended", "stop", AGENT_RECORD, "follow-ups"]
        .iter()
        .filter_map(|key| h.site.path(key))
        .map(|file| worker::Before::of(&file))
        .collect();
    for key in ["ended", "stop"] {
        if let Some(p) = h.site.path(key) {
            remove(&p);
        }
    }
    let armed = h.site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        drop(held);
        h.before.iter().for_each(worker::Before::put_back);
        h.resume = false;
        return Err(crate::verbs::refuse(
            &format!("armed could not write {}", armed.display()),
            Some(&crate::verbs::write_again(&h.site)),
        ));
    }
    drop(held);
    Ok(())
}

/// Ends the work of the agent `name` when its worker crashed, which ended nothing, so its item can
/// go on.
fn close_abandoned(h: &Agent, name: &str) -> Result<(), u8> {
    if !agents::abandoned(&h.parent, name) {
        return Ok(());
    }
    let site = h.parent.for_shift(name);
    agents::left(&site, Why::Crashed, None);
    h.log(&agent_line::line(
        name,
        "ended without clocking out; the item is handed out again",
    ));
    if crate::shift::shift_end::end(&site, "its process ended early") {
        return Ok(());
    }
    Err(crate::verbs::refuse(
        &format!(
            "agent {} ended early and could not be closed",
            agent_line::words(name)
        ),
        Some("run ns doctor, then run this again"),
    ))
}

/// Write the agent's record, or take back everything when it cannot be.
fn write_record(h: &Agent) -> Result<(), u8> {
    let record = h.site.path(AGENT_RECORD).unwrap_or_default();
    let text = record_text(h);
    let written = record
        .parent()
        .is_some_and(|d| fs::create_dir_all(d).is_ok())
        && crate::system::write::replace(&record, &text).is_ok();
    if !written {
        h.undo();
        return Err(crate::verbs::refuse(
            &format!(
                "agent its record {} could not be written",
                h.site.name(AGENT_RECORD)
            ),
            Some(&crate::verbs::write_again(&h.site)),
        ));
    }
    Ok(())
}

/// The agent's folder, made or resumed, and its record written.
pub(super) fn claim(h: &mut Agent, legacy: &Path) -> Result<(), u8> {
    let running = "look at it with ns status; an agent still at work is left as it is";
    close_abandoned(h, &h.name)?;
    if let Some(before) = h.review().filter(|n| *n > 1) {
        // A review that crashed while the work changed is over; this one starts fresh.
        let earlier = agent_name(&h.shift(), AgentRole::Review(before - 1), &h.o.item);
        close_abandoned(h, &earlier)?;
    }
    if let Some((w, why)) = h.unreachable() {
        return Err(crate::verbs::refuse(
            &format!("worktree of {} cannot be reached, so what it holds is not known: {why}", h.words()),
            Some(&format!(
                "bring the disk or the folder back, then run this again; only when it was deleted for good, `git -C \"{}\" worktree remove \"{}\"` drops Git's record of it",
                w.checkout.display(),
                w.path.display()
            )),
        ));
    }
    let mut before = None;
    if h.spent() {
        match h.clear_spent() {
            Ok(()) => {
                before = Some(allowance::keep(&h.site));
                h.undo();
                ok(&format!(
                    "agent {} already done - it had ended with no work; its folder was cleared to start again",
                    h.words()
                ));
            }
            Err(why) => println!("warn worktree of {} is gone on with: {why}", h.words()),
        }
    }
    if let Some((what, back)) = h.astray() {
        return Err(crate::verbs::refuse(
            &format!("worktree {what}"),
            Some(&format!("put it there with `{back}`, then run this again")),
        ));
    }
    let exists = |p: &Path| p.is_named();
    if exists(&h.dir) || exists(legacy) {
        resume(h, running)?;
    }
    if !h.resume {
        if !h.o.follow_up.is_empty() {
            return Err(crate::verbs::refuse(
                &format!("agent {} has no work yet to follow up on", h.words()),
                Some("start it on the item without --follow-up first"),
            ));
        }
        make_agent_dir(h, running)?;
        if let Some(Err(e)) = before.map(|kept| allowance::put_back(&h.site, &kept)) {
            eprintln!(
                "start-agent: what {} had read of its allowance was not kept: {e}",
                h.words()
            );
        }
    }
    if h.keep_follow_up().is_err() {
        h.undo();
        return Err(crate::verbs::refuse(
            "agent the instruction could not be kept with its records",
            Some(&crate::verbs::write_again(&h.site)),
        ));
    }
    write_record(h)
}

/// Makes the agent's new folder; one another start made first is refused as `running`.
fn make_agent_dir(h: &Agent, running: &str) -> Result<(), u8> {
    if let Some(up) = h.dir.parent() {
        if fs::create_dir_all(up).is_err() {
            return Err(crate::verbs::refuse(
                &format!("agent its folder {} could not be made", up.display()),
                Some(&crate::verbs::write_again(&h.site)),
            ));
        }
    }
    let Err(e) = fs::create_dir(&h.dir) else {
        return Ok(());
    };
    if h.dir.is_named() {
        return Err(crate::verbs::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    Err(crate::verbs::refuse(
        &format!(
            "agent its folder {} could not be made: {e}",
            h.dir.display()
        ),
        Some(&crate::verbs::write_again(&h.site)),
    ))
}

/// The agent's record: its shift and item, its role when it is not the item's only Builder, the
/// seat it takes in a competition, its custom agent, and what it was given: the agent it runs on,
/// its character and skills, and the plan's words they came from.
fn record_text(h: &Agent) -> String {
    let mut text = format!(
        "parent={}\nitem={}\n",
        h.parent.selected_shift().unwrap_or_default(),
        h.o.item
    );
    let role = h.role.word();
    if role != AGENT_ROLE {
        text.push_str("role=");
        text.push_str(&role);
        text.push('\n');
    }
    if h.o.candidate > 0 || h.o.judge > 0 {
        // Who takes the seat, for the record of the item's competition.
        text.push_str("seat=");
        text.push_str(&h.who());
        text.push('\n');
    }
    if !h.o.custom.is_empty() {
        text.push_str("worker=");
        text.push_str(&h.o.custom);
        text.push('\n');
    }
    let runs_on = if h.o.custom.is_empty() {
        &h.o.host
    } else {
        &h.o.custom
    };
    for (field, value) in [
        (cast::HOST_FIELD, runs_on),
        (cast::CONNECTION_FIELD, &h.o.connection),
        (cast::MODEL_FIELD, &h.model),
        (cast::EFFORT_FIELD, &h.effort),
        (cast::ACTS_FIELD, &h.acts),
        (cast::PLACE_FIELD, &h.place),
    ] {
        if !value.is_empty() {
            nightshift_domain::put!(text, "{field}={value}\n");
        }
    }
    if let Some(index) = h.index {
        nightshift_domain::put!(text, "{}={index}\n", resources::INDEX_FIELD);
    }
    text.push_str(&agents::starter_lines());
    text
}
