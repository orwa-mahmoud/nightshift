//! How the owner is asked about a decision: by phone, live in the app, how long the shift waits,
//! and what happens when no answer comes. A shift's own rules file answers before the shared one.

use std::fs;
use std::path::Path;

use nightshift_domain::ask::{self, Card, CardState, Mode, OnTimeout};
use nightshift_domain::decision;
use nightshift_domain::record;

use crate::clock::{epoch_now, local_time, Precision};
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// The minutes a shift waits for an answer when no rule says.
pub const DEFAULT_WAIT_MINUTES: u64 = 10;

/// One `askOwner` value of the rules in force for the site's shift.
fn rule(site: &Site, key: &str) -> Option<String> {
    site.path("rules")
        .filter(|r| r.is_file())
        .and_then(|_| {
            crate::rules_loader::load(
                site,
                crate::rules_loader::Strictness::Lenient,
                &crate::decisions::ParkNotice,
            )
            .ok()
        })
        .and_then(|r| r.get_in("askOwner", key))
}

/// Whether a parked decision is put to the owner live. A word the rules do not know is `default`.
#[must_use]
pub fn mode(site: &Site) -> Mode {
    rule(site, "mode")
        .and_then(|w| Mode::parse(&w))
        .unwrap_or_default()
}

/// What happens to a decision nobody answered in time. A word the rules do not know is `default`.
#[must_use]
pub fn on_timeout(site: &Site) -> OnTimeout {
    rule(site, "onTimeout")
        .and_then(|w| OnTimeout::parse(&w))
        .unwrap_or_default()
}

/// Give a decision file just parked its card, when the shift asks live: the time to answer runs
/// from now for the shift's wait. A shift in `default` mode leaves the file as it is.
///
/// # Errors
/// The file could not be read or written.
pub fn open_card(site: &Site, file: &Path) -> std::io::Result<()> {
    if mode(site) != Mode::Ask {
        return Ok(());
    }
    let text = fs::read_to_string(file)?;
    if decision::is_notice(&text) || record::get(&text, "status") != "open" {
        return Ok(());
    }
    let seconds = i64::try_from(wait(site).saturating_mul(60)).unwrap_or(i64::MAX);
    let until = epoch_now().saturating_add(seconds);
    let stamped = ask::stamped(&text, until, on_timeout(site))
        .ok_or_else(|| std::io::Error::other("the decision's header cannot take its card"))?;
    crate::write::replace(file, &stamped)
}

/// The id a decision file is answered by.
fn id_of(file: &Path, text: &str) -> String {
    let header = record::get(text, "id");
    if header.is_empty() {
        file.file_name()
            .and_then(|n| decision::file_id(&n.to_string_lossy()))
            .unwrap_or_default()
    } else {
        header
    }
}

/// What the shift is told about its live cards, each thing once: a decision that went on the
/// owner's screen, and one whose time ran out with no answer. The caller holds the site lock, and
/// each card's own file records what was said, so a restart says nothing twice.
#[must_use]
pub fn cards_tick(site: &Site) -> String {
    let Some(dir) = site.path("parked") else {
        return String::new();
    };
    let mut files: Vec<_> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md") && is_plain_file(p))
        .collect();
    files.sort();
    let now = epoch_now();
    let mut out = Vec::new();
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let Some(card) = Card::of(&text) else {
            continue;
        };
        if record::get(&text, "status") != "open" {
            continue;
        }
        let (title, id) = (decision::shown_title(&text), id_of(&file, &text));
        let (next, notice) = match card.state {
            CardState::New if !card.expired(now) => (
                CardState::Shown,
                ask::shown_notice(
                    &title,
                    &id,
                    &local_time(card.until, Precision::Minute).unwrap_or_default(),
                    card.on_timeout,
                ),
            ),
            CardState::New | CardState::Shown if card.expired(now) => {
                let asked = crate::clock::parse_local(&record::get(&text, "created"));
                let minutes = asked.map_or_else(
                    || i64::try_from(wait(site)).unwrap_or(i64::MAX),
                    |from| ((card.until - from).max(0) + 30) / 60,
                );
                (
                    CardState::after(card.on_timeout),
                    ask::expired_notice(&title, &id, minutes, card.on_timeout),
                )
            }
            _ => continue,
        };
        let written = record::set(&text, ask::STATE, next.word())
            .ok_or_else(|| std::io::Error::other("the header cannot take the card's state"))
            .and_then(|t| crate::write::replace(&file, &t));
        match written {
            Ok(()) => out.push(notice),
            // Said again at the next pulse rather than said and not recorded.
            Err(e) => eprintln!("nightshift: {} was not updated: {e}", file.display()),
        }
    }
    out.join(
        "
",
    )
}

/// Whether the owner asks for decisions by phone: the session override, else the rules.
#[must_use]
pub fn enabled(site: &Site) -> bool {
    match std::env::var("NIGHTSHIFT_ASK_OWNER").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    site.path("rules").is_some_and(|r| r.is_file())
        && crate::rules_loader::load(
            site,
            crate::rules_loader::Strictness::Lenient,
            &crate::decisions::ParkNotice,
        )
        .ok()
        .and_then(|r| r.get_in("askOwner", "enabled"))
        .as_deref()
            == Some("true")
}

/// Whole minutes the shift waits for a reply, at least one.
#[must_use]
pub fn wait(site: &Site) -> u64 {
    let minutes = |t: &str| {
        (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse::<u64>().ok())
            .flatten()
            .filter(|m| *m > 0)
    };
    if let Some(m) = std::env::var("NIGHTSHIFT_ASK_OWNER_WAIT")
        .ok()
        .as_deref()
        .and_then(minutes)
    {
        return m;
    }
    rule(site, "waitMinutes")
        .as_deref()
        .and_then(minutes)
        .unwrap_or(DEFAULT_WAIT_MINUTES)
}
