//! What a participant is told: its role, the conversation so far and what is asked of it.

use std::fmt::Write as _;

use super::settings::{Context, Settings};
use super::{Action, Entry, Participant};

fn excerpt(text: &str) -> String {
    text.trim().to_owned()
}

/// One entry as a participant reads it.
pub(super) fn told(entry: &Entry, label: &dyn Fn(&str) -> String) -> Option<String> {
    Some(match entry {
        Entry::Asked {
            by, action, text, ..
        } => {
            format!("{by} ({}): {}", action.key(), excerpt(text))
        }
        Entry::Answered {
            participant, text, ..
        } => format!("{}: {}", label(participant), excerpt(text)),
        Entry::Unanswered { participant, .. } => format!("{} gave no answer.", label(participant)),
        Entry::Edited {
            participant,
            to: Some(_),
            ..
        } => format!("{} edited the plan.", label(participant)),
        Entry::Edited { .. } | Entry::Usage { .. } => return None,
        Entry::Verified {
            participant, text, ..
        } => format!(
            "{} read the edited plan back: {}",
            label(participant),
            excerpt(text)
        ),
        Entry::Decided { by, text, .. } => format!("{by} decided: {}", excerpt(text)),
        Entry::Stopped { by } => format!("{by} stopped the round."),
        Entry::Joined { participant } => format!("{} joined.", label(participant)),
        Entry::Left { participant } => format!("{} left.", label(participant)),
    })
}

/// What `entries[since..]` tell the participant `me`: every entry word for word for `Transcript`;
/// for `Changes` the questions, edits, verifications and decisions, and of the answers only each
/// other participant's latest to each question, since its own are in its conversation. The
/// question it is asked now is left out: it follows whole. An answer to `hide` (the question
/// being answered alone) never shows, so no participant sees another's first answer before
/// giving its own.
#[must_use]
pub fn context_for(
    entries: &[Entry],
    me: &str,
    since: usize,
    mode: Context,
    hide: Option<usize>,
    label: &dyn Fn(&str) -> String,
) -> String {
    let fresh = entries.get(since..).unwrap_or_default();
    let latest = |at: usize, q: usize, who: &str| {
        !fresh[at + 1..].iter().any(|e| {
            matches!(e, Entry::Answered { question, participant, .. } if *question == q && participant == who)
        })
    };
    let asked_now = fresh
        .iter()
        .rposition(|e| matches!(e, Entry::Asked { to, .. } if to.iter().any(|id| id == me)));
    let mut out = String::new();
    for (at, e) in fresh.iter().enumerate() {
        if asked_now == Some(at) {
            continue;
        }
        if let Entry::Answered {
            question,
            participant,
            ..
        } = e
        {
            if hide == Some(*question) {
                continue;
            }
            if mode == Context::Changes
                && (participant == me || !latest(at, *question, participant))
            {
                continue;
            }
        }
        if let Some(line) = told(e, label) {
            put!(out, "- {line}\n");
        }
    }
    out
}

/// The words that open every message to a participant: who it is in the council, how to read
/// and edit the plan, and what stays the owner's.
#[must_use]
pub fn role(
    me: &Participant,
    others: &[&Participant],
    edits: bool,
    settings: &Settings,
    tools: &Tools,
) -> String {
    let mut out = format!(
        "You are {} in a planning council about this project's plan. ",
        me.label
    );
    if others.is_empty() {
        out.push_str("No other participant is in it now. ");
    } else {
        let names: Vec<&str> = others.iter().map(|p| p.label.as_str()).collect();
        put!(out, "The others are {}. ", names.join(", "));
    }
    put!(
        out,
        "Read the plan with the {} tool; read whatever in the repository you need as evidence. ",
        tools.read
    );
    out.push_str(
        "The owner reads your answers: write them in plain words, without the plan's revision or any other id. ",
    );
    if edits {
        put!(
            out,
            "You may edit the plan with the {} tool, naming the revision you read: an edit made on an older revision is refused with the plan as it now stands, so read it again and redo your change. ",
            tools.edit
        );
    } else {
        out.push_str("You do not edit the plan; propose changes in your answer. ");
    }
    if !settings.owner_decides.is_empty() {
        put!(
            out,
            "Bring these decisions to the owner rather than making them: {}. ",
            settings.owner_decides.join(", ")
        );
    }
    out.trim_end().to_owned()
}

/// The names of the council's plan tools, as the participant's MCP server offers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub read: String,
    pub edit: String,
}

/// The closing line an answer may end with to say whether its position changed.
pub const POSITION_LINE: &str = "Position:";

/// What a participant is asked to do with a message. `edit` is the tool it changes the plan with,
/// when it is one that edits it now: who does can change after a participant was told its role.
#[must_use]
pub fn ask(action: Action, text: &str, independent: bool, edit: Option<&str>) -> String {
    let apply = edit.map_or_else(
        || "Another participant edits the plan: say what in it should change for this".to_owned(),
        |tool| format!("You edit the plan: apply what was agreed to it with the {tool} tool, and say exactly what you changed"),
    );
    let what = match action {
        Action::Ask => "Answer this",
        Action::Challenge => "Challenge this: find what is wrong, missing or unproven in it, with evidence from the repository",
        Action::Verify => "Verify this independently against the plan and the repository, and say what holds and what does not",
        Action::Compare => "Compare the answers given so far: where they agree, where they differ, and which is right, with evidence",
        Action::Apply => &apply,
    };
    let alone = if independent {
        " Give your own answer: you will see the others' after everyone has answered."
    } else {
        ""
    };
    format!("{what}:{alone}\n\n{}", text.trim())
}

/// The exchange after everyone answered alone: the others' answers, and the ask to keep or change
/// one's position with reasons, to point out factual errors and to show evidence. `closing` is what
/// else an answer is asked to end with.
#[must_use]
pub fn exchange(others: &[(String, String)], closing: Option<&str>) -> String {
    let mut out = String::from(
        "Everyone has answered. Here are the others' answers. Keep or change your position, with your reasons; point out any factual error in another answer and show the evidence from the repository.\n",
    );
    for (who, text) in others {
        put!(out, "\n{who}:\n{}\n", text.trim());
    }
    if let Some(line) = closing {
        put!(out, "\n{line}\n");
    }
    put!(
        out,
        "\nEnd with one line: `{POSITION_LINE} kept` or `{POSITION_LINE} changed`."
    );
    out
}

/// What a verifier is asked after an edit: to read the saved plan and report, from the file and
/// the repository, what was agreed, what was put in, what was missed, what contradicts another
/// requirement and what is still open.
#[must_use]
pub fn verify(agreed: &str) -> String {
    format!(
        "The plan was edited. Read the saved plan, and the repository where it matters, and report under these headings: Agreed, Put in, Missed, Contradicts, Open. What was agreed:\n\n{}",
        agreed.trim()
    )
}

/// The closing lines an answer may be asked for: where it leaves a proposal, and its position.
const CLOSING_LINES: usize = 2;

/// The word an answer says on its closing line that starts with `name`, in lower case; a reason
/// written after it on the same line is left out.
#[must_use]
pub fn closing(answer: &str, name: &str) -> Option<String> {
    answer
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(CLOSING_LINES)
        .find_map(|l| l.trim().trim_matches(['`', '*']).strip_prefix(name))
        .and_then(|said| {
            said.split(|c: char| !c.is_alphanumeric())
                .find(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
        })
}

/// Whether an answer says its position changed, from its closing line.
#[must_use]
pub fn position(answer: &str) -> Option<bool> {
    match closing(answer, POSITION_LINE)?.as_str() {
        "kept" => Some(false),
        "changed" => Some(true),
        _ => None,
    }
}
