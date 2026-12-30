//! The fresh session Start offers in a conversation that has grown big: how big the conversation is
//! by its host's own record, the size above which its owner wants the offer, and what the offer says
//! for the agent that would work the shift. The Start preflight says it, and `ns start-shift` stops
//! for the answer.

use std::fmt::{self, Write as _};
use std::io;
use std::path::{Path, PathBuf};

use crate::crew::worker;
use crate::host::conversation_size;
use crate::host::host_adapter::{self, HostAdapter};
use crate::host::hosts;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::rules::rules_loader::{load_read_only, NoNotice, Strictness};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_resolve::Unready;
use nightshift_domain::conversation_size::ConversationSize;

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
    pub(super) fn on(seat: Seat, by: ChosenBy, here: &str) -> Option<Self> {
        let is_conversations = seat == Seat::legacy(here, None, None);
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
    pub(super) here: String,
    pub(super) size: ConversationSize,
    pub(super) threshold: u64,
}

impl Measured {
    /// The conversation as the host `here` records it, beside the threshold for a shift of `site`.
    /// `None` when the host's record gives no reading.
    pub(super) fn read(here: &str, site: &Site) -> Option<Self> {
        let recorded = host_adapter::for_host(here).and_then(HostAdapter::conversation_size)?;
        Some(Self {
            here: here.to_owned(),
            size: recorded,
            threshold: threshold(site),
        })
    }

    /// The conversation `id` as the host `here` records it, beside the threshold for a shift of
    /// `site`. A hook names the conversation in its payload, where a command names it in the
    /// environment.
    pub(super) fn read_of(here: &str, site: &Site, id: &str) -> Option<Self> {
        let recorded = host_adapter::for_host(here).and_then(|a| a.conversation_size_of(id))?;
        Some(Self {
            here: here.to_owned(),
            size: recorded,
            threshold: threshold(site),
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

    /// The size line of a conversation above the threshold when no item is open to start. The offer
    /// comes once the owner has chosen the work.
    pub(super) fn above_with_nothing_open(&self) -> String {
        format!(
            "conversation-size {} tokens, above {SETTING} {}; nothing is open to start here, so no \
             fresh session is offered yet: once the owner chooses the work, ns start-shift offers it",
            self.size.tokens, self.threshold
        )
    }

    /// The beginning of the size line of a conversation above the threshold, before what Start does.
    fn above(&self) -> String {
        format!(
            "conversation-size {} tokens, above {SETTING} {}: before anything else, ",
            self.size.tokens, self.threshold
        )
    }

    /// What Start offers for the shift that `agent` would work in `works_in`; without one, a fresh
    /// session goes on with the conversation's own model and effort. `checked` are the sites a start
    /// in the background asks, in its order, whether the agent can be started: the last is the
    /// shift's as its worker reads it.
    ///
    /// # Errors
    /// `agent` is of another host, where it cannot be started, so there is nothing to offer.
    pub(super) fn offer<'a>(
        &'a self,
        checked: &[Site],
        agent: Option<&'a ChosenAgent>,
        works_in: &Path,
    ) -> Result<Offer<'a>, Unstartable<'a>> {
        let seat = agent
            .and_then(|agent| agent.said.seat.clone())
            .unwrap_or_else(|| Seat::legacy(&self.here, None, None));
        let host = seat.host.as_str();
        let elsewhere = agent.filter(|_| host != self.here);
        let unready = checked.iter().find_map(|site| {
            worker::unready(site, &seat, plugin::root().as_deref()).map(|why| (site, why))
        });
        let no_background = match (unready, elsewhere) {
            (Some((site, why)), Some(agent)) => {
                return Err(Unstartable {
                    measured: self,
                    agent,
                    repair: format!(
                        "{}, or pass --host {} to start-shift for an agent on this conversation's \
                        host",
                        super::made_ready(site, host, &why),
                        self.here
                    ),
                    why,
                })
            }
            (Some((_, why)), None) => Some(NoBackground::Unready(why)),
            (None, _) => checked
                .last()
                .zip(host_adapter::for_host(host))
                .and_then(|(site, a)| {
                    // The owner's own watch agent is started in place of the host's.
                    let hosts_own_worker = worker::owner_agent(site).is_empty();
                    a.asks_in_background()
                        .filter(|_| hosts_own_worker)
                        .map(NoBackground::HostAsks)
                        .or_else(|| {
                            a.asks_first_in_shift(site, works_in)
                                .map(NoBackground::AsksFirst)
                        })
                })
                .or_else(|| hosts::sandbox().map(NoBackground::Sandboxed)),
        };
        Ok(Offer {
            measured: self,
            agent,
            elsewhere: elsewhere.is_some(),
            no_background,
        })
    }
}

/// The threshold as the rules of `site` state it when Start runs. A shift's policy keeps no copy of
/// it, so a policy composed before the owner changed it does not hide the change.
fn threshold(site: &Site) -> u64 {
    load_read_only(site, Strictness::Strict, &NoNotice)
        .ok()
        .and_then(|rules| rules.get_in("shift", "freshSessionAboveTokens"))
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
    /// Why the background is not offered. A new chat is offered instead.
    no_background: Option<NoBackground>,
}

impl Offer<'_> {
    /// The offer as the owner reads it, with `paste` the Start line they send in a new chat, or
    /// again in this one to stay.
    pub(super) fn for_owner(&self, paste: &str) -> String {
        let tokens = grouped(self.measured.size.tokens);
        let limit = grouped(self.measured.threshold);
        let mut text = format!(
            "This chat holds {tokens} tokens, above your limit of {limit}, and every step of a \
             shift here would read them all again.\nNothing has started.\n"
        );
        match (self.elsewhere, self.no_background.as_ref()) {
            (true, Some(why)) => {
                nightshift_domain::put!(
                    text,
                    "\nOpen a new chat on that host in this project and paste:\n  {paste}\n"
                );
                nightshift_domain::put!(text, "\n{}\n", owner_reason(why));
            }
            (true, None) => {
                text.push_str(
                    "\nThe shift starts in a fresh session in the background on the agent the \
                     plan names.\n",
                );
            }
            (false, Some(why)) => {
                nightshift_domain::put!(
                    text,
                    "\nOpen a new chat in this project and paste:\n  {paste}\n"
                );
                text.push_str(
                    "\nTo stay here, paste it in this chat instead. Nothing starts here until \
                     you do.\n",
                );
                nightshift_domain::put!(text, "\n{}\n", owner_reason(why));
            }
            (false, None) => {
                text.push_str(
                    "\nTo work it in a fresh session in the background, answer: start it in the \
                     background.\n",
                );
                nightshift_domain::put!(text, "\nTo stay here, paste this in this chat. Nothing starts here until you do:\n  {paste}\n");
            }
        }
        text
    }
}

/// `n` with thousands separators, as the owner reads a token count.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Why the owner is not offered the background, in the words they read.
fn owner_reason(why: &NoBackground) -> String {
    match why {
        NoBackground::HostAsks(_) => {
            "The background isn't offered: a Codex worker may stop at its first prompt, with \
             nobody there to answer."
                .to_owned()
        }
        NoBackground::AsksFirst(_) => {
            "The background isn't offered: a worker there would stop at its first prompt, with \
             nobody there to answer."
                .to_owned()
        }
        NoBackground::Unready(why) => {
            format!("The background isn't offered: no worker can be started there ({why}).")
        }
        NoBackground::Sandboxed(host) => format!(
            "The background isn't offered: no worker can be started from inside the {} sandbox.",
            hosts::field(host, "TITLE").unwrap_or_default()
        ),
    }
}

/// Why the agent cannot work the shift in the background.
enum NoBackground {
    /// No worker can be started there.
    Unready(Unready),
    /// These settings grant a worker nothing. It would stop at its first prompt, since nobody there
    /// can answer one.
    AsksFirst(PathBuf),
    /// The host decides for itself whether its worker asks, for this reason. Its first prompt would
    /// stop it, since nobody there can answer one.
    HostAsks(&'static str),
    /// The sandbox of this host holds the command that would start the worker, and so the worker,
    /// which cannot work there.
    Sandboxed(&'static str),
}

impl fmt::Display for NoBackground {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unready(why) => write!(
                f,
                "since no worker can be started in the background ({why})"
            ),
            Self::HostAsks(why) => write!(
                f,
                "since a worker in the background may stop at its first prompt ({why})"
            ),
            Self::AsksFirst(settings) => write!(
                f,
                "since a worker in the background would stop at its first prompt ({} grants \
                no headless permissions)",
                settings.display()
            ),
            Self::Sandboxed(host) => write!(
                f,
                "since no worker can be started from inside the {} sandbox",
                hosts::field(host, "TITLE").unwrap_or_default()
            ),
        }
    }
}

/// An agent on another host than the conversation's that cannot be started there. It has no fresh
/// session to offer, and no stay either; its text is the size line that says so.
pub(super) struct Unstartable<'a> {
    measured: &'a Measured,
    agent: &'a ChosenAgent,
    pub(super) why: Unready,
    /// Both ways out: what makes that host ready, and this conversation's host instead.
    pub(super) repair: String,
}

impl fmt::Display for Unstartable<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{} and cannot be started there: {} - {}",
            self.measured.above(),
            works_elsewhere(self.agent),
            self.why,
            self.repair
        )
    }
}

impl Offer<'_> {
    /// How the command that stopped for the owner takes each answer the offer gives.
    pub(super) fn answers(&self) -> String {
        match (self.elsewhere, self.no_background.is_some()) {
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
        f.write_str(&self.measured.above())?;
        match (self.agent, &self.no_background) {
            (Some(agent), no_background) if self.elsewhere => {
                f.write_str(&on_another_host(agent, no_background.as_ref()))
            }
            (_, Some(why)) => write!(
                f,
                "offer to start the shift in a new chat instead of the background, {why}, or to stay \
                in this conversation"
            ),
            (Some(agent), None) => write!(
                f,
                "offer to start the shift in a fresh session in the background on {agent}, or to \
                stay in this conversation{}",
                how_it_is_passed(agent)
            ),
            (None, None) => f.write_str(&background(&self.measured.size)),
        }
    }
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

fn works_elsewhere(agent: &ChosenAgent) -> String {
    format!("say that {agent}, works on another host than this conversation's")
}

/// What Start does for an agent on another host than the conversation's: says so, and starts it in
/// the background, or offers a new chat on that host when the background cannot, or may not, work
/// it. There is no staying, since staying would work the shift on this host.
fn on_another_host(agent: &ChosenAgent, no_background: Option<&NoBackground>) -> String {
    let works = works_elsewhere(agent);
    match no_background {
        Some(why) => format!(
            "{works}, and offer to start the shift in a new chat on that host instead of the \
            background, {why}"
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
