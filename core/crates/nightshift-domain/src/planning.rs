//! How a conversation plans: the skills the person chose for it and its agent's own plan mode, what
//! the agent is told of them, and the plan it asks the person to accept. Any agent takes the
//! skills, since their instructions go with a message; a plan mode is the host's own, and only a
//! host that says it has one is put in it.

use serde_json::{json, Value};

use crate::chat::Purpose;
use crate::skill::SkillRef;

/// The kind of the event that says how a conversation plans from there on.
pub const EVENT_KIND: &str = "planning";

/// The tool an agent names when it asks the person to accept its plan and end its plan mode.
const PLAN_TOOL: &str = "ExitPlanMode";

/// What an agent is told when the person did not accept its plan and gave no words of their own.
pub const NOT_ACCEPTED: &str = "The person has not accepted this plan yet. Stay in your plan mode and ask them what to change.";

/// How a conversation plans, as the person chose it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Planning {
    /// Its agent is in its own plan mode.
    pub plan_mode: bool,
    /// The skills chosen for the conversation, in the order they were chosen.
    pub skills: Vec<SkillRef>,
}

impl Planning {
    /// As the contract shapes its event.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "kind": EVENT_KIND, "planMode": self.plan_mode,
            "skills": self.skills.iter().map(SkillRef::to_json).collect::<Vec<_>>(),
        })
    }

    /// The choice a record or an event keeps; one from before there was any chose nothing.
    #[must_use]
    pub fn from_json(v: &Value) -> Self {
        Self {
            plan_mode: v["planMode"] == true,
            skills: v["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(SkillRef::from_json)
                .collect(),
        }
    }
}

/// A chosen skill as the agent is given it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub skill: SkillRef,
    /// The folder its other files are in.
    pub folder: String,
    pub instructions: String,
}

/// What the agent is told of the skills it is given.
fn skills_brief(chosen: &[Chosen], purpose: Purpose) -> String {
    let mut parts = vec![
        "The person chose these skills for this conversation, beside any you have. Follow each as it says from now on, until they take it off. The files a skill names are in its folder.".to_owned(),
    ];
    if purpose == Purpose::Plan {
        parts.push("What comes of them here is this project's Nightshift plan: where a skill says to write a plan or design file of its own, to commit, or to start building, write what was agreed into the Nightshift plan instead.".to_owned());
    }
    parts.extend(chosen.iter().map(|c| {
        format!(
            "<skill name=\"{}\" folder=\"{}\">\n{}\n</skill>",
            c.skill.key,
            c.folder,
            c.instructions.trim()
        )
    }));
    parts.join("\n\n")
}

/// What the agent is told when it is put in its own plan mode.
fn plan_mode_brief(purpose: Purpose) -> &'static str {
    if purpose == Purpose::Plan {
        "You are in your own plan mode now. Read and think with the person and change nothing yet: do not open Nightshift's plan room or write its plan. When the two of you have settled the plan, put it to them with the tool that ends your plan mode. Accepting it means one thing here: write it as this project's Nightshift plan with the plan skill, then stop. Build nothing, whatever the tool's answer says."
    } else {
        "You are in your own plan mode now. Read and think with the person and change nothing until they accept your plan."
    }
}

/// What the agent is told before the next message, when how the conversation plans is not what it
/// was last told (`was`); nothing when nothing changed. `chosen` holds the skills of `now` that can
/// be given; one whose source is gone is left out.
#[must_use]
pub fn brief(
    was: &Planning,
    now: &Planning,
    chosen: &[Chosen],
    purpose: Purpose,
) -> Option<String> {
    let mut parts = Vec::new();
    if now.plan_mode && !was.plan_mode {
        parts.push(plan_mode_brief(purpose).to_owned());
    }
    if was.plan_mode && !now.plan_mode {
        parts.push("The person turned your plan mode off: carry on without it.".to_owned());
    }
    let taken_off: Vec<&str> = was
        .skills
        .iter()
        .filter(|s| !now.skills.contains(s))
        .map(|s| s.key.as_str())
        .collect();
    if !taken_off.is_empty() {
        parts.push(format!(
            "The person took these skills off this conversation, so follow them no more: {}.",
            taken_off.join(", ")
        ));
    }
    let added: Vec<Chosen> = chosen
        .iter()
        .filter(|c| !was.skills.contains(&c.skill))
        .cloned()
        .collect();
    if !added.is_empty() {
        parts.push(skills_brief(&added, purpose));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// The plan, as Markdown, that a call to `tool` with `input` asks the person to accept; `None` for
/// any other call.
#[must_use]
pub fn plan_in(tool: &str, input: &Value) -> Option<String> {
    (tool == PLAN_TOOL).then(|| input["plan"].as_str().unwrap_or_default().to_owned())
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

    fn with(plan_mode: bool, keys: &[&str]) -> Planning {
        Planning {
            plan_mode,
            skills: keys.iter().map(|k| skill(k)).collect(),
        }
    }

    #[test]
    fn the_agent_is_told_only_what_changed() {
        let both = [given("ask"), given("draw")];
        let first = brief(
            &Planning::default(),
            &with(false, &["ask"]),
            &both[..1],
            Purpose::Plan,
        )
        .expect("a skill was added");
        assert!(first.contains("<skill name=\"ask\" folder=\"/skills/ask\">\nDo ask.\n</skill>"));
        assert!(first.contains("Nightshift plan"));
        let second = brief(
            &with(false, &["ask"]),
            &with(false, &["ask", "draw"]),
            &both,
            Purpose::Plan,
        )
        .expect("another was added");
        assert!(second.contains("Do draw.") && !second.contains("Do ask."));
        let off = brief(
            &with(false, &["ask"]),
            &Planning::default(),
            &[],
            Purpose::Plan,
        )
        .expect("it was taken off");
        assert!(off.contains("follow them no more: ask."));
        assert_eq!(
            brief(
                &with(true, &["ask"]),
                &with(true, &["ask"]),
                &both[..1],
                Purpose::Plan
            ),
            None
        );
    }

    #[test]
    fn an_accepted_plan_of_a_planning_conversation_is_written_and_not_built() {
        let on = |purpose| {
            brief(&Planning::default(), &with(true, &[]), &[], purpose).expect("it is on")
        };
        assert!(on(Purpose::Plan).contains("Build nothing"));
        assert!(!on(Purpose::Assistant).contains("Nightshift plan"));
        let off = brief(&with(true, &[]), &Planning::default(), &[], Purpose::Plan);
        assert!(off.is_some_and(|told| told.contains("turned your plan mode off")));
    }

    #[test]
    fn a_choice_reads_back_as_it_was_kept_and_an_older_record_chose_nothing() {
        let chosen = with(true, &["ask", "draw"]);
        assert_eq!(Planning::from_json(&chosen.to_json()), chosen);
        assert_eq!(Planning::from_json(&json!({})), Planning::default());
    }

    #[test]
    fn a_plan_is_read_from_the_tool_that_puts_one_to_the_person() {
        let input = json!({ "plan": "# Do it", "planFilePath": "/p.md" });
        assert_eq!(plan_in("ExitPlanMode", &input).as_deref(), Some("# Do it"));
        assert_eq!(plan_in("ExitPlanMode", &json!({})).as_deref(), Some(""));
        assert_eq!(plan_in("Bash", &input), None);
    }
}
