//! How big the conversation Start runs in has grown, by its host's own record, and whether Start
//! offers a fresh session before anything else.

use std::fs;
use std::path::Path;

use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_places::Place;
use nightshift_domain::conversation_size::ConversationSize;
use nightshift_infra::cast;
use nightshift_infra::decisions::ParkNotice;
use nightshift_infra::host_adapter::{self, HostAdapter};
use nightshift_infra::rules_loader::{load, Strictness};
use nightshift_infra::site::Site;

use super::{Main, Verdicts};
use crate::casting::Casting;

/// The setting, as the verdict names it.
const SETTING: &str = "shift.freshSessionAboveTokens";
/// How many tokens the conversation may hold before Start offers a fresh session, when the rules
/// say nothing.
const DEFAULT_ABOVE_TOKENS: u64 = 150_000;
/// What tells Start to pass `start-shift` none of the conversation's choices, for a plan whose Main
/// line names the agent.
const PASS_NO_CHOICES: &str =
    "pass start-shift no --host, --model or --effort, so the plan's Main line chooses the agent";

impl Main<'_> {
    /// One line on the conversation's size, when its host's record gives one and nothing refused:
    /// above the owner's threshold, it tells Start what to offer before anything else.
    pub(super) fn conversation_size(&self, v: &Verdicts) {
        if v.refused {
            return;
        }
        let Some(size) =
            host_adapter::for_host(&self.o.host).and_then(HostAdapter::conversation_size)
        else {
            return;
        };
        let tokens = size.tokens;
        let threshold = fresh_session_above_tokens(&self.site);
        v.ok(&if threshold == 0 {
            format!(
                "conversation-size {tokens} tokens; {SETTING} is 0, so no fresh session is offered"
            )
        } else if tokens <= threshold {
            format!("conversation-size {tokens} tokens, within {SETTING} {threshold}")
        } else {
            format!(
                "conversation-size {tokens} tokens, above {SETTING} {threshold}: before anything else, {}",
                self.offer(&size)
            )
        });
    }

    /// A new chat when a worker in the background would stop at its first prompt, since nobody
    /// there can answer one; otherwise the background, on the agent the plan's Main line names when
    /// it names one. A Main agent on another host is offered no stay: staying would work the shift
    /// on this conversation's host.
    fn offer(&self, size: &ConversationSize) -> String {
        let main = self.main_agent();
        let host = main
            .as_ref()
            .and_then(|said| said.seat.as_ref())
            .map_or(self.o.host.as_str(), |seat| seat.host.as_str());
        let elsewhere = host != self.o.host;
        let works_in = self
            .target
            .clone()
            .unwrap_or_else(|| self.site.workspace().to_path_buf());
        let gap = host_adapter::for_host(host).and_then(|a| a.asks_first(&works_in));
        match (main, gap) {
            (Some(said), gap) if elsewhere => on_another_host(&said, gap.as_deref()),
            (_, Some(settings)) => format!(
                "offer to start the shift in a new chat instead of the background, {}, or to stay \
                in this conversation",
                stops_at_first_prompt(&settings)
            ),
            (Some(said), None) => format!(
                "offer to start the shift in a fresh session in the background on the plan's Main \
                agent, {said}, or to stay in this conversation - {PASS_NO_CHOICES}"
            ),
            (None, None) => background(size),
        }
    }

    /// The agent the shift's Main line names, as `start-shift` reads it when no `--host` is passed;
    /// `None` when the punch list has no such line, or the line names no agent or cannot be read.
    fn main_agent(&self) -> Option<Assignment> {
        let text = fs::read_to_string(self.site.path("punch-list")?).ok()?;
        let (placed, _) = cast::places_in(&self.site, &text);
        let has_line = placed
            .iter()
            .any(|p| p.place == Place::Coordinator && !p.lines.is_empty());
        if !has_line {
            return None;
        }
        let who = Casting::of(&self.site)
            .ok()?
            .coordinator(&placed, None)
            .ok()?;
        Some(who.assignment()).filter(|said| said.seat.is_some())
    }
}

/// The threshold as the rules state it when Start runs. A shift's policy keeps no copy of it, so a
/// policy composed before the owner changed it does not hide the change.
fn fresh_session_above_tokens(site: &Site) -> u64 {
    site.path("rules")
        .filter(|rules| rules.is_file())
        .and_then(|_| load(site, Strictness::Lenient, &ParkNotice).ok())
        .and_then(|rules| rules.get_in("shift", "freshSessionAboveTokens"))
        .and_then(|text| text.parse().ok())
        .unwrap_or(DEFAULT_ABOVE_TOKENS)
}

/// Why a worker in the background would stop: the settings it reads grant it nothing.
fn stops_at_first_prompt(settings: &Path) -> String {
    format!(
        "since a worker in the background would stop at its first prompt ({} grants no headless \
        permissions)",
        settings.display()
    )
}

/// What Start does for a Main agent on another host than the conversation's: says so, and starts it
/// in the background, or offers a new chat on that host when a worker there would stop at its first
/// prompt. There is no staying, since staying would work the shift on this host.
fn on_another_host(said: &Assignment, gap: Option<&Path>) -> String {
    let works = format!(
        "say that the plan's Main agent, {said}, works on another host than this conversation's"
    );
    match gap {
        Some(settings) => format!(
            "{works}, and offer to start the shift in a new chat on that host instead of the \
            background, {}",
            stops_at_first_prompt(settings)
        ),
        None => format!(
            "{works}, and start the shift in a fresh session in the background - {PASS_NO_CHOICES}"
        ),
    }
}

/// The background offer: the shift in a fresh session there, on the model and effort the
/// conversation's record names, or staying here; the owner is asked for what the record lacks.
fn background(size: &ConversationSize) -> String {
    let (model, effort) = (size.model.as_str(), size.effort.as_str());
    let on = match (model, effort) {
        ("", "") => String::new(),
        (model, "") => format!(" on model {model}"),
        ("", effort) => format!(" at effort {effort}"),
        (model, effort) => format!(" on model {model} at effort {effort}"),
    };
    let lacking = match (model, effort) {
        ("", "") => "the model and the effort",
        ("", _) => "the model",
        (_, "") => "the effort",
        _ => "",
    };
    let ask = if lacking.is_empty() {
        String::new()
    } else {
        format!(" - ask the owner for {lacking}, which the conversation's record does not name")
    };
    format!(
        "offer to start the shift in a fresh session in the background{on}, or to stay in this conversation{ask}"
    )
}
