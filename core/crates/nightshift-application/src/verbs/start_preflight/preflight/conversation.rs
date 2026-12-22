//! How big the conversation Start runs in has grown, by its host's own record, and whether Start
//! offers a fresh session before anything else.

use nightshift_domain::conversation_size::ConversationSize;
use nightshift_infra::decisions::ParkNotice;
use nightshift_infra::host_adapter::{self, HostAdapter};
use nightshift_infra::rules_loader::{load, Strictness};
use nightshift_infra::site::Site;

use super::{Main, Verdicts};

/// The setting, as the verdict names it.
const SETTING: &str = "shift.freshSessionAboveTokens";
/// How many tokens the conversation may hold before Start offers a fresh session, when the rules
/// say nothing.
const DEFAULT_ABOVE_TOKENS: u64 = 150_000;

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
    /// there can answer one; otherwise the background.
    fn offer(&self, size: &ConversationSize) -> String {
        let works_in = self
            .target
            .clone()
            .unwrap_or_else(|| self.site.workspace().to_path_buf());
        match host_adapter::for_host(&self.o.host).and_then(|a| a.asks_first(&works_in)) {
            Some(settings) => format!(
                "offer to start the shift in a new chat instead of the background, since a worker \
                in the background would stop at its first prompt ({} grants no headless \
                permissions), or to stay in this conversation",
                settings.display()
            ),
            None => background(size),
        }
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
