//! The characters the punch list gives the shift's agents: looked at before arming, and taken into
//! the shift as it starts, so a later edit or a source that goes away changes nothing it does.

use std::fs;

use nightshift_domain::assignment_places::Place;
use nightshift_domain::shift_cast::COORDINATOR_WORKS;
use nightshift_infra::cast;
use nightshift_infra::site::Site;
use nightshift_infra::verdicts::Verdicts;

use crate::casting::{self, Casting, Seen};

/// Every agent of the shift whose line names a character or a skill.
fn shaped(site: &Site) -> Result<Vec<Seen>, String> {
    let text = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let (mut seen, _) = casting::all(site, None, &text, None)?;
    seen.retain(|s| cast::shapes_its_agent(&s.place));
    Ok(seen)
}

/// Why `seen` cannot work as its line says; empty when it can.
fn problems(seen: &Seen) -> String {
    let all: Vec<String> = seen
        .who
        .character_problems()
        .map(ToString::to_string)
        .collect();
    all.join("; ")
}

/// Say who each agent with a character works as. A Coordinator whose character cannot be used is
/// refused; another agent's is said now and refused when that agent is started.
pub fn check(site: &Site, v: &mut Verdicts) {
    let seen = match shaped(site) {
        Ok(seen) => seen,
        Err(why) => return v.refuse(&format!("character {why}")),
    };
    for s in &seen {
        let who = casting::words(&s.place);
        let problems = problems(s);
        if problems.is_empty() {
            v.ok(&format!("assignment {who}: {}", s.who.assignment()));
        } else if s.place.place == Place::Coordinator {
            v.refuse(&format!("character {who}: {problems}"));
        } else {
            v.warn(&format!("character {who}: {problems}"));
        }
    }
}

/// How the log says that the Coordinator has no character any more.
const AS_NOBODY: &str = "as no character";

/// Who the log last said the Coordinator works as.
fn coordinator_said(site: &Site) -> Option<String> {
    let log = fs::read_to_string(site.path("shift-log")?).ok()?;
    log.lines().rev().find_map(|l| {
        let (_, message) = l.split_once(" · ")?;
        message.strip_prefix(COORDINATOR_WORKS).map(str::to_owned)
    })
}

/// Log who the Coordinator works as, unless that is what the log last said: the timeline tells by
/// it who worked when.
fn say_coordinator(site: &Site, acts: &str) {
    if coordinator_said(site).as_deref() != Some(acts) {
        nightshift_infra::shift_log::note(site, &format!("{COORDINATOR_WORKS}{acts}"));
    }
}

/// Take every character and skill the shift's agents work with into the shift, and tell the
/// Coordinator of its own.
pub fn keep(site: &Site, v: &mut Verdicts) {
    let taken = shaped(site).and_then(|seen| Ok((seen, Casting::of(site)?)));
    let (seen, mut casting) = match taken {
        Ok(taken) => taken,
        Err(why) => return v.refuse(&format!("character {why}")),
    };
    if !seen.iter().any(|s| s.place.place == Place::Coordinator) && coordinator_said(site).is_some()
    {
        say_coordinator(site, AS_NOBODY);
    }
    for s in seen.iter().filter(|s| problems(s).is_empty()) {
        let who = casting::words(&s.place);
        let is_coordinator = s.place.place == Place::Coordinator;
        match casting.keep(&s.who) {
            Ok(notes) => {
                for note in notes {
                    v.warn(&format!("character-kept {note}"));
                    nightshift_infra::shift_log::note_once(site, &note);
                }
            }
            Err(why) if is_coordinator => {
                v.refuse(&format!("character {who}: {why}"));
                continue;
            }
            Err(why) => {
                v.warn(&format!("character {who}: {why}"));
                continue;
            }
        }
        if is_coordinator {
            let acts = cast::acting(&s.who.assignment());
            say_coordinator(site, &acts.to_string());
            v.ok(&format!(
                "character the Coordinator works {acts}: run `{}` and work as it says",
                cast::command()
            ));
        }
    }
}
