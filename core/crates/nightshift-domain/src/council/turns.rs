//! Who is asked, in which order and how many at once.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::settings::{Pace, Settings};
use super::Participant;

/// The participant `name` names, by id or label; one still in the council before one that left.
pub(super) fn called<'a>(participants: &'a [Participant], name: &str) -> Option<&'a Participant> {
    let mut named = participants.iter().filter(|p| p.answers_to(name));
    named.clone().find(|p| !p.left).or_else(|| named.next())
}

/// Every group the participants still in the council are in, once each.
fn groups_of(participants: &[Participant]) -> Vec<&str> {
    let mut all: Vec<&str> = Vec::new();
    for g in participants
        .iter()
        .filter(|p| !p.left)
        .flat_map(|p| &p.groups)
    {
        if !all.iter().any(|known| known.eq_ignore_ascii_case(g)) {
            all.push(g);
        }
    }
    all
}

/// Says that `name` is nobody in the council, with the names that are: its participants', and its
/// groups' where a group fits too.
pub(super) fn nobody(participants: &[Participant], name: &str, or_group: bool) -> String {
    let labels: Vec<&str> = participants
        .iter()
        .filter(|p| !p.left)
        .map(|p| p.label.as_str())
        .collect();
    let what = if or_group {
        "participant or group"
    } else {
        "participant"
    };
    if labels.is_empty() {
        return format!("no {what} is called {name}: nobody is in the council");
    }
    let mut said = format!(
        "no {what} is called {name}: the participants are {}",
        labels.join(", ")
    );
    let groups = groups_of(participants);
    if or_group && !groups.is_empty() {
        put!(said, ", and the groups are {}", groups.join(", "));
    }
    said
}

/// Who a message is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    All,
    /// Participants and groups by name, as `@name` writes them.
    Named(Vec<String>),
}

/// What may follow a name in a sentence without being part of it.
const AFTER_A_NAME: [char; 6] = [',', '.', ':', ';', '!', '?'];

/// Whether `text` opens with the whole of `name`, whatever its case. A space or the end follows
/// it, after any mark of `AFTER_A_NAME`, or a mark of a script that leaves no space, as `，` does.
fn opens_with(text: &str, name: &str) -> bool {
    let Some(after) = text
        .get(..name.len())
        .filter(|start| start.eq_ignore_ascii_case(name))
        .and_then(|_| text.get(name.len()..))
    else {
        return false;
    };
    after.starts_with(|c: char| !c.is_ascii() && !c.is_alphanumeric())
        || after
            .trim_start_matches(AFTER_A_NAME)
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
}

/// Who `text` addresses: each `@name` at the start of a word, or everyone when it names none
/// or names `@all`. A name of one of `participants` or of its group is read whole, however many
/// words it has, the longest that fits first; any other is the one word after the `@`, but for a
/// package or a path, such as `@types/node`. The text itself goes as written.
#[must_use]
pub fn target_of(text: &str, participants: &[Participant]) -> Target {
    let mut known: Vec<&str> = participants
        .iter()
        .filter(|p| !p.left)
        .flat_map(|p| [p.label.as_str(), p.id.as_str()])
        .chain(groups_of(participants))
        .filter(|name| !name.is_empty())
        .collect();
    known.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut named: Vec<String> = Vec::new();
    let mut starts_a_word = true;
    for (at, c) in text.char_indices() {
        if c == '@' && starts_a_word {
            let rest = &text[at + c.len_utf8()..];
            let word = rest
                .split_whitespace()
                .next()
                .filter(|_| !rest.starts_with(char::is_whitespace))
                .unwrap_or_default()
                .trim_end_matches(AFTER_A_NAME);
            let name = known
                .iter()
                .copied()
                .find(|name| opens_with(rest, name))
                .unwrap_or(if word.contains('/') { "" } else { word });
            if !name.is_empty() {
                named.push(name.to_owned());
            }
        }
        starts_a_word = c.is_whitespace();
    }
    if named.is_empty() || named.iter().any(|n| n.eq_ignore_ascii_case("all")) {
        Target::All
    } else {
        Target::Named(named)
    }
}

/// The participants still in the council that `target` reaches, in the order `settings` takes
/// turns. A name that is a group reaches everyone in it.
///
/// # Errors
/// A name that is no participant and no group of one, with the ones there are.
pub fn reached<'a>(
    participants: &'a [Participant],
    target: &Target,
    settings: &Settings,
) -> Result<Vec<&'a Participant>, String> {
    let present: Vec<&Participant> = participants.iter().filter(|p| !p.left).collect();
    let picked: Vec<&Participant> = match target {
        Target::All => present,
        Target::Named(names) => {
            for n in names {
                if !present.iter().any(|p| p.answers_to(n) || p.is_in(n)) {
                    return Err(nobody(participants, n, true));
                }
            }
            present
                .into_iter()
                .filter(|p| names.iter().any(|n| p.answers_to(n) || p.is_in(n)))
                .collect()
        }
    };
    Ok(in_turn_order(picked, &settings.turns))
}

pub(super) fn in_turn_order<'a>(
    mut picked: Vec<&'a Participant>,
    turns: &[String],
) -> Vec<&'a Participant> {
    let place = |p: &Participant| turns.iter().position(|t| *t == p.id).unwrap_or(usize::MAX);
    picked.sort_by_key(|p| place(p));
    picked
}

/// The participants asked, in the batches they answer in: everyone at once, one group at a
/// time, or one after another.
#[must_use]
pub fn batches<'a>(asked: &[&'a Participant], pace: Pace) -> Vec<Vec<&'a Participant>> {
    match pace {
        Pace::Together => vec![asked.to_vec()],
        Pace::Sequential => asked.iter().map(|p| vec![*p]).collect(),
        Pace::Groups => {
            let mut by_group: BTreeMap<String, Vec<&Participant>> = BTreeMap::new();
            let mut alone = Vec::new();
            for p in asked {
                match p.groups.first() {
                    Some(g) => by_group.entry(g.clone()).or_default().push(*p),
                    None => alone.push(*p),
                }
            }
            let mut out: Vec<Vec<&Participant>> = by_group.into_values().collect();
            if !alone.is_empty() {
                out.push(alone);
            }
            out
        }
    }
}
