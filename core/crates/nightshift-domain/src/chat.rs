//! A chat session's events as the screen shows them, its Markdown transcript, what its agent is
//! told at the start, and the person's answers to what the agent asks. Every host's protocol turns
//! into these events.

use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

/// A session's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Starting,
    Working,
    Idle,
    Ended,
}

impl State {
    /// The contract's key for the state.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Working => "working",
            Self::Idle => "idle",
            Self::Ended => "ended",
        }
    }
}

/// One question an agent puts to the person, with its choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub question: String,
    pub options: Vec<String>,
    /// The agent also takes words of the person's own in place of a choice.
    pub other: bool,
}

/// One thing a session streams to the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    TextDelta(String),
    /// A whole message; `assistant` true for the agent's, false for the person's.
    Message {
        assistant: bool,
        text: String,
    },
    ToolCall {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        id: String,
        is_error: bool,
        text: String,
    },
    PermissionRequest {
        request_id: String,
        tool: String,
        input: Value,
    },
    Question {
        request_id: String,
        questions: Vec<Question>,
    },
    State(State),
    /// The agent stopped waiting on this ask, so it needs no answer.
    AskClosed {
        request_id: String,
    },
    TurnEnd {
        is_error: bool,
        text: String,
    },
    Error(String),
    /// The host refused the turn because it is not signed in, or its sign-in or key is no longer
    /// good. The turn's end follows with the host's own words.
    SignInNeeded,
    /// The host refused to work in `folder` until the person tells it to trust the folder; typing
    /// `command` in a terminal is where it asks them.
    TrustNeeded {
        folder: String,
        command: String,
    },
    /// A piece of the agent's thinking as it arrives; the whole follows as [`Event::Thinking`].
    ThinkingDelta(String),
    /// One whole stretch of the agent's thinking, as plain text.
    Thinking(String),
    /// The host cut the conversation down to a summary and carries on from it; the summary is
    /// empty until the host gives it.
    Compaction {
        summary: String,
    },
    /// The conversation moved: `what` is `host`, `connection`, `model` or `effort`, and an empty
    /// `from` or `to` is the host's own default.
    Switch {
        what: &'static str,
        from: String,
        to: String,
    },
    /// The agent stopped in the middle of a turn; `text` is the reply as far as it got.
    Interrupted {
        text: String,
    },
    /// The conversation's line of waiting messages changed; the screens read it again.
    Line,
    /// What the host reports about the room the conversation takes in its model's window.
    /// `settled` marks the report a turn ends with, which is kept; one that arrives while the
    /// turn runs only passes by.
    Context {
        report: ContextReport,
        settled: bool,
    },
    /// The host's own name for the turn that just began. Nothing is shown for it; a rewind
    /// reads it to fork the host's conversation through an earlier turn.
    HostTurn(String),
    /// This conversation carries on from an earlier point of the conversation `from`: `how` is
    /// `fork` when the host forked its own conversation there, `history` when a new one was
    /// started and told what had been said up to that point.
    Rewound {
        from: String,
        how: &'static str,
    },
    /// What the person's message of this turn carried, and how each piece went to the agent.
    Attached(Vec<crate::attachment::Going>),
    /// From here the agent acts as this character, or as none, on the host and model it had then.
    Character(crate::character::Acting),
    /// A change the agent asked to make was put to the person, and this came of it.
    Approval(ApprovalAnswered),
    /// From here the agent works with these skills the person chose, or with none.
    Skills(Vec<crate::skill::SkillRef>),
}

/// What came of one change the person was asked about.
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalAnswered {
    /// The catalog action, and what it does in a sentence.
    pub key: String,
    pub description: String,
    /// What it acts on, as the contract's `AskAbout` shapes it.
    pub about: Value,
    /// How the person answered, by the contract's name.
    pub answer: String,
    /// Whether the change was made.
    pub done: bool,
    /// Why an allowed change was not made, in the words the server gave.
    pub said: Option<String>,
}

impl ApprovalAnswered {
    /// The answer as the contract shapes its event.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "kind": "approval", "key": self.key, "description": self.description,
            "about": self.about, "answer": self.answer, "done": self.done, "said": self.said,
        })
    }
}

/// The room a conversation takes in its model's window, as far as the host says. A figure the
/// host does not report stays unknown: nothing here is worked out from anything else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextReport {
    /// Tokens the conversation holds in the window now.
    pub used: Option<u64>,
    /// The window the host says the model has.
    pub window: Option<u64>,
    /// The model that answered, by the host's own id.
    pub model: Option<String>,
    /// The parts the host reports, by the contract's names: `cache`, `last-turn`,
    /// `session-total`, `tools`.
    pub parts: Vec<(&'static str, u64)>,
}

impl ContextReport {
    /// This report with what a later one says laid over it: a figure the later one gives
    /// replaces this one's, and one it leaves out stays.
    #[must_use]
    pub fn with(mut self, later: &Self) -> Self {
        self.used = later.used.or(self.used);
        self.window = later.window.or(self.window);
        self.model = later.model.clone().or(self.model);
        for (name, tokens) in &later.parts {
            match self.parts.iter_mut().find(|(n, _)| n == name) {
                Some(part) => part.1 = *tokens,
                None => self.parts.push((name, *tokens)),
            }
        }
        self
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let parts: serde_json::Map<String, Value> = self
            .parts
            .iter()
            .map(|(name, tokens)| ((*name).to_owned(), json!(tokens)))
            .collect();
        json!({ "used": self.used, "window": self.window, "model": self.model, "parts": parts })
    }
}

/// One sent attachment as the contract shapes it.
fn going_json(g: &crate::attachment::Going) -> Value {
    let a = &g.attachment;
    json!({
        "id": a.id, "kind": a.kind.key(), "name": a.name, "mediaType": a.media_type,
        "bytes": a.bytes, "path": a.path, "record": a.record, "delivery": g.delivery.key(),
    })
}

fn questions_json(questions: &[Question]) -> Value {
    Value::Array(
        questions
            .iter()
            .map(|q| json!({ "question": q.question, "options": q.options }))
            .collect(),
    )
}

impl Event {
    /// The event as the contract shapes it; `state` names a state the contract's way.
    #[must_use]
    pub fn to_json(&self, state: impl Fn(State) -> String) -> Value {
        match self {
            Self::TextDelta(text) => json!({ "kind": "text-delta", "text": text }),
            Self::Message { assistant, text } => {
                json!({ "kind": "message", "role": if *assistant { "assistant" } else { "user" }, "text": text })
            }
            Self::ToolCall { id, name, input } => {
                json!({ "kind": "tool-call", "id": id, "name": name, "input": input })
            }
            Self::ToolResult { id, is_error, text } => {
                json!({ "kind": "tool-result", "id": id, "isError": is_error, "text": text })
            }
            Self::PermissionRequest {
                request_id,
                tool,
                input,
            } => {
                json!({ "kind": "permission-request", "requestId": request_id, "tool": tool, "input": input })
            }
            Self::Question {
                request_id,
                questions,
            } => {
                json!({ "kind": "question", "requestId": request_id, "questions": questions_json(questions) })
            }
            Self::State(s) => json!({ "kind": "state", "state": state(*s) }),
            Self::AskClosed { request_id } => {
                json!({ "kind": "ask-closed", "requestId": request_id })
            }
            Self::TurnEnd { is_error, text } => {
                json!({ "kind": "turn-end", "isError": is_error, "text": text })
            }
            Self::Error(message) => json!({ "kind": "error", "message": message }),
            Self::SignInNeeded => json!({ "kind": "sign-in-needed" }),
            Self::TrustNeeded { folder, command } => {
                json!({ "kind": "trust-needed", "folder": folder, "command": command })
            }
            Self::ThinkingDelta(text) => json!({ "kind": "thinking-delta", "text": text }),
            Self::Thinking(text) => json!({ "kind": "thinking", "text": text }),
            Self::Compaction { summary } => json!({ "kind": "compaction", "summary": summary }),
            Self::Switch { what, from, to } => {
                json!({ "kind": "switch", "what": what, "from": from, "to": to })
            }
            Self::Interrupted { text } => json!({ "kind": "interrupted", "text": text }),
            Self::Line => json!({ "kind": "line" }),
            Self::Context { report, settled } => {
                let mut out = report.to_json();
                out["kind"] = json!("context");
                out["settled"] = json!(settled);
                out
            }
            Self::HostTurn(id) => json!({ "kind": "host-turn", "id": id }),
            Self::Rewound { from, how } => json!({ "kind": "rewind", "from": from, "how": how }),
            Self::Attached(items) => json!({
                "kind": "attachments",
                "items": items.iter().map(going_json).collect::<Vec<_>>(),
            }),
            Self::Character(acting) => acting.to_json(),
            Self::Approval(answered) => answered.to_json(),
            Self::Skills(skills) => {
                json!({ "kind": crate::chosen_skills::EVENT_KIND, "skills": crate::chosen_skills::to_json(skills) })
            }
        }
    }

    /// Whether the event only passes by: a piece of something whose whole follows, or a state.
    /// Everything else is part of the conversation and is kept.
    #[must_use]
    pub fn passes_by(&self) -> bool {
        matches!(
            self,
            Self::TextDelta(_)
                | Self::ThinkingDelta(_)
                | Self::State(_)
                | Self::Line
                | Self::Context { settled: false, .. }
        )
    }
}

/// One of the host's settings that makes its agent ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskSetting {
    pub name: String,
    /// What it is set to; `None` where it is not set.
    pub value: Option<String>,
    /// The value at which the agent asks no more.
    pub full: String,
}

/// Why an agent asks leave: the host's settings behind it, and the file they are changed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskReason {
    pub settings: Vec<AskSetting>,
    /// `None` where an administrator holds them.
    pub file: Option<String>,
}

impl AskReason {
    #[must_use]
    pub fn to_json(&self) -> Value {
        let settings: Vec<Value> = self
            .settings
            .iter()
            .map(|s| json!({ "name": s.name, "value": s.value, "full": s.full }))
            .collect();
        json!({ "settings": settings, "file": self.file })
    }
}

/// The person's answer to a permission or a question an agent raised.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Allowed, with the tool's input as the person changed it, when they did.
    Allow(Option<Value>),
    Deny(String),
}

impl Answer {
    /// The answer as the permission tool returns it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Allow(None) => json!({ "behavior": "allow" }),
            Self::Allow(Some(input)) => json!({ "behavior": "allow", "updatedInput": input }),
            Self::Deny(message) => json!({ "behavior": "deny", "message": message }),
        }
    }

    /// The option the person chose for each question, keyed by the question's text; `None` when
    /// they declined.
    #[must_use]
    pub fn chosen(&self) -> Option<Vec<(String, String)>> {
        let Self::Allow(Some(input)) = self else {
            return None;
        };
        let answers = input.get("answers")?.as_object()?;
        Some(
            answers
                .iter()
                .filter_map(|(q, a)| a.as_str().map(|a| (q.clone(), a.to_owned())))
                .collect(),
        )
    }
}

/// The tool an agent names when it asks the person a question rather than for permission.
pub const QUESTION_TOOL: &str = "AskUserQuestion";

/// A host's questions as the one ask a session records: the question tool and its input, which
/// says of each question whether it takes words other than its choices.
#[must_use]
pub fn question_ask(questions: &[Question]) -> (String, Value) {
    let input = json!({ "questions": questions.iter().map(|q| json!({
        "question": q.question,
        "options": q.options.iter().map(|o| json!({ "label": o })).collect::<Vec<_>>(),
        "other": q.other,
    })).collect::<Vec<_>>() });
    (QUESTION_TOOL.to_owned(), input)
}

/// The questions in a question tool's input, each option by its label. The tool itself always
/// takes the person's own words; the input of a host that may not says so.
#[must_use]
pub fn questions_in(input: &Value) -> Option<Vec<Question>> {
    let list = input.get("questions")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|q| {
                Some(Question {
                    question: q.get("question")?.as_str()?.to_owned(),
                    options: q
                        .get("options")?
                        .as_array()?
                        .iter()
                        .filter_map(|o| o.get("label")?.as_str().map(str::to_owned))
                        .collect(),
                    other: q.get("other").and_then(Value::as_bool).unwrap_or(true),
                })
            })
            .collect(),
    )
}

/// What a session is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Assistant,
    Plan,
    Shift,
    Review,
    Setup,
    /// A second model reviews the texts agents are given.
    Audit,
    /// An agent takes named files out of Git with the person.
    Untrack,
    /// It goes on with a session its agent held outside the app.
    Continued,
}

impl Purpose {
    /// The purpose its contract key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "assistant" => Self::Assistant,
            "plan" => Self::Plan,
            "shift" => Self::Shift,
            "review" => Self::Review,
            "setup" => Self::Setup,
            "audit" => Self::Audit,
            "untrack" => Self::Untrack,
            "continued" => Self::Continued,
            _ => return None,
        })
    }

    /// The purpose a kept session names; an earlier app called a shift's session `run`.
    #[must_use]
    pub fn from_record(key: &str) -> Option<Self> {
        Self::from_key(if key == "run" { "shift" } else { key })
    }

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Assistant => "assistant",
            Self::Plan => "plan",
            Self::Shift => "shift",
            Self::Review => "review",
            Self::Setup => "setup",
            Self::Audit => "audit",
            Self::Untrack => "untrack",
            Self::Continued => "continued",
        }
    }

    fn what_for(self) -> &'static str {
        match self {
            Self::Assistant => "You are the Nightshift app's assistant. Answer questions about any of the person's projects and show them what you mean in the app.",
            Self::Plan => "This is a planning session for one project: work out the plan with the person, using Nightshift's plan room.",
            Self::Shift => "This session runs or steers a Nightshift shift for one project, from one of its plans.",
            Self::Review => "This session reviews a finished Nightshift shift of one project with the person: its receipts, diff and evidence.",
            Self::Setup => "This session sets Nightshift up in one project: run Nightshift's setup skill there and put each of its questions to the person in this chat, then tell them the project is ready.",
            Self::Audit => crate::told_review::INSTRUCTIONS,
            Self::Untrack => crate::out_of_git::INSTRUCTIONS,
            Self::Continued => "This conversation was begun outside the Nightshift app, and the person goes on with it here. Carry on with what it was about, in the folder it works in.",
        }
    }
}

/// What an agent is told when its session starts: its purpose, its reach, and how to drive the
/// screen through the server named `server`.
#[must_use]
pub fn instructions(purpose: Purpose, project: Option<&str>, server: &str) -> String {
    if matches!(
        purpose,
        Purpose::Audit | Purpose::Untrack | Purpose::Continued
    ) {
        // It drives nothing in the app.
        return purpose.what_for().to_owned();
    }
    told(purpose.what_for(), project, server)
}

/// What an agent is told whose conversation loads no plugin: that Nightshift's skills are in
/// `folder`, one folder each.
#[must_use]
pub fn skills_in(folder: &str) -> String {
    format!("Nightshift's skills are not loaded in this conversation: each is a folder in {folder}, such as plan, setup or hunt. When you are asked to use one, or the work calls for one, read its SKILL.md there first, whole, and follow it.")
}

/// [`instructions`] for a conversation a schedule's prompt started, with no one there to answer.
#[must_use]
pub fn scheduled_instructions(project: Option<&str>, server: &str) -> String {
    told("A schedule started this session with its own prompt, and no one is here to answer. Do what the prompt asks and say what came of it. It is not a Nightshift shift: take no punch list as yours unless the prompt says so.", project, server)
}

fn told(what_for: &str, project: Option<&str>, server: &str) -> String {
    let mut parts = vec![what_for.to_owned()];
    if let Some(name) = project {
        parts.push(format!("The project is {name}. Act only on this project."));
    }
    parts.push(format!("Answer from the app's own records, through these tools on the {server} MCP server: overview says what is running and what needs the person most, runs, decisions, drafts and findings list them, find searches every record by words, read opens one, and project_commands names the commands a project's own notes and scripts give. They cover every project the person has; do not search folders, files or processes for what they answer. Each result has a link, a path inside the app. Name every shift, decision, receipt and plan you mention as a Markdown link on its own name, such as [Word tools](/projects/…), never on a word like \"link\" or \"decision\", so the person opens it with a click; shorten a long name to what it is about. When they ask to be taken somewhere, call take_there with the link. When one place answers the question best, end by offering in a few words to take them there. Say the count first, keep each line short, and leave out paths, ids and how you found it."));
    parts.push("The screen stays where the person put it: never move, filter or open anything on it unless they ask. To do something for them on it, such as answering a decision or starting a plan, use three more tools on that server: catalog lists what the open screen offers right now, describe with a key gives one action's arguments, and execute with key, args and an idempotencyKey of your own runs it. The actions change with the page, so read catalog again after a page changes. A change may wait for the person to allow it, in a card of this conversation: when the answer says it still waits, tell them in a few words and end your turn, without calling again; their answer comes to you as a message. Each call returns a receipt; plan the next call on the revision it reports, and after take_there on the revision that gave.".to_owned());
    parts.push("Answering, ranking and putting off decisions work from any page. When you first tell them decisions wait, end by offering both ways in one short question: open the decisions page, or go through them together one by one; this offer comes before any other. Make it once, and again only when they ask what is waiting. For one by one, execute decision.one-by-one; its answer has the first decision whole. For each one say in two or three plain sentences what it asks and which default is in force, then wait. Discuss it from its text and, when they ask, the files in its folder. As they lean one way, put it on the page with decision.fill; once they are sure, save it with decision.answer, in their words, never your own choice. Saving records the answer only; a shift acts on it later, so never say the work itself was done. The answer brings the next one; go on with it without asking. They may also click on the page, so use decision.step with here when you are not sure what it shows, and skip, back or stop when they say so. At the end name what was decided, what joined a plan and what became a draft, each as a link, and offer to open the plan.".to_owned());
    parts.push("Plans are written from any page too: plan.create, then plan.add-item, plan.change-item, plan.move-item, plan.set-gates, plan.set-section, plan.set-opening, plan.move-section, plan.remove-section, plan.set-shift for how its shift works (when checks run, how long to wait for them, how long it may last), plan.set-team for the Coordinator, how many Builders work at once and who they are, plan.set-roles for who works every item that names nobody, plan.assign for one item, plan.set-competition for an item several agents each make a candidate of and who judges them, and plan.set-repositories. An agent of a plan can act as one of the person's characters, with skills switched on or off for that assignment alone: plan.agents says who each would work as and what stands in its way, so tell them before a start. And the records keep what they came from: a draft joins a plan with draft.to-plan and a decision with decision.answer as a follow-up, each into a new or a waiting plan by name, then plan.change-item writes the rest. Drafts and findings are kept and closed from any page with draft.save, draft.move, finding.close and finding.keep. The first time in a conversation that something joins a plan, ask once whether to just add it, or to also write how it is checked and what will show it; keep to that answer for the rest of the conversation. Read a plan with plan.read before changing it, pass each part's revision, and when a change is refused because the part changed meanwhile, say what it says now and ask which to keep. A command that checks the whole plan, such as the project's tests, is in its own notes: project_commands reads it, so never ask for it before. When they want to see the settings, show the plan and say in three short lines how its shift works now, when checks run, what happens to a question, how long it may last, and whose setting each is. Who works on what is yours to suggest and theirs to choose: plan.work says which items can run at the same time and why, how earlier items went and which models are signed in and on, and plan.suggest shows your suggestion on each item; take them into the plan with plan.accept-suggestions only when they say so, all or some, and never put a lighter model on an item on your own. After a change say in a line what the plan still lacks; it is for the person to know, and never keeps a plan from starting.".to_owned());
    parts.push("A shift that runs or is paused takes the same item edits as a waiting plan: shift.add-item, shift.change-item, shift.move-item, shift.remove-item, and shift.item-to-plan to a draft, a waiting plan or a new plan. A done item stays. Its contract, its gates and who works it change the same way: read them with shift.read-contract, then shift.set-section, shift.set-opening, shift.move-section, shift.remove-section, shift.set-gates, shift.set-team, shift.set-roles, shift.set-agent, shift.set-builders-at-once and shift.set-commits. The agents at work are told of each change, and its page keeps the old text and the new. A new Coordinator takes over the next time the shift starts. A shift that is over takes none of these. When an agent works the item, a move or a deletion asks to take that agent off first. A shift starts from any page with assistant.shift.start, only when they ask for it. Before it, when plan.work says an agent the plan names cannot be read, is signed out or out of usage, say so in a line, and offer to try it with agent.try, one tiny request that spends a little of their usage; run it only on their yes and say what came back. Starting opens the live shift; say in a line that the Floor shows the same work in 3D. When they ask for the result of a shift, call assistant.shift.show with results, which opens what it came to, and sum it up in a few lines from assistant.shift.report; the Floor of a shift that is over only replays it. When they ask for the Floor, or to go back to the list, call assistant.shift.show with that view; when it answers with several live shifts, ask which one they mean. One agent is stopped with assistant.shift.stop and the agent's own id, from assistant.shift.progress.".to_owned());
    parts.join("\n\n")
}

/// A session's opening transcript lines.
#[must_use]
pub fn transcript_header(
    title: &str,
    host: &str,
    model: Option<&str>,
    purpose: &str,
    project: Option<&str>,
    started: &str,
) -> String {
    let model = model.map_or_else(String::new, |m| format!(" · model {m}"));
    let project = project.map_or_else(String::new, |p| format!(" · project {p}"));
    format!(
        "# {title}\n\n- host: {host}{model}\n- purpose: {purpose}{project}\n- started: {started}\n"
    )
}

/// The longest tool failure a transcript keeps.
const FAILURE_KEPT: usize = 500;

/// The command that opens `cli` in `folder`, where the agent asks the person to trust it.
#[must_use]
pub fn trust_command(folder: &str, cli: &str) -> String {
    format!("cd \"{folder}\"\n{cli}")
}

/// What an event adds to the transcript; a streaming delta adds nothing, the whole message does.
#[must_use]
pub fn transcript_lines(event: &Event, at: &str, host: &str) -> String {
    match event {
        Event::Message {
            assistant: false,
            text,
        } => format!("\n## Person · {at}\n\n{text}\n\n"),
        Event::Message {
            assistant: true,
            text,
        } => format!("\n## Agent · {host} · {at}\n\n{text}\n\n"),
        Event::ToolCall { name, .. } => format!("- tool `{name}` · {at}\n"),
        Event::ToolResult {
            is_error: true,
            text,
            ..
        } => format!(
            "- tool failed · {at}: {}\n",
            text.chars().take(FAILURE_KEPT).collect::<String>()
        ),
        Event::PermissionRequest { tool, .. } => format!("- asked to use `{tool}` · {at}\n"),
        Event::Question { questions, .. } => format!(
            "- asked: {} · {at}\n",
            questions
                .iter()
                .map(|q| q.question.as_str())
                .collect::<Vec<_>>()
                .join(" / ")
        ),
        Event::TurnEnd {
            is_error: true,
            text,
        } => format!("- the turn failed · {at}: {text}\n\n"),
        Event::Error(message) => format!("- error · {at}: {message}\n\n"),
        Event::SignInNeeded => format!(
            "- needs a sign-in · {at}: {host} did not answer: it is not signed in, or its sign-in has expired. Sign it in, then send the message again.\n"
        ),
        Event::TrustNeeded { folder, command } => {
            let run = command.replace('\n', "; ");
            format!(
                "- needs the folder trusted · {at}: {host} did not answer: you have not told it to trust the folder {folder} yet. Run this in a terminal and choose to trust the folder, then send the message again: {run}\n"
            )
        }
        Event::Compaction { .. } => format!("- compacted · {at}\n"),
        Event::Attached(items) => {
            let mut out = String::new();
            for g in items {
                let how = match g.delivery {
                    crate::attachment::Delivery::Image => "as an image",
                    crate::attachment::Delivery::Path => "by path",
                };
                put!(
                    out,
                    "- attached `{}` {how} · {at}: {}\n",
                    g.attachment.name,
                    g.attachment.path
                );
            }
            out
        }
        Event::Switch { what, from, to } if *what != "host" => {
            let named = |v: &str| if v.is_empty() { "the default" } else { v }.to_owned();
            format!(
                "- {what} changed · {at}: {} to {}\n",
                named(from),
                named(to)
            )
        }
        Event::Character(acting) => format!(
            "- acting as {} · {at}\n",
            acting.name.as_deref().unwrap_or("no character")
        ),
        Event::Approval(answered) => format!(
            "- asked to: {} · {at}: {}{}\n",
            answered.description,
            answered.answer,
            if answered.done { "" } else { ", not made" }
        ),
        Event::Skills(skills) if skills.is_empty() => {
            format!("- working with no chosen skills · {at}\n")
        }
        Event::Skills(skills) => {
            let keys: Vec<&str> = skills.iter().map(|s| s.key.as_str()).collect();
            format!("- working with {} · {at}\n", keys.join(", "))
        }
        Event::Interrupted { text } => {
            let partial = if text.trim().is_empty() {
                String::new()
            } else {
                format!("\n## Agent · {host} · {at}\n\n{text}\n\n")
            };
            format!("{partial}- interrupted · {at}\n\n")
        }
        _ => String::new(),
    }
}

/// The note a transcript gets when the conversation moves to another host.
#[must_use]
pub fn host_change_line(from: &str, to: &str, at: &str) -> String {
    format!("---\n\n_Moved from {from} to {to} · {at}_\n\n")
}

static MESSAGE_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^## (Person|Agent)(?: · ([a-z]+))? · (\S+)$").expect("compiles"));
static NOTE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- (tool `[^`]+`|asked to use `[^`]+`|asked: .*|tool failed|the turn failed|error|needs a sign-in|needs the folder trusted|attached `[^`]+` (?:as an image|by path)|compacted|interrupted|(?:connection|model|effort) changed|acting as .+?|working with .+?) · ([0-9-]{10}T[0-9:.]+Z)(?:: (.*))?$").expect("compiles")
});
static HOST_CHANGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^_Moved from (\S+) to (\S+) · (\S+)_$").expect("compiles"));

/// One turn or note of a transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Message {
        person: bool,
        host: Option<String>,
        at: String,
        text: String,
    },
    Note {
        at: Option<String>,
        text: String,
    },
}

impl Entry {
    /// The entry as the contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Message {
                person,
                host,
                at,
                text,
            } => {
                json!({ "kind": "message", "role": if *person { "person" } else { "agent" }, "host": host, "at": at, "text": text })
            }
            Self::Note { at, text } => json!({ "kind": "note", "at": at, "text": text }),
        }
    }
}

fn note_of(line: &str) -> Option<Entry> {
    if let Some(c) = NOTE_LINE.captures(line) {
        let text = c.get(3).map_or_else(
            || c[1].to_owned(),
            |rest| format!("{}: {}", &c[1], rest.as_str()),
        );
        return Some(Entry::Note {
            at: Some(c[2].to_owned()),
            text,
        });
    }
    let c = HOST_CHANGE.captures(line)?;
    Some(Entry::Note {
        at: Some(c[3].to_owned()),
        text: format!("moved from {} to {}", &c[1], &c[2]),
    })
}

/// A transcript read back into turns and notes, oldest first; its header is left out.
#[must_use]
pub fn parse_transcript(markdown: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut message: Option<(bool, Option<String>, String, Vec<&str>)> = None;
    let text = markdown.replace("\r\n", "\n");
    let close = |m: &mut Option<(bool, Option<String>, String, Vec<&str>)>,
                 out: &mut Vec<Entry>| {
        if let Some((person, host, at, lines)) = m.take() {
            out.push(Entry::Message {
                person,
                host,
                at,
                text: lines.join("\n").trim().to_owned(),
            });
        }
    };
    for line in text.split('\n') {
        if let Some(c) = MESSAGE_HEADING.captures(line) {
            close(&mut message, &mut out);
            message = Some((
                &c[1] == "Person",
                c.get(2).map(|h| h.as_str().to_owned()),
                c[3].to_owned(),
                Vec::new(),
            ));
            continue;
        }
        let note = note_of(line);
        if note.is_some() || line == "---" {
            close(&mut message, &mut out);
            out.extend(note);
            continue;
        }
        if let Some((_, _, _, lines)) = message.as_mut() {
            lines.push(line);
        }
    }
    close(&mut message, &mut out);
    out
}

/// The turns and notes of a transcript that come before its person's message number `kept`,
/// counted from zero: what a conversation rewound to that message starts from. The header is
/// left out, and a transcript with fewer messages is returned whole.
#[must_use]
pub fn transcript_before(markdown: &str, kept: usize) -> String {
    let text = markdown.replace("\r\n", "\n");
    let mut out: Vec<&str> = Vec::new();
    let mut seen = 0;
    let mut begun = false;
    for line in text.split('\n') {
        if let Some(c) = MESSAGE_HEADING.captures(line) {
            if &c[1] == "Person" {
                if seen == kept {
                    break;
                }
                seen += 1;
            }
            begun = true;
        }
        if begun {
            out.push(line);
        }
    }
    if out.is_empty() {
        return String::new();
    }
    format!("\n{}\n\n", out.join("\n").trim_end())
}

/// What an agent is told of a turn the person stopped, before their next message: what they had
/// `asked`, and the reply as far as it got.
#[must_use]
pub fn stopped_turn(asked: &str, reply: &str) -> String {
    let reply = if reply.trim().is_empty() {
        "You had not written any of the reply yet.".to_owned()
    } else {
        format!("Your reply as far as it got:\n{reply}")
    };
    format!("Your last turn was stopped before it finished, so it may be missing from what you remember of this conversation.\n\nThe person had asked:\n{asked}\n\n{reply}\n\nTheir next message follows.")
}

/// What an agent that takes over a conversation is told about it, at most `limit` characters of
/// it, the newest kept; `None` for `limit` hands it all. `None` when nothing was said.
#[must_use]
pub fn handoff(markdown: &str, limit: Option<usize>) -> Option<String> {
    let said: Vec<String> = parse_transcript(markdown)
        .into_iter()
        .filter_map(|e| match e {
            Entry::Message {
                person, at, text, ..
            } => {
                let who = if person { "The person" } else { "The agent" };
                Some(format!("{who} at {at}:\n{text}"))
            }
            Entry::Note { .. } => None,
        })
        .collect();
    if said.is_empty() {
        return None;
    }
    let body = said.join("\n\n");
    let count = body.chars().count();
    let kept = match limit {
        Some(limit) if count > limit => format!(
            "…\n{}",
            body.chars().skip(count - limit).collect::<String>()
        ),
        _ => body,
    };
    Some(format!("This conversation started earlier, before you joined it. Carry it on from where it stands. What was said so far, oldest first:\n\n{kept}"))
}

#[cfg(test)]
mod tests {
    use super::{
        handoff, instructions, parse_transcript, transcript_before, transcript_lines,
        ContextReport, Entry, Event, Purpose,
    };

    #[test]
    fn a_transcript_is_cut_before_the_message_a_rewind_names() {
        let at = "2026-12-13T08:00:00.000Z";
        let mut whole = String::from("# A talk\n\n- host: codex\n");
        for (assistant, text) in [
            (false, "one"),
            (true, "first answer"),
            (false, "two"),
            (true, "second answer"),
        ] {
            whole.push_str(&transcript_lines(
                &Event::Message {
                    assistant,
                    text: text.into(),
                },
                at,
                "codex",
            ));
        }
        let cut = transcript_before(&whole, 1);
        let said: Vec<String> = parse_transcript(&cut)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Message { text, .. } => Some(text),
                Entry::Note { .. } => None,
            })
            .collect();
        assert_eq!(said, ["one", "first answer"]);
        assert!(!cut.contains("# A talk"));
        // The first message has nothing before it, and a count past the end keeps everything.
        assert_eq!(transcript_before(&whole, 0), "");
        assert_eq!(parse_transcript(&transcript_before(&whole, 9)).len(), 4);
    }

    #[test]
    fn a_character_note_reads_back_as_a_note_and_stays_out_of_the_message_before_it() {
        let at = "2026-12-13T08:00:00.000Z";
        let acting = |name: Option<&str>| {
            Event::Character(crate::character::Acting {
                character: name.map(|_| "c1".to_owned()),
                name: name.map(str::to_owned),
                host: "claude".into(),
                model: None,
            })
        };
        let mut md = transcript_lines(
            &Event::Message {
                assistant: true,
                text: "done".into(),
            },
            at,
            "claude",
        );
        md += &transcript_lines(&acting(Some("Ada · the architect")), at, "claude");
        md += &transcript_lines(&acting(None), at, "claude");
        let entries = parse_transcript(&md);
        assert_eq!(entries.len(), 3, "{entries:?}");
        assert!(matches!(&entries[0], Entry::Message { text, .. } if text == "done"));
        assert_eq!(
            entries[1],
            Entry::Note {
                at: Some(at.into()),
                text: "acting as Ada · the architect".into()
            }
        );
        assert_eq!(
            entries[2],
            Entry::Note {
                at: Some(at.into()),
                text: "acting as no character".into()
            }
        );
        assert!(!acting(None).passes_by(), "the change is kept");
        assert_eq!(acting(None).to_json(|_| String::new())["kind"], "character");
    }

    #[test]
    fn a_later_report_lays_over_an_earlier_one_and_keeps_what_it_leaves_out() {
        let first = ContextReport {
            used: Some(10),
            window: Some(200),
            model: Some("m".into()),
            parts: vec![("cache", 4), ("session-total", 10)],
        };
        let later = ContextReport {
            used: Some(25),
            window: None,
            model: None,
            parts: vec![("session-total", 35), ("last-turn", 3)],
        };
        let both = first.with(&later);
        assert_eq!(
            both,
            ContextReport {
                used: Some(25),
                window: Some(200),
                model: Some("m".into()),
                parts: vec![("cache", 4), ("session-total", 35), ("last-turn", 3)],
            }
        );
        let kept = Event::Context {
            report: both.clone(),
            settled: true,
        };
        assert!(!kept.passes_by());
        assert!(Event::Context {
            report: both,
            settled: false
        }
        .passes_by());
        assert_eq!(
            kept.to_json(|_| String::new()),
            serde_json::json!({ "kind": "context", "settled": true, "used": 25, "window": 200, "model": "m", "parts": { "cache": 4, "session-total": 35, "last-turn": 3 } })
        );
    }

    #[test]
    fn a_transcript_reads_back_into_the_turns_and_notes_it_was_written_from() {
        let at = "2026-12-06T05:00:00.000Z";
        let mut md = "# hello\n\n- host: claude\n".to_owned();
        md += &transcript_lines(
            &Event::Message {
                assistant: false,
                text: "hi\n- a list item".into(),
            },
            at,
            "claude",
        );
        md += &transcript_lines(
            &Event::ToolCall {
                id: "1".into(),
                name: "Bash".into(),
                input: serde_json::json!({}),
            },
            at,
            "claude",
        );
        md += &transcript_lines(
            &Event::Message {
                assistant: true,
                text: "done".into(),
            },
            at,
            "claude",
        );
        md += &super::host_change_line("claude", "codex", at);
        let entries = parse_transcript(&md);
        assert_eq!(
            entries,
            vec![
                Entry::Message {
                    person: true,
                    host: None,
                    at: at.into(),
                    text: "hi\n- a list item".into()
                },
                Entry::Note {
                    at: Some(at.into()),
                    text: "tool `Bash`".into()
                },
                Entry::Message {
                    person: false,
                    host: Some("claude".into()),
                    at: at.into(),
                    text: "done".into()
                },
                Entry::Note {
                    at: Some(at.into()),
                    text: "moved from claude to codex".into()
                },
            ]
        );
        assert!(handoff(&md, None).unwrap().contains("The agent at"));
        assert_eq!(handoff("# empty\n", None), None);
        // A turn the agent refused is kept with the reason and what to do, and reads back as a note.
        let refused = transcript_lines(
            &Event::TrustNeeded {
                folder: "/work/app".into(),
                command: "cd \"/work/app\"\nagent".into(),
            },
            at,
            "cursor",
        ) + &transcript_lines(&Event::SignInNeeded, at, "cursor")
            + &transcript_lines(
                &Event::TurnEnd {
                    is_error: true,
                    text: String::new(),
                },
                at,
                "cursor",
            );
        let notes: Vec<String> = parse_transcript(&refused)
            .into_iter()
            .filter_map(|e| match e {
                Entry::Note { text, .. } => Some(text),
                Entry::Message { .. } => None,
            })
            .collect();
        assert!(notes[0].contains("cd \"/work/app\"; agent"), "{notes:?}");
        assert!(notes[1].contains("signed in"), "{notes:?}");
        assert!(notes[2].starts_with("the turn failed"), "{notes:?}");
        // A limit keeps the newest of what was said; none hands all of it.
        let all = handoff(&md, None).unwrap();
        let cut = handoff(&md, Some(10)).unwrap();
        assert!(cut.len() < all.len());
        assert!(cut.ends_with(&all[all.len() - 10..]));
    }

    #[test]
    fn the_assistant_is_told_the_plan_and_shift_item_actions() {
        let said = instructions(Purpose::Assistant, None, "nightshift");
        for key in [
            "plan.set-opening",
            "plan.move-section",
            "plan.remove-section",
            "shift.add-item",
            "shift.change-item",
            "shift.move-item",
            "shift.remove-item",
            "shift.item-to-plan",
            "shift.read-contract",
            "shift.set-section",
            "shift.set-gates",
            "shift.set-team",
        ] {
            assert!(said.contains(key), "{key} is missing from the instructions");
        }
    }
}
