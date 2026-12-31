//! What the rules schema does not say of a setting, beside the leaves [`crate::rule_schema`] lists:
//! where it has an effect, the choices it counts together with, what its paths name, and the
//! settings people change most. The screens, `ns set-rule` and an agent's change all answer from it.

use crate::closest::last;
use serde_json::Value;

/// How far a setting reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The project's rules alone: nothing reads a value of a plan's or a shift's own.
    Project,
    /// The project and a plan: a shift reads it as it starts, and never again.
    Start,
    /// The project, a plan, and a shift for as long as it runs.
    Shift,
}

/// Where a setting is shown or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Project,
    /// A plan that waits.
    Plan,
    /// A shift that has started.
    Shift,
}

/// The reach of each block or setting; the longest name that opens a setting's own is its.
const REACH: &[(&str, Reach)] = &[
    ("agents", Reach::Shift),
    // A plan names its Coordinator in its own words, and a shift that started has one at work.
    ("agents.coordinator", Reach::Project),
    ("agents.coordinator.fallback", Reach::Shift),
    ("agents.coordinator.waitMinutes", Reach::Shift),
    ("alsoTakeOutSecrets", Reach::Shift),
    ("archive", Reach::Shift),
    ("archive.historyTemplatePath", Reach::Project),
    // Every filed shift is looked for under the one folder.
    ("archive.root", Reach::Project),
    ("askOwner", Reach::Shift),
    ("baselineGates", Reach::Start),
    ("catalogs", Reach::Project),
    ("clockOutMessage", Reach::Shift),
    ("clockOutReminder", Reach::Shift),
    ("clockOutReminderLimit", Reach::Shift),
    ("clockOutReminderMode", Reach::Shift),
    // Said to a conversation outside any plan or shift.
    ("conversations", Reach::Project),
    ("disk", Reach::Project),
    ("edgeCases", Reach::Project),
    ("elevation", Reach::Shift),
    ("expectedEmail", Reach::Shift),
    ("forbiddenCommands", Reach::Shift),
    ("freshRevivalPrompt", Reach::Shift),
    ("gates", Reach::Project),
    ("handoff", Reach::Shift),
    ("idleWindowMinutes", Reach::Shift),
    ("longUnitWarnMinutes", Reach::Shift),
    ("loopGuard", Reach::Shift),
    ("neverCommitPatterns", Reach::Shift),
    ("neverTakeOutSecrets", Reach::Shift),
    ("notifyCommand", Reach::Shift),
    // What the plan took from the catalogs; its profile stays a choice.
    ("plan", Reach::Start),
    ("plan.profile", Reach::Shift),
    ("planRoom", Reach::Project),
    ("planWarnings", Reach::Project),
    ("protectedDirs", Reach::Shift),
    ("receipts", Reach::Shift),
    ("receipts.evidence.kindTemplatePath", Reach::Project),
    ("receipts.evidence.kindsPaths", Reach::Project),
    ("receiptsAutoCommit", Reach::Shift),
    ("recovery", Reach::Shift),
    ("retention", Reach::Project),
    ("revivalPrompt", Reach::Shift),
    ("schedule", Reach::Project),
    ("shift", Reach::Shift),
    // Said of a shift composed in a conversation, before it is there.
    ("shift.execution", Reach::Project),
    ("shift.hours", Reach::Start),
    ("shift.isolation", Reach::Start),
    ("shift.prepare", Reach::Start),
    // A shift's folder is named before the plan's own rules are its.
    ("shifts", Reach::Project),
    ("signing", Reach::Project),
    ("stallMax", Reach::Shift),
    ("stallWarnEvery", Reach::Shift),
    ("takeOutSecrets", Reach::Shift),
    ("toolDeny", Reach::Shift),
    // Who works the shift, which its own page changes.
    ("team", Reach::Shift),
    ("useOwnSecretList", Reach::Shift),
    ("watchAfterUsageLimit", Reach::Shift),
    ("watchAgent", Reach::Shift),
    ("watchLimitMaxWaitHours", Reach::Shift),
    ("watchMinutes", Reach::Shift),
    ("watchRetrySeconds", Reach::Shift),
];

/// Whether `block` is `name`, or a block that holds it.
fn opens(block: &str, name: &str) -> bool {
    name.strip_prefix(block)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// How far the setting `name` reaches; `None` for a name no row covers.
#[must_use]
pub fn reach(name: &str) -> Option<Reach> {
    REACH
        .iter()
        .filter(|(block, _)| opens(block, name))
        .max_by_key(|(block, _)| block.len())
        .map(|(_, reach)| *reach)
}

/// Whether a value of `name` set at `at` is in force there.
#[must_use]
pub fn counts_at(name: &str, at: At) -> bool {
    match at {
        At::Project => true,
        At::Plan => matches!(reach(name), Some(Reach::Start | Reach::Shift)),
        At::Shift => reach(name) == Some(Reach::Shift),
    }
}

/// Where a value for the whole project is set, as a refusal names it.
const FOR_THE_PROJECT: &str =
    "set it for the project, in its settings or with ns set-rule and --scope project";

/// Why a value of `name` is not taken at `at`, and where it belongs; `None` where it has an effect.
#[must_use]
pub fn elsewhere(name: &str, at: At) -> Option<String> {
    if counts_at(name, at) {
        return None;
    }
    let one = if at == At::Plan {
        "one plan"
    } else {
        "one shift"
    };
    let coordinator = opens("agents.coordinator", name);
    let catalog = ["catalogs", "edgeCases", "gates"]
        .iter()
        .any(|block| opens(block, name))
        || name.starts_with("receipts.evidence.kind");
    Some(match name {
        "shift.hours" => {
            "shift.hours is the length new shifts start with; move this shift's deadline with ns extend"
                .to_owned()
        }
        "shift.prepare" => format!(
            "shift.prepare runs as a shift starts, and this one has started; what the worktrees of its Builders need is shift.prepareBuilder. For the shifts to come, {FOR_THE_PROJECT}"
        ),
        _ if coordinator && at == At::Plan => format!(
            "{name} is the agent every plan of the project is offered; name the one this plan starts on in its Main line, or {FOR_THE_PROJECT}"
        ),
        _ if coordinator => format!(
            "{name} is the agent the project's plans are offered, and this shift has its Coordinator; agents.coordinator.fallback says which agent takes over from it. For the plans to come, {FOR_THE_PROJECT}"
        ),
        _ if catalog => format!(
            "{name} is part of the project's catalogs, not of {one}; {FOR_THE_PROJECT}"
        ),
        _ if reach(name) == Some(Reach::Start) => format!(
            "{name} is read as a shift starts, and this one has started; set it for a plan that waits, or {FOR_THE_PROJECT}"
        ),
        _ => format!("{name} counts for the whole project, not for {one}; {FOR_THE_PROJECT}"),
    })
}

/// A choice another setting counts together with: the setting `name` has one of `values`, or, with
/// `except`, any value but these.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub name: String,
    pub values: Vec<Value>,
    pub except: bool,
}

impl Need {
    fn only<const N: usize>(name: &str, values: [Value; N]) -> Self {
        Self {
            name: name.to_owned(),
            values: values.into(),
            except: false,
        }
    }

    fn but(name: &str, value: Value) -> Self {
        Self {
            except: true,
            ..Self::only(name, [value])
        }
    }

    /// Whether `value`, what stands for the setting it names, is the choice.
    #[must_use]
    pub fn met(&self, value: Option<&Value>) -> bool {
        self.values.iter().any(|v| Some(v) == value) != self.except
    }
}

/// The choices the setting `name` counts together with, any one of them enough; empty for one that
/// counts by itself.
#[must_use]
pub fn needs(name: &str) -> Vec<Need> {
    let category = name
        .strip_prefix("elevation.")
        .and_then(|rest| rest.strip_suffix(".pattern"));
    if let Some(category) = category {
        return vec![Need::only(
            &format!("elevation.{category}.policy"),
            ["deny".into()],
        )];
    }
    match name {
        "shift.verificationEvery" => {
            vec![Need::only("shift.verificationProfile", ["custom".into()])]
        }
        // Only a worktree that was prepared is torn down.
        "shift.teardown" => vec![
            Need::but("shift.prepare", "".into()),
            Need::but("shift.prepareBuilder", "".into()),
        ],
        // What is never committed cannot be pushed.
        "shift.push" => vec![Need::only("shift.commit", [true.into()])],
        "askOwner.waitMinutes" => vec![
            Need::only("askOwner.mode", ["ask".into()]),
            Need::only("askOwner.enabled", [true.into()]),
        ],
        "askOwner.onTimeout" => vec![Need::only("askOwner.mode", ["ask".into()])],
        "clockOutReminder" | "clockOutReminderLimit" => {
            vec![Need::only("clockOutReminderMode", ["changed-only".into()])]
        }
        "idleWindowMinutes"
        | "watchRetrySeconds"
        | "watchAgent"
        | "watchAfterUsageLimit"
        | "revivalPrompt"
        | "freshRevivalPrompt" => vec![Need::but("watchMinutes", 0.into())],
        "watchLimitMaxWaitHours" => vec![Need::only("watchAfterUsageLimit", [true.into()])],
        "agents.coordinator.waitMinutes" | "agents.fallbackAfter" | "agents.cooldownMinutes" => {
            vec![Need::but(
                "agents.coordinator.fallback",
                Value::Array(Vec::new()),
            )]
        }
        "receipts.progressMinutes" => {
            vec![Need::but("receipts.progressMode", "completion-only".into())]
        }
        "receipts.progressTokens" => vec![Need::only(
            "receipts.progressMode",
            ["tokens".into(), "either".into()],
        )],
        "receipts.progressMode"
        | "receipts.usage"
        | "receipts.duration"
        | "receipts.templatePath"
        | "receipts.evidence.fileMap"
        | "receipts.evidence.commands"
        | "receipts.evidence.architecture"
        | "receipts.evidence.ownPictures" => {
            vec![Need::only("receipts.enabled", [true.into()])]
        }
        "handoff.view"
        | "handoff.language"
        | "handoff.detail"
        | "handoff.sections"
        | "handoff.templatePath" => vec![Need::only("handoff.enabled", [true.into()])],
        "schedule.accessNote" => vec![Need::only("schedule.codexAccess", ["project".into()])],
        "useOwnSecretList" | "alsoTakeOutSecrets" | "neverTakeOutSecrets" => {
            vec![Need::only("takeOutSecrets", [true.into()])]
        }
        _ => Vec::new(),
    }
}

/// Whether the setting `name` counts as the others stand, `value` telling what stands for each: one
/// of its needs is met by a choice that counts itself, or it has none.
#[must_use]
pub fn counts(name: &str, value: &dyn Fn(&str) -> Option<Value>) -> bool {
    let needs = needs(name);
    needs.is_empty()
        || needs
            .iter()
            .any(|need| need.met(value(&need.name).as_ref()) && counts(&need.name, value))
}

/// What a path of a setting names on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    Folder,
    File,
}

impl Names {
    /// Its name, as the app's contract spells it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::File => "file",
        }
    }
}

/// What the setting `name`, or each entry of its list, names on the disk; `None` for what is no path.
#[must_use]
pub fn path(name: &str) -> Option<Names> {
    match (name, last(name)) {
        ("archive.root" | "shift.worktreeRoot", _)
        | (_, "paths" | "kindsPaths" | "packsPaths" | "stacksPaths") => Some(Names::Folder),
        ("shift.copyIn", _) | (_, "template") => Some(Names::File),
        (_, word) if word.ends_with("emplatePath") => Some(Names::File),
        _ => None,
    }
}

/// Whether the order of the list `name` holds counts: the first folder of a catalog answers first,
/// the first fallback takes over first, and a page's sections come as they are listed.
#[must_use]
pub fn ordered(name: &str) -> bool {
    path(name) == Some(Names::Folder) || matches!(last(name), "fallback" | "sections")
}

/// Whether the setting `name` is for work in a Git repository: what is committed and pushed, and the
/// worktrees the work is done in.
#[must_use]
pub fn needs_git(name: &str) -> bool {
    matches!(
        name,
        "disk.keepNotTaken"
            | "disk.madeAgain"
            | "shift.autoRemoveMergedWorktrees"
            | "shift.commit"
            | "shift.copyIn"
            | "shift.isolation"
            | "shift.prepare"
            | "shift.prepareBuilder"
            | "shift.push"
            | "shift.teardown"
            | "shift.worktreeRoot"
    )
}

/// The shape the words of `name`, or the names it holds, are to have, as a refusal says it; `None`
/// where the schema asks for none. An entry of a list, `entry 2 of` its name, has its list's.
#[must_use]
pub fn shape(name: &str) -> Option<&'static str> {
    match name.rsplit(' ').next().unwrap_or(name) {
        "agents.custom" => Some("lowercase letters, digits and hyphens, such as my-agent"),
        "agents.toolSelection.claude.tools" => {
            Some("one tool's name, with no comma or space in it, such as Read")
        }
        "shift.verificationEvery" => {
            Some("a number and what it counts, such as 3 items, 45 minutes or 2 hours")
        }
        "watchRetrySeconds" => {
            Some("whole numbers of seconds with one space between them, such as 30 120")
        }
        _ => None,
    }
}

/// What a shift started from a plan takes of `name` when the plan's own rules say nothing, whatever
/// the project's say, JSON null for none: it has no limit on its length and works in a worktree of its
/// own. `None` for a setting that follows the project.
#[must_use]
pub fn of_a_plan(name: &str) -> Option<Value> {
    match name {
        "shift.hours" => Some(Value::Null),
        "shift.isolation" => Some("worktree".into()),
        _ => None,
    }
}

/// The settings people change most at `at`, in the order to show them.
#[must_use]
pub fn first(at: At) -> &'static [&'static str] {
    match at {
        At::Project => &[
            "askOwner.mode",
            "shift.verificationProfile",
            "shift.commit",
            "shift.push",
            "shift.fixBugs",
            "plan.profile",
            "watchAfterUsageLimit",
            "shift.prepare",
        ],
        At::Plan => &[
            "askOwner.mode",
            "shift.verificationProfile",
            "shift.hours",
            "shift.commit",
            "shift.push",
            "shift.fixBugs",
            "plan.profile",
            "watchAfterUsageLimit",
            "shift.isolation",
        ],
        At::Shift => &[
            "askOwner.mode",
            "shift.verificationProfile",
            "shift.commit",
            "shift.push",
            "shift.fixBugs",
            "plan.profile",
            "watchAfterUsageLimit",
        ],
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::rule_schema::{find, leaves};

    const SCHEMA: &str =
        include_str!("../../../../plugins/nightshift/config/nightshift-rules.schema.json");

    fn schema() -> Value {
        serde_json::from_str(SCHEMA).expect("the schema is JSON")
    }

    #[test]
    fn every_setting_says_where_it_counts_and_names_only_settings() {
        let schema = schema();
        let all = leaves(&schema, &[]);
        for leaf in &all {
            assert!(
                reach(&leaf.name).is_some(),
                "{} has no reach: a plan and a shift would refuse it",
                leaf.name
            );
            for need in needs(&leaf.name) {
                assert!(
                    all.iter().any(|l| l.name == need.name),
                    "{} counts with {}, which is no setting",
                    leaf.name,
                    need.name
                );
            }
        }
        for (block, _) in REACH {
            assert!(find(&schema, block).is_some(), "{block} is no setting");
        }
        for at in [At::Project, At::Plan, At::Shift] {
            for name in first(at) {
                assert!(all.iter().any(|l| l.name == *name), "{name}");
                assert!(counts_at(name, at), "{name} has no effect at {at:?}");
            }
        }
    }

    #[test]
    fn a_setting_with_no_effect_at_a_place_is_refused_with_where_it_belongs() {
        assert_eq!(elsewhere("catalogs.shifts.paths", At::Project), None);
        for at in [At::Plan, At::Shift] {
            let why = elsewhere("catalogs.shifts.paths", at).expect("the project's");
            assert!(why.contains("for the project"), "{why}");
        }
        assert_eq!(elsewhere("shift.prepare", At::Plan), None);
        let why = elsewhere("shift.prepare", At::Shift).expect("it has started");
        assert!(why.contains("shift.prepareBuilder"), "{why}");
        let why = elsewhere("shift.hours", At::Shift).expect("its deadline");
        assert!(why.contains("ns extend"), "{why}");
        // The seat is a plan's to name, and what takes over from it is a shift's own choice.
        assert!(elsewhere("agents.coordinator.model", At::Shift).is_some());
        assert_eq!(elsewhere("agents.coordinator.fallback", At::Shift), None);
        assert_eq!(elsewhere("toolDeny.mcp__a.b", At::Shift), None);
    }

    #[test]
    fn a_setting_counts_only_while_its_choice_is_made_and_counts_itself() {
        let stands = |held: &Value, name: &str| counts(name, &|n| held.get(n).cloned());
        let time = json!({ "receipts.enabled": true, "receipts.progressMode": "time" });
        assert!(stands(&time, "receipts.progressMinutes"));
        assert!(!stands(&time, "receipts.progressTokens"));
        let none_written = json!({ "receipts.enabled": false, "receipts.progressMode": "time" });
        assert!(!stands(&none_written, "receipts.progressMinutes"));
        let by_phone = json!({ "askOwner.mode": "default", "askOwner.enabled": true });
        assert!(stands(&by_phone, "askOwner.waitMinutes"));
        assert!(!stands(&by_phone, "askOwner.onTimeout"));
        let unwatched = json!({ "watchMinutes": 0, "watchAfterUsageLimit": true });
        assert!(!stands(&unwatched, "watchLimitMaxWaitHours"));
    }
}
