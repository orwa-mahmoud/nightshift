//! The fresh session Start offers in a conversation that has grown big: how big the conversation is
//! by its host's own record, the size above which its owner wants the offer, and what the offer says
//! for the agent that would work the shift. The Start preflight says it, and `ns start-shift` stops
//! for the answer.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::assignment::Assignment;
use nightshift_domain::conversation_size::ConversationSize;
use nightshift_domain::plan_records::HostSeat;
use nightshift_infra::conversation_size;
use nightshift_infra::host_adapter::{self, HostAdapter};
use nightshift_infra::rules_loader::{
    ingest, load_read_only, shift_file_path, NoNotice, Rules, Strictness,
};
use nightshift_infra::site::Site;

use crate::casting;

/// The setting, as the verdict names it.
const SETTING: &str = "shift.freshSessionAboveTokens";
/// How many tokens the conversation may hold before Start offers a fresh session, when the rules
/// say nothing.
const DEFAULT_ABOVE_TOKENS: u64 = 150_000;
/// What tells Start to pass `start-shift` none of the conversation's choices, where the plan's Main
/// line or the shift's record names the agent.
const PASS_NO_CHOICES: &str = "pass start-shift no --host, --model or --effort";

/// What chose the agent that would work the shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChosenBy {
    /// The plan's Main line.
    MainLine,
    /// The `--host`, `--model` or `--effort` of the start itself.
    Command,
    /// The shift's record of the agent that worked it.
    Record,
}

/// The agent that would work the shift, when something other than the conversation chooses it.
pub(super) struct ChosenAgent {
    pub by: ChosenBy,
    pub said: Assignment,
}

impl ChosenAgent {
    /// The agent on `seat`, as `by` chose it; `None` when that is no more than `here`, the
    /// conversation's own host, which leaves the model and the effort to the conversation.
    pub(super) fn on(seat: HostSeat, by: ChosenBy, here: &str) -> Option<Self> {
        let is_conversations = seat.model.is_none() && seat.effort.is_none() && seat.host == here;
        (!is_conversations).then(|| Self {
            by,
            said: casting::says(seat).1,
        })
    }
}

impl fmt::Display for ChosenAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whose = match self.by {
            ChosenBy::MainLine => "the plan's Main agent",
            ChosenBy::Command => "the agent this command names",
            ChosenBy::Record => "the agent that worked this shift",
        };
        write!(f, "{whose}, {}", self.said)
    }
}

/// How big the conversation is, beside the size above which its owner wants a fresh session offered.
pub(super) struct Measured {
    /// The host the conversation runs on.
    here: String,
    size: ConversationSize,
    threshold: u64,
}

impl Measured {
    /// The conversation as the host `here` records it, beside the threshold for a shift of `site`,
    /// with the member settings `settings` laid over its rules when a start selects them now. `None`
    /// when the host's record gives no reading.
    pub(super) fn read(here: &str, site: &Site, settings: &str) -> Option<Self> {
        let recorded = host_adapter::for_host(here).and_then(HostAdapter::conversation_size)?;
        Some(Self {
            here: here.to_owned(),
            size: recorded,
            threshold: threshold(site, settings),
        })
    }

    /// Keep the size for the morning page of the shift of `site`, which Start checks now.
    ///
    /// # Errors
    /// It could not be written.
    pub(super) fn keep_at_start(&self, site: &Site) -> io::Result<()> {
        let conversation = host_adapter::for_host(&self.here).and_then(HostAdapter::conversation);
        conversation.map_or(Ok(()), |id| {
            conversation_size::keep_at_start(site, &id, self.size.tokens)
        })
    }

    /// Whether the owner wants a fresh session offered; a threshold of 0 never offers one.
    pub(super) fn is_above(&self) -> bool {
        self.threshold != 0 && self.size.tokens > self.threshold
    }

    /// The size line of a conversation that is offered nothing.
    pub(super) fn within(&self) -> String {
        let tokens = self.size.tokens;
        match self.threshold {
            0 => format!(
                "conversation-size {tokens} tokens; {SETTING} is 0, so no fresh session is offered"
            ),
            threshold => {
                format!("conversation-size {tokens} tokens, within {SETTING} {threshold}")
            }
        }
    }

    /// What Start offers for a shift that `agent` would work in `works_in`; without one, a fresh
    /// session goes on with the conversation's own model and effort.
    pub(super) fn offer<'a>(
        &'a self,
        agent: Option<&'a ChosenAgent>,
        works_in: &Path,
    ) -> Offer<'a> {
        let host = agent
            .and_then(|agent| agent.said.seat.as_ref())
            .map_or(self.here.as_str(), |seat| seat.host.as_str());
        Offer {
            measured: self,
            agent,
            elsewhere: host != self.here,
            asks_first: host_adapter::for_host(host).and_then(|a| a.asks_first(works_in)),
        }
    }
}

/// The threshold as the rules state it when Start runs: the shift's own file, the member settings
/// `settings` this start selects, then the rest. A shift's policy keeps no copy of it, so a policy
/// composed before the owner changed it does not hide the change.
fn threshold(site: &Site, settings: &str) -> u64 {
    let stated = |rules: &Rules| rules.get_in("shift", "freshSessionAboveTokens");
    let selected = site
        .path("settings")
        .filter(|_| !settings.is_empty())
        .map(|folder| folder.join(format!("{settings}.json")));
    [shift_file_path(site), selected]
        .into_iter()
        .flatten()
        .filter_map(|file| ingest(&file).ok())
        .find_map(|rows| stated(&Rules { rows }))
        .or_else(|| {
            load_read_only(site, Strictness::Strict, &NoNotice)
                .ok()
                .and_then(|rules| stated(&rules))
        })
        .and_then(|text| text.parse().ok())
        .unwrap_or(DEFAULT_ABOVE_TOKENS)
}

/// What Start offers in a conversation above the threshold; its text is the size line.
pub(super) struct Offer<'a> {
    measured: &'a Measured,
    agent: Option<&'a ChosenAgent>,
    /// The agent works on another host than the conversation's. Staying would work the shift on this
    /// one, so no stay is offered.
    elsewhere: bool,
    /// The settings that grant a worker in the background nothing. It would stop at its first
    /// prompt, since nobody there can answer one, so a new chat is offered instead.
    asks_first: Option<PathBuf>,
}

impl Offer<'_> {
    /// How the command that stopped for the owner takes each answer the offer gives.
    pub(super) fn answers(&self) -> String {
        match (self.elsewhere, self.asks_first.is_some()) {
            (true, true) => "the owner starts it in the new chat".to_owned(),
            (true, false) => "run this again with --background".to_owned(),
            (false, true) => {
                "the owner starts it in the new chat, or run this again with --no-offer to stay"
                    .to_owned()
            }
            (false, false) => format!(
                "run this again with --background{} for the fresh session, or with --no-offer to \
                stay",
                self.conversations_choices()
            ),
        }
    }

    /// The options that hand the conversation's model and effort to a worker, and those the owner's
    /// answer fills. Empty when something else chose the agent.
    fn conversations_choices(&self) -> String {
        if self.agent.is_some() {
            return String::new();
        }
        let ConversationSize { model, effort, .. } = &self.measured.size;
        match (model.as_str(), effort.as_str()) {
            ("", "") => " and the --model and --effort the owner names".to_owned(),
            (model, "") => format!(" --model {model} and the --effort the owner names"),
            ("", effort) => format!(" --effort {effort} and the --model the owner names"),
            (model, effort) => format!(" --model {model} --effort {effort}"),
        }
    }
}

impl fmt::Display for Offer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Measured {
            size, threshold, ..
        } = self.measured;
        write!(
            f,
            "conversation-size {} tokens, above {SETTING} {threshold}: before anything else, ",
            size.tokens
        )?;
        match (self.agent, &self.asks_first) {
            (Some(agent), asks_first) if self.elsewhere => {
                f.write_str(&on_another_host(agent, asks_first.as_deref()))
            }
            (_, Some(settings)) => write!(
                f,
                "offer to start the shift in a new chat instead of the background, {}, or to stay \
                in this conversation",
                stops_at_first_prompt(settings)
            ),
            (Some(agent), None) => write!(
                f,
                "offer to start the shift in a fresh session in the background on {agent}, or to \
                stay in this conversation{}",
                how_it_is_passed(agent)
            ),
            (None, None) => f.write_str(&background(size)),
        }
    }
}

/// Why a worker in the background would stop: the settings it reads grant it nothing.
fn stops_at_first_prompt(settings: &Path) -> String {
    format!(
        "since a worker in the background would stop at its first prompt ({} grants no headless \
        permissions)",
        settings.display()
    )
}

/// What Start is told of `start-shift`'s own choices, after the offer: to pass none, unless the
/// command named the agent.
fn how_it_is_passed(agent: &ChosenAgent) -> String {
    let chooses = match agent.by {
        ChosenBy::MainLine => "the plan's Main line chooses the agent",
        ChosenBy::Record => "the shift goes on with the agent that worked it",
        ChosenBy::Command => return String::new(),
    };
    format!(" - {PASS_NO_CHOICES}, so {chooses}")
}

/// What Start does for an agent on another host than the conversation's: says so, and starts it in
/// the background, or offers a new chat on that host when a worker there would stop at its first
/// prompt. There is no staying, since staying would work the shift on this host.
fn on_another_host(agent: &ChosenAgent, asks_first: Option<&Path>) -> String {
    let works = format!("say that {agent}, works on another host than this conversation's");
    match asks_first {
        Some(settings) => format!(
            "{works}, and offer to start the shift in a new chat on that host instead of the \
            background, {}",
            stops_at_first_prompt(settings)
        ),
        None => format!(
            "{works}, and start the shift in a fresh session in the background{}",
            how_it_is_passed(agent)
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
