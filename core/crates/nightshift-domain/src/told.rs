//! What an agent was given besides the person's messages: instruction files, saved memories, skills
//! and what Nightshift adds. An agent's own record of its conversation says what it was given; a
//! host that records nothing is only expected to have read the files it is known to read.

use serde_json::Value;

/// What a thing an agent was given is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Instructions,
    Memory,
    Skill,
    Nightshift,
}

impl Kind {
    /// Its key in the contract's `TOLD_KINDS`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Instructions => "instructions",
            Self::Memory => "memory",
            Self::Skill => "skill",
            Self::Nightshift => "nightshift",
        }
    }

    /// The kind its key names.
    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        [
            Self::Instructions,
            Self::Memory,
            Self::Skill,
            Self::Nightshift,
        ]
        .into_iter()
        .find(|kind| kind.key() == key)
    }
}

/// Whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Person,
    Project,
    Company,
    Plugin,
    /// The person's account with the agent's maker, which the host syncs to the computer.
    Synced,
    /// The agent's maker: a skill built into its program, say.
    Agent,
    Nightshift,
}

impl Owner {
    /// Its key in the contract's `TOLD_OWNERS`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Project => "project",
            Self::Company => "company",
            Self::Plugin => "plugin",
            Self::Synced => "synced",
            Self::Agent => "agent",
            Self::Nightshift => "nightshift",
        }
    }
}

/// How much of it the agent has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Its whole text.
    Whole,
    /// The beginning of its text.
    Start,
    /// What it is called and what it is for; its text was not read.
    Named,
    /// Nothing yet: it is given once the agent works on the files it is for.
    Later,
    /// Nothing: the file is there, and the agent's record does not have it.
    Unread,
    /// The host reads such a file and keeps no record that says so.
    Expected,
}

impl Standing {
    /// Its key in the contract's `TOLD_STANDINGS`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Start => "start",
            Self::Named => "named",
            Self::Later => "later",
            Self::Unread => "unread",
            Self::Expected => "expected",
        }
    }
}

/// Why it is not changed from the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// An update of the plugin would write over the change.
    Plugin,
    /// The next sync of the person's account would write over the change.
    Synced,
    /// The company sets it for everybody.
    Company,
    /// The agent's maker advises against changing it by hand.
    Agent,
    /// Nightshift writes it, or it has a page of its own in the app.
    Nightshift,
}

impl Lock {
    /// Its key in the contract's `TOLD_LOCKS`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Plugin => "plugin",
            Self::Synced => "synced",
            Self::Company => "company",
            Self::Agent => "agent",
            Self::Nightshift => "nightshift",
        }
    }
}

/// A file the record says the agent was given, with the text it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    pub path: String,
    pub text: String,
}

/// A skill the record says the agent knows of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// Its `SKILL.md`, when the record names it.
    pub path: Option<String>,
}

/// What a conversation's own record says its agent holds now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heard {
    /// The files it was given, each by its path; `None` when the record holds only their text.
    pub files: Option<Vec<Given>>,
    /// The text of its instruction files in one piece, when the record does not name them.
    pub joined: Option<String>,
    pub skills: Vec<Skill>,
    /// The names of the skills it read.
    pub read_skills: Vec<String>,
    /// What its calls that name a skill's or a memory's file say.
    pub calls: Vec<String>,
    /// The texts it was given that speak of its memories, when the record names no file for them.
    pub memories: Vec<String>,
    /// What Nightshift's hooks told it, in order.
    pub hooks: Vec<String>,
    /// When it was last given its instruction files, as the record writes the time.
    pub at: Option<String>,
}

impl Heard {
    /// Whether one of the agent's calls names `file`.
    #[must_use]
    pub fn called_for(&self, file: &str) -> bool {
        !file.is_empty() && self.calls.iter().any(|call| call.contains(file))
    }
}

/// The names in a call that make it worth keeping: files a skill or a memory is read from.
const KEPT_IN_CALLS: [&str; 2] = ["SKILL.md", "/memor"];
/// How a text Nightshift's hooks give is known: it names Nightshift's own folder or commands.
const NIGHTSHIFT: &str = "nightshift";

fn text<'v>(v: &'v Value, key: &str) -> &'v str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'v>(v: &'v Value, key: &str) -> impl Iterator<Item = &'v Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// Every text inside `v`.
fn texts<'v>(v: &'v Value, out: &mut Vec<&'v str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(all) => all.iter().for_each(|one| texts(one, out)),
        Value::Object(fields) => fields.values().for_each(|one| texts(one, out)),
        _ => {}
    }
}

fn keep_call(input: &Value, heard: &mut Heard) {
    let mut said = Vec::new();
    texts(input, &mut said);
    heard.calls.extend(
        said.into_iter()
            .filter(|s| KEPT_IN_CALLS.iter().any(|name| s.contains(name)))
            .map(str::to_owned),
    );
}

/// What a Claude Code transcript says, from its lines, the last one first. Only what follows the last
/// compaction counts: the host gives everything again after one.
#[must_use]
pub fn claude(lines: impl Iterator<Item = String>) -> Heard {
    let kept: Vec<Value> = lines
        .filter(|line| {
            ["\"attachment\"", "\"tool_use\"", CLAUDE_BOUNDARY]
                .iter()
                .any(|word| line.contains(word))
        })
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .filter(|entry| entry.get("isSidechain").and_then(Value::as_bool) != Some(true))
        .take_while(|entry| {
            text(entry, "type") != "system" || text(entry, "subtype") != CLAUDE_BOUNDARY
        })
        .collect();
    let mut heard = Heard::default();
    for entry in kept.iter().rev() {
        match text(entry, "type") {
            "attachment" => claude_attachment(entry, &mut heard),
            "assistant" => {
                let content = entry.get("message").unwrap_or(&Value::Null);
                for call in list(content, "content").filter(|c| text(c, "type") == "tool_use") {
                    let input = call.get("input").unwrap_or(&Value::Null);
                    if text(call, "name") == "Skill" {
                        heard.read_skills.push(text(input, "skill").to_owned());
                    }
                    keep_call(input, &mut heard);
                }
            }
            _ => {}
        }
    }
    heard
}

/// The folder a Claude Code transcript began in, from its first lines.
#[must_use]
pub fn claude_folder(lines: impl Iterator<Item = String>) -> Option<String> {
    /// How many lines may come before the first that names the folder.
    const LINES: usize = 50;
    lines
        .take(LINES)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .find_map(|entry| Some(text(&entry, "cwd").to_owned()).filter(|folder| !folder.is_empty()))
}

/// The subtype of the entry Claude Code writes where it compacted the conversation.
const CLAUDE_BOUNDARY: &str = "compact_boundary";

fn claude_attachment(entry: &Value, heard: &mut Heard) {
    let Some(a) = entry.get("attachment") else {
        return;
    };
    let mut give = |path: &str, given: &str| {
        let files = heard.files.get_or_insert_default();
        files.retain(|f| f.path != path);
        files.push(Given {
            path: path.to_owned(),
            text: given.to_owned(),
        });
        heard.at = Some(text(entry, "timestamp").to_owned());
    };
    match text(a, "type") {
        "instructions" => {
            for file in list(a, "files") {
                give(text(file, "path"), text(file, "content"));
            }
            let gone: Vec<&str> = list(a, "removed")
                .filter_map(|r| r.as_str().or_else(|| r.get("path")?.as_str()))
                .collect();
            if let Some(files) = &mut heard.files {
                files.retain(|f| !gone.contains(&f.path.as_str()));
            }
        }
        "nested_memory" => {
            let content = a.get("content").unwrap_or(&Value::Null);
            give(text(a, "path"), text(content, "content"));
        }
        "skill_listing" => {
            for skill in claude_skills(text(a, "content"), list(a, "names")) {
                heard.skills.retain(|s| s.name != skill.name);
                heard.skills.push(skill);
            }
        }
        // The skills the conversation had read before it was compacted, given to it again.
        "invoked_skills" => heard
            .read_skills
            .extend(list(a, "skills").map(|s| text(s, "name").to_owned())),
        "hook_additional_context" => heard.hooks.extend(
            list(a, "content")
                .filter_map(Value::as_str)
                .filter(|said| said.contains(NIGHTSHIFT))
                .map(str::to_owned),
        ),
        _ => {}
    }
}

/// The skills a listing names: `names` in the order the text gives them, one `- name: description`
/// each, where a description may take several lines.
fn claude_skills<'v>(listing: &str, names: impl Iterator<Item = &'v Value>) -> Vec<Skill> {
    let mut rest = listing;
    let mut out: Vec<Skill> = Vec::new();
    for name in names.filter_map(Value::as_str) {
        let begins = format!("- {name}");
        let at = if rest.starts_with(&begins) {
            Some(0)
        } else {
            rest.find(&format!("\n{begins}")).map(|at| at + 1)
        };
        let mut description = String::new();
        if let Some(at) = at {
            if let Some(last) = out.last_mut() {
                rest[..at].trim().clone_into(&mut last.description);
            }
            rest = rest[at + begins.len()..].trim_start_matches(':');
            rest.trim().clone_into(&mut description);
        }
        out.push(Skill {
            name: name.to_owned(),
            description,
            path: None,
        });
    }
    out
}

/// How a Codex message that holds the text of the instruction files begins.
const CODEX_FILES: &str = "# AGENTS.md instructions";
/// What a Codex message that gives the memories names.
const CODEX_MEMORIES: &str = "/memor";
/// How a Codex message that lists the skills begins.
const CODEX_SKILLS: &str = "<skills_instructions>";

/// What a Codex rollout says, from its lines, the first one first. Codex keeps the text of its
/// instruction files in one piece and does not name them.
#[must_use]
pub fn codex(lines: impl Iterator<Item = String>) -> Heard {
    let mut heard = Heard::default();
    let worth = |line: &String| {
        [CODEX_FILES, CODEX_SKILLS, "\"compacted\"", NIGHTSHIFT]
            .iter()
            .chain(&KEPT_IN_CALLS)
            .any(|word| line.contains(word))
    };
    for entry in lines
        .filter(worth)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
    {
        let payload = entry.get("payload").unwrap_or(&Value::Null);
        if text(&entry, "type") == "compacted" {
            heard.calls.clear();
            heard.hooks.clear();
            heard.memories.clear();
            continue;
        }
        if text(&entry, "type") != "response_item" {
            continue;
        }
        if text(payload, "type") != "message" {
            for field in ["arguments", "input", "action"] {
                keep_call(payload.get(field).unwrap_or(&Value::Null), &mut heard);
            }
            continue;
        }
        if text(payload, "role") != "assistant" {
            codex_message(payload, text(&entry, "timestamp"), &mut heard);
        }
    }
    heard
}

/// Keeps what the message `payload` of a Codex rollout, written at the moment `at`, gives the agent.
fn codex_message(payload: &Value, at: &str, heard: &mut Heard) {
    for said in list(payload, "content").map(|c| text(c, "text")) {
        if let Some(files) = said.strip_prefix(CODEX_FILES) {
            heard.joined = Some(files.to_owned());
            heard.at = Some(at.to_owned());
        } else if let Some(listing) = said.strip_prefix(CODEX_SKILLS) {
            heard.skills = codex_skills(listing);
        } else if text(payload, "role") == "developer" && said.contains(CODEX_MEMORIES) {
            heard.memories.push(said.to_owned());
        }
    }
}

/// The skills a Codex listing names: `- name: description (file: r0/x/SKILL.md)`, where `r0` stands
/// for a folder of the table above them.
fn codex_skills(listing: &str) -> Vec<Skill> {
    let mut roots: Vec<(&str, &str)> = Vec::new();
    let mut out = Vec::new();
    for line in listing.lines().filter_map(|l| l.strip_prefix("- ")) {
        if let Some((short, folder)) = line
            .split_once(" = ")
            .filter(|(short, _)| short.starts_with('`'))
        {
            roots.push((short.trim_matches('`'), folder.trim_matches('`')));
            continue;
        }
        let Some((said, file)) = line.rsplit_once(" (file: ") else {
            continue;
        };
        // A plugin's skill is named `plugin:skill`, so the name ends at a colon a space follows.
        let (name, description) = said.split_once(": ").unwrap_or((said, ""));
        let file = file.trim_end_matches(')');
        let whole = file.split_once('/').and_then(|(short, below)| {
            let (_, folder) = roots.iter().find(|(known, _)| *known == short)?;
            Some(format!("{folder}/{below}"))
        });
        out.push(Skill {
            name: name.to_owned(),
            description: description.to_owned(),
            path: Some(whole.unwrap_or_else(|| file.to_owned())),
        });
    }
    out
}

/// How `file`'s text stands beside `joined`, the text of all the files an agent was given; `None`
/// when none of it is there.
#[must_use]
pub fn within(joined: &str, file: &str) -> Option<Standing> {
    /// How much of a file's beginning has to be there for the file to count as cut short.
    const BEGINNING: usize = 200;
    let file = file.trim();
    if file.is_empty() {
        return None;
    }
    if joined.contains(file) {
        return Some(Standing::Whole);
    }
    let beginning: String = file.chars().take(BEGINNING).collect();
    (beginning.len() < file.len() && joined.contains(&beginning)).then_some(Standing::Start)
}

/// The lines of a memory index without the ones that lead to `file`, a memory beside it; `None` when
/// none does.
#[must_use]
pub fn index_without(index: &str, file: &str) -> Option<String> {
    let leads = format!("]({file})");
    if !index.contains(&leads) {
        return None;
    }
    Some(
        index
            .split_inclusive('\n')
            .filter(|line| !line.contains(&leads))
            .collect(),
    )
}

/// The files `text` imports: each `@path` that stands as a word of its own outside code.
#[must_use]
pub fn imports(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_block = !in_block;
            continue;
        }
        if in_block {
            continue;
        }
        // Between backticks is code, which imports nothing.
        for prose in line.split('`').step_by(2) {
            out.extend(
                prose
                    .split_whitespace()
                    .filter_map(|word| word.strip_prefix('@'))
                    .map(|path| path.trim_end_matches([',', ';', ')', '.', ':']))
                    .filter(|path| path.contains(['/', '.']))
                    .map(str::to_owned),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude_of(entries: &[Value]) -> Heard {
        claude(entries.iter().rev().map(Value::to_string))
    }

    fn attached(attachment: &Value) -> Value {
        json!({ "type": "attachment", "timestamp": "2026-12-29T04:00:00.000Z", "attachment": attachment })
    }

    #[test]
    fn a_claude_transcript_names_the_files_the_skills_and_the_reads_since_the_last_compaction() {
        let heard = claude_of(&[
            attached(
                &json!({ "type": "instructions", "files": [{ "path": "/old.md", "type": "User", "content": "old" }] }),
            ),
            json!({ "type": "system", "subtype": "compact_boundary" }),
            attached(
                &json!({ "type": "skill_listing", "names": ["greet", "tools:draw"], "content": "- greet: How to greet.\n- not a skill\n- tools:draw: Draw.\nIn lines." }),
            ),
            attached(&json!({ "type": "instructions", "files": [
                { "path": "/a/CLAUDE.md", "type": "Project", "content": "Rules." },
                { "path": "/b/CLAUDE.md", "type": "Project", "content": "More." },
            ] })),
            attached(
                &json!({ "type": "nested_memory", "path": "/a/sub/CLAUDE.md", "content": { "content": "Sub." } }),
            ),
            attached(
                &json!({ "type": "instructions", "changed": true, "files": [{ "path": "/a/CLAUDE.md", "content": "New rules." }], "removed": ["/b/CLAUDE.md"] }),
            ),
            attached(
                &json!({ "type": "hook_additional_context", "content": ["nightshift: go on.", "another tool"] }),
            ),
            json!({ "type": "assistant", "message": { "content": [
                { "type": "tool_use", "name": "Skill", "input": { "skill": "greet" } },
                { "type": "tool_use", "name": "Read", "input": { "file_path": "/h/memory/one.md" } },
            ] } }),
            json!({ "type": "assistant", "isSidechain": true, "message": { "content": [
                { "type": "tool_use", "name": "Skill", "input": { "skill": "tools:draw" } },
            ] } }),
        ]);
        let files = heard.files.as_deref().expect("the record names files");
        assert_eq!(
            files
                .iter()
                .map(|f| (f.path.as_str(), f.text.as_str()))
                .collect::<Vec<_>>(),
            [("/a/sub/CLAUDE.md", "Sub."), ("/a/CLAUDE.md", "New rules.")]
        );
        assert_eq!(
            heard
                .skills
                .iter()
                .map(|s| (s.name.as_str(), s.description.as_str()))
                .collect::<Vec<_>>(),
            [
                ("greet", "How to greet.\n- not a skill"),
                ("tools:draw", "Draw.\nIn lines.")
            ]
        );
        assert_eq!(heard.read_skills, ["greet"]);
        assert!(heard.called_for("/h/memory/one.md") && !heard.called_for("/h/memory/two.md"));
        assert_eq!(heard.hooks, ["nightshift: go on."]);
    }

    #[test]
    fn a_codex_rollout_gives_the_text_of_its_files_and_where_each_skill_is() {
        let message = |text: &str| json!({ "type": "response_item", "timestamp": "2026-12-29T00:02:12.000Z", "payload": { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": text }] } });
        let heard = codex(
            [
                message("# AGENTS.md instructions\n\n<INSTRUCTIONS>\nRules.\n</INSTRUCTIONS>"),
                message("<skills_instructions>\n### Skill roots\n- `r0` = `/h/.codex/skills`\n### Available skills\n- pets:draw: Draw: a pet. (file: r0/draw/SKILL.md)\n- far: Far. (file: /far/SKILL.md)\n</skills_instructions>"),
                json!({ "type": "response_item", "payload": { "type": "function_call", "arguments": "{\"cmd\":\"cat /far/SKILL.md\"}" } }),
            ]
            .iter()
            .map(Value::to_string),
        );
        assert_eq!(heard.files, None);
        let joined = heard.joined.as_deref().expect("the text is kept");
        assert_eq!(within(joined, "Rules.\n"), Some(Standing::Whole));
        assert_eq!(within(joined, "Other."), None);
        assert_eq!(
            heard.skills[0],
            Skill {
                name: "pets:draw".into(),
                description: "Draw: a pet.".into(),
                path: Some("/h/.codex/skills/draw/SKILL.md".into())
            }
        );
        assert!(
            heard.called_for("/far/SKILL.md")
                && !heard.called_for("/h/.codex/skills/draw/SKILL.md")
        );
    }

    #[test]
    fn a_file_cut_short_is_told_from_one_given_whole() {
        let file = "One line of rules.\n".repeat(40);
        assert_eq!(within(&file[..400], &file), Some(Standing::Start));
        assert_eq!(within("Something else", &file), None);
        assert_eq!(within("anything", " \n"), None);
    }

    #[test]
    fn a_memory_leaves_its_index_and_no_other_line_does() {
        let index = "# Memory\n- [One](one.md) — first\n- [Two](two.md) — see one.md\n";
        assert_eq!(
            index_without(index, "one.md").as_deref(),
            Some("# Memory\n- [Two](two.md) — see one.md\n")
        );
        assert_eq!(index_without(index, "three.md"), None);
    }

    #[test]
    fn an_import_is_a_path_in_prose_and_never_code_or_a_name() {
        let text = [
            "Read @docs/more.md, and @~/own.md.",
            "Ask @someone. `@in/code.md`",
            "```",
            "@in/block.md",
            "```",
            "@AGENTS.md",
        ]
        .join("\n");
        assert_eq!(imports(&text), ["docs/more.md", "~/own.md", "AGENTS.md"]);
    }
}
