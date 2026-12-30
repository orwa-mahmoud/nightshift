//! The agent of this conversation, named as a decision's record names it: the program, the model
//! the host's records say, and the character the plan gives it.

use nightshift_domain::assignment::Chosen;
use nightshift_domain::decision::named_agent;

use crate::crew::cast;
use crate::host::accounts::Settings;
use crate::host::host_adapter;
use crate::host::hosts;
use crate::host::observed;
use crate::host::turn;
use crate::project::site::Site;
use crate::shift::shift_records;

/// The agent of `session` on this site; empty when no host names it.
#[must_use]
pub fn named(site: Option<&Site>, session: &str) -> String {
    let Some(host) = hosts::here() else {
        return String::new();
    };
    named_agent(
        &crate::host_registry::title(host),
        &model(site, host, session),
        &character(site),
    )
}

/// The model the host's records name for `session`; empty when they name none.
fn model(site: Option<&Site>, host: &str, session: &str) -> String {
    let Some(adapter) = host_adapter::for_host(host) else {
        return String::new();
    };
    let from_record = if session.is_empty() {
        String::new()
    } else {
        let record = observed::transcript_of(session)
            .or_else(|| Settings::of(None).and_then(|at| adapter.record_of(&at, session)))
            .or_else(|| site.and_then(|site| turn::transcript(site, session)));
        record
            .as_deref()
            .map_or_default(|path| adapter.model_named(path))
    };
    if from_record.is_empty() {
        adapter.conversation_model(site)
    } else {
        from_record
    }
}

/// The character the plan gives this agent; empty when it gives none.
fn character(site: Option<&Site>) -> String {
    let Some(site) = site.filter(|site| site.selected_shift().is_some()) else {
        return String::new();
    };
    match cast::acts(site) {
        Ok(Some((assignment, _))) => match assignment.character {
            Some(Chosen::Character { name, .. }) => name,
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Who parked a question with its default: the agent, with nobody asked.
#[must_use]
pub fn parked(site: &Site) -> nightshift_domain::decision::Maker {
    nightshift_domain::decision::Maker {
        decided_by: nightshift_domain::decision::AGENT.to_owned(),
        how: nightshift_domain::decision::NOBODY_ASKED.to_owned(),
        recorded_by: named(Some(site), &shift_records::session_line(site, 1)),
        ..nightshift_domain::decision::Maker::default()
    }
}

/// Who a conversation's record names: the person, or the agent they asked to choose.
#[must_use]
pub fn recorded(
    site: &Site,
    person: &str,
    asked_to_choose: bool,
    session: &str,
) -> nightshift_domain::decision::Maker {
    let agent = named(Some(site), session);
    if asked_to_choose {
        nightshift_domain::decision::Maker {
            decided_by: nightshift_domain::decision::AGENT.to_owned(),
            how: nightshift_domain::decision::ASKED_TO_CHOOSE.to_owned(),
            recorded_by: agent,
            for_person: person.to_owned(),
            ..nightshift_domain::decision::Maker::default()
        }
    } else {
        nightshift_domain::decision::Maker {
            decided_by: nightshift_domain::decision::PERSON.to_owned(),
            how: nightshift_domain::decision::ASKED.to_owned(),
            recorded_by: agent,
            for_person: person.to_owned(),
            ..nightshift_domain::decision::Maker::default()
        }
    }
}
