//! The skills the person chose for one conversation, and what its agent is told of them. Any agent
//! takes them, since their instructions go with a message.

use serde_json::Value;

use crate::chat::Purpose;
use crate::skill::SkillRef;

/// The kind of the event that says which chosen skills a conversation works with from there on.
pub const EVENT_KIND: &str = "skills";

/// A chosen skill as the agent is given it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub skill: SkillRef,
    /// The folder its other files are in.
    pub folder: String,
    pub instructions: String,
}

/// As the contract shapes the list.
#[must_use]
pub fn to_json(skills: &[SkillRef]) -> Value {
    skills.iter().map(SkillRef::to_json).collect()
}

/// The list a record or an event keeps; one from before there was any chose nothing.
#[must_use]
pub fn from_json(v: &Value) -> Vec<SkillRef> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(SkillRef::from_json)
        .collect()
}

/// What the agent is told of the skills it is given.
fn given_brief(added: &[&Chosen], purpose: Purpose) -> String {
    let mut parts = vec![
        "The person chose these skills for this conversation, beside any you have. Follow each as it says from now on, until they take it off. The files a skill names are in its folder.".to_owned(),
    ];
    if purpose == Purpose::Plan {
        parts.push("What comes of them here is this project's Nightshift plan: where a skill says to write a plan or design file of its own, to commit, or to start building, write what was agreed into the Nightshift plan instead.".to_owned());
    }
    parts.extend(added.iter().map(|c| {
        format!(
            "<skill name=\"{}\" folder=\"{}\">\n{}\n</skill>",
            c.skill.key,
            c.folder,
            c.instructions.trim()
        )
    }));
    parts.join("\n\n")
}

/// What the agent is told before the next message, when the chosen skills are not the ones it was
/// last told of (`was`); nothing when nothing changed. `chosen` holds the skills of `now` that can
/// be given; one whose source is gone is left out.
#[must_use]
pub fn brief(
    was: &[SkillRef],
    now: &[SkillRef],
    chosen: &[Chosen],
    purpose: Purpose,
) -> Option<String> {
    let mut parts = Vec::new();
    let taken_off: Vec<&str> = was
        .iter()
        .filter(|s| !now.contains(s))
        .map(|s| s.key.as_str())
        .collect();
    if !taken_off.is_empty() {
        parts.push(format!(
            "The person took these skills off this conversation, so follow them no more: {}.",
            taken_off.join(", ")
        ));
    }
    let added: Vec<&Chosen> = chosen.iter().filter(|c| !was.contains(&c.skill)).collect();
    if !added.is_empty() {
        parts.push(given_brief(&added, purpose));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(key: &str) -> SkillRef {
        SkillRef {
            source: "personal".into(),
            key: key.into(),
        }
    }

    fn given(key: &str) -> Chosen {
        Chosen {
            skill: skill(key),
            folder: format!("/skills/{key}"),
            instructions: format!("Do {key}.\n"),
        }
    }

    #[test]
    fn the_agent_is_told_only_what_changed() {
        let both = [given("ask"), given("draw")];
        let (ask, draw) = (skill("ask"), skill("draw"));
        let one = [ask.clone()];
        let first = brief(&[], &one, &both[..1], Purpose::Plan).expect("a skill was added");
        assert!(first.contains("<skill name=\"ask\" folder=\"/skills/ask\">\nDo ask.\n</skill>"));
        let second =
            brief(&one, &[ask, draw], &both, Purpose::Plan).expect("another skill was added");
        assert!(second.contains("Do draw.") && !second.contains("Do ask."));
        let off = brief(&one, &[], &[], Purpose::Plan).expect("it was taken off");
        assert!(off.contains("follow them no more: ask."));
        assert_eq!(brief(&one, &one, &both[..1], Purpose::Plan), None);
    }

    #[test]
    fn only_a_planning_conversation_is_told_to_write_the_projects_plan() {
        let told = |purpose| {
            brief(&[], &[skill("ask")], &[given("ask")], purpose).expect("a skill was added")
        };
        assert!(told(Purpose::Plan).contains("Nightshift plan"));
        assert!(!told(Purpose::Assistant).contains("Nightshift plan"));
    }

    #[test]
    fn a_choice_reads_back_as_it_was_kept_and_an_older_record_chose_nothing() {
        let chosen = [skill("ask"), skill("draw")];
        assert_eq!(from_json(&to_json(&chosen)), chosen);
        assert_eq!(from_json(&Value::Null), []);
    }
}
