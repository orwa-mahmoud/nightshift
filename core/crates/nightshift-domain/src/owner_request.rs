//! What ties a change of an armed shift's rules, deadline or profile to the owner's own words: the
//! commands that make such a change, the exact change each names, and what one conversation holds of
//! it: the owner's latest message, and the one change that waits for their answer.
//!
//! A message allows one change, once, and only while it is the owner's latest. It does so by asking
//! for exactly that change, or by a yes to the question that names it, when that question was the
//! last thing put to them ([`crate::owner_words`]). A no drops the change that waits; any other
//! message leaves it waiting and allows nothing.

use serde_json::{json, Value};

use crate::line_ends::one_line;
use crate::owner_words::{self, Place};

/// The command that moves an armed shift's deadline later.
pub const EXTEND: &str = "extend";
/// The command that sets one rule.
pub const SET_RULE: &str = "set-rule";
/// The command that applies a changed profile to a running shift.
pub const PROFILE_REVIEW: &str = "profile-review";
/// The commands that need the owner's request while a shift is armed.
pub const VERBS: [&str; 3] = [EXTEND, SET_RULE, PROFILE_REVIEW];
/// The command that says where a project keeps its records, and changes it.
pub const RECORDS_FOLDER: &str = "records-folder";

/// How long the owner's latest message allows the change it asks for, in seconds.
pub const HEARD_FOR: i64 = 60 * 60;
/// How long a change waits for the owner's yes, in seconds.
pub const WAITS_FOR: i64 = 30 * 60;
/// Within how many seconds the same words from a host are one message handed over twice.
const SAME_MESSAGE: i64 = 5;
/// How far the time of a message in a host's record may be before its hook's, in seconds.
const RECORD_LAG: i64 = 120;
/// The most characters of a message the records keep. A longer one carries pasted text, so it is
/// never read as a request by itself.
const KEPT: usize = 2_000;
/// The most characters of a message the shift log quotes.
const QUOTED: usize = 200;

/// How much later a shift ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Later {
    /// Whole hours on top of its deadline.
    Hours(i64),
    /// A moment, as a UNIX epoch, and as the command wrote it.
    Until { at: i64, typed: String },
}

/// One exact change of an armed shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Extend {
        later: Later,
        shift: String,
    },
    /// A rule's new value, `None` to take its value out; `shift` is `None` for the whole project.
    Rule {
        rule: String,
        value: Option<String>,
        shift: Option<String>,
    },
    /// A changed profile applied to a running shift.
    Profile {
        profile: String,
        shift: String,
    },
}

impl Change {
    /// The change as records compare it: however its command was written, the same change is the
    /// same text.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Extend {
                later: Later::Hours(n),
                shift,
            } => json!([EXTEND, "hours", n, shift]),
            Self::Extend {
                later: Later::Until { at, .. },
                shift,
            } => json!([EXTEND, "until", at, shift]),
            Self::Rule { rule, value, shift } => json!([SET_RULE, rule, value, shift]),
            Self::Profile { profile, shift } => json!([PROFILE_REVIEW, profile, shift]),
        }
        .to_string()
    }

    /// The shift it changes, `None` for the whole project.
    #[must_use]
    pub fn shift(&self) -> Option<&str> {
        match self {
            Self::Extend { shift, .. } | Self::Profile { shift, .. } => Some(shift),
            Self::Rule { shift, .. } => shift.as_deref(),
        }
    }

    /// The rule it sets, empty for a deadline; the profile key when a profile is applied.
    #[must_use]
    pub fn rule(&self) -> &str {
        match self {
            Self::Extend { .. } => "",
            Self::Rule { rule, .. } => rule,
            Self::Profile { profile, .. } => profile,
        }
    }
}

/// How a value that no rules file states is written; a stated one is JSON, so none reads so.
pub const BUILT_IN: &str = "built-in";

/// One exact change as a command asks for it, with what it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub change: Change,
    /// The value or the time that holds now, as a person reads it.
    pub from: String,
    /// The one that would hold after.
    pub to: String,
    /// Nothing is left to ask: the rule is set so already, or the extension was decided before.
    pub settled: bool,
}

impl Proposal {
    /// What a question asked, as records compare it: a change from another value or time than the
    /// one the owner was told of is another question.
    fn key(&self) -> String {
        json!([self.change.key(), self.from, self.to]).to_string()
    }
}

/// One message the owner wrote in a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// When it was sent, as a UNIX epoch.
    pub at: i64,
    pub text: String,
    /// The message is longer than what is kept of it.
    cut: bool,
    /// The message allowed its one change already.
    used: bool,
    /// When the message before it was sent, if that one had the same words.
    said_before: Option<i64>,
}

impl Heard {
    fn new(at: i64, text: &str) -> Self {
        Self {
            at,
            text: text.chars().take(KEPT).collect(),
            cut: text.chars().nth(KEPT).is_some(),
            used: false,
            said_before: None,
        }
    }

    /// A message heard at `at`, as a host's record is asked for it.
    #[must_use]
    pub fn kept(at: i64, text: &str) -> Self {
        Self::new(at, text)
    }

    /// Whether a line of the host's record that holds `typed`, written at `at` when the line says
    /// when, is this message: the same words, and not those of the message before it.
    #[must_use]
    pub fn is_line(&self, typed: &str, at: Option<i64>) -> bool {
        let same = one_line(&typed.chars().take(KEPT).collect::<String>()) == one_line(&self.text);
        same && at.is_none_or(|at| {
            at + RECORD_LAG >= self.at && self.said_before.is_none_or(|b| at > b + SAME_MESSAGE)
        })
    }

    /// Whether the message still answers for a change made at `now`.
    #[must_use]
    pub fn stands(&self, now: i64) -> bool {
        (0..=HEARD_FOR).contains(&(now - self.at))
    }

    fn to_json(&self) -> Value {
        json!({ "at": self.at, "text": self.text, "cut": self.cut, "used": self.used, "saidBefore": self.said_before })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            at: v.get("at")?.as_i64()?,
            text: v.get("text")?.as_str()?.to_owned(),
            cut: v.get("cut")?.as_bool()?,
            used: v.get("used")?.as_bool()?,
            said_before: v.get("saidBefore").and_then(Value::as_i64),
        })
    }
}

/// A change that waits for the owner's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// When it was asked for, as a UNIX epoch.
    pub at: i64,
    /// What tells the change from another, its old and new values included.
    pub key: String,
    /// [`owner_words::act`] of the change.
    pub act: String,
    /// The question that names the change, as it is put to the owner.
    pub question: String,
    /// The armed shifts it was asked under, each by what tells it from a later one of its name.
    pub shifts: Vec<String>,
    /// From where the question counts as put to the owner: after the change was asked for, and after
    /// their last message.
    pub since: Since,
}

/// A point in a conversation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Since {
    /// As a UNIX epoch.
    pub at: i64,
    /// How far the conversation's record had got: the length of a host's in bytes, the number of the
    /// last event in the app's, 0 for none.
    pub record: u64,
}

impl Waiting {
    #[must_use]
    pub fn new(now: Since, proposal: &Proposal, question: String, live: &[String]) -> Self {
        Self {
            at: now.at,
            key: proposal.key(),
            act: owner_words::act(&proposal.change).to_owned(),
            question,
            shifts: live.to_vec(),
            since: now,
        }
    }

    /// Whether the change can still be confirmed at `now`, while the shifts `live` are armed.
    #[must_use]
    pub fn stands(&self, now: i64, live: &[String]) -> bool {
        (0..=WAITS_FOR).contains(&(now - self.at)) && self.shifts.iter().any(|s| live.contains(s))
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "at": self.at,
            "key": self.key,
            "act": self.act,
            "question": self.question,
            "shifts": self.shifts,
            "since": { "at": self.since.at, "record": self.since.record },
        })
    }

    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        let text = |name: &str| v.get(name)?.as_str().map(str::to_owned);
        let since = v.get("since")?;
        Some(Self {
            at: v.get("at")?.as_i64()?,
            key: text("key")?,
            act: text("act")?,
            question: text("question")?,
            shifts: v
                .get("shifts")?
                .as_array()?
                .iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect(),
            since: Since {
                at: since.get("at")?.as_i64()?,
                record: since.get("record")?.as_u64()?,
            },
        })
    }
}

/// What one conversation holds of the owner's requests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversation {
    pub heard: Option<Heard>,
    pub waiting: Option<Waiting>,
    /// The change the latest message said yes to, by its key, and how it was said.
    confirmed: Option<(String, String)>,
    /// The conversation's agent was started without a person, so nobody's message is heard there.
    pub nobody: bool,
}

impl Conversation {
    /// The owner wrote `text` at `now`, which ends what every earlier message allowed. A yes
    /// confirms the change that waits when `written`, all the agent wrote from a point on, put its
    /// question last; a no drops it; anything else leaves it waiting for its question to be put
    /// again. `repeats` says the host hands over the last message again at every step. False when
    /// this is the last message again.
    pub fn hear(
        &mut self,
        now: Since,
        text: &str,
        repeats: bool,
        live: &[String],
        written: impl FnOnce(Since) -> Option<String>,
    ) -> bool {
        let mut message = Heard::new(now.at, text);
        let same = self.heard.as_ref().filter(|last| last.text == message.text);
        if same.is_some_and(|last| repeats || now.at - last.at <= SAME_MESSAGE) {
            return false;
        }
        message.said_before = same.map(|last| last.at);
        self.confirmed = None;
        if let Some(mut waiting) = self.waiting.take().filter(|w| w.stands(now.at, live)) {
            let answer = owner_words::answers(text, &waiting.act);
            let put =
                || written(waiting.since).is_some_and(|w| owner_words::puts(&w, &waiting.question));
            if answer == Some(true) && put() {
                let said = format!(
                    "the owner was asked \"{}\" and answered \"{}\", read as a yes to it",
                    waiting.question,
                    quoted(text)
                );
                self.confirmed = Some((waiting.key, said));
                message.used = true;
            } else if answer != Some(false) {
                waiting.since = now;
                self.waiting = Some(waiting);
            }
        }
        self.heard = Some(message);
        self.nobody = false;
        true
    }

    /// How the owner's latest message allows `proposal` at `now`, which uses the message up; or the
    /// question the change then waits on.
    ///
    /// # Errors
    /// The question to put to the owner.
    pub fn ask(
        &mut self,
        now: Since,
        proposal: &Proposal,
        place: &Place,
        live: &[String],
    ) -> Result<String, String> {
        let key = proposal.key();
        if let Some(heard) = self.heard.as_mut().filter(|h| h.stands(now.at)) {
            if let Some((_, said)) = self.confirmed.take_if(|(k, _)| *k == key) {
                return Ok(said);
            }
            if !heard.used
                && !heard.cut
                && owner_words::asks_for(&heard.text, &proposal.change, place)
            {
                heard.used = true;
                self.waiting = None;
                return Ok(format!(
                    "the owner wrote \"{}\", read as a request for exactly this change",
                    quoted(&heard.text)
                ));
            }
        }
        if let Some(waiting) = &self.waiting {
            if waiting.key == key && waiting.stands(now.at, live) {
                return Err(waiting.question.clone());
            }
        }
        let latest = self.heard.as_ref().map_or("", |h| h.text.as_str());
        let question = owner_words::question_to_answer(proposal, owner_words::language_of(latest));
        self.waiting = Some(Waiting::new(now, proposal, question.clone(), live));
        Err(question)
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "heard": self.heard.as_ref().map(Heard::to_json),
            "waiting": self.waiting.as_ref().map(Waiting::to_json),
            "confirmed": self.confirmed.as_ref().map(|(key, said)| json!({ "key": key, "said": said })),
            "nobody": self.nobody,
        })
    }

    #[must_use]
    pub fn from_json(v: &Value) -> Self {
        Self {
            heard: v.get("heard").and_then(Heard::from_json),
            waiting: v.get("waiting").and_then(Waiting::from_json),
            confirmed: v.get("confirmed").and_then(|c| {
                let text = |name: &str| c.get(name)?.as_str().map(str::to_owned);
                Some((text("key")?, text("said")?))
            }),
            nobody: v.get("nobody").and_then(Value::as_bool) == Some(true),
        }
    }
}

/// The elements of a web page a person pastes; a message that opens with any other tag is one a
/// host writes itself, such as a background task's result.
const PAGE_TAGS: [&str; 24] = [
    "a",
    "b",
    "blockquote",
    "body",
    "br",
    "button",
    "code",
    "div",
    "form",
    "h1",
    "h2",
    "h3",
    "head",
    "html",
    "i",
    "img",
    "li",
    "ol",
    "p",
    "pre",
    "span",
    "svg",
    "table",
    "ul",
];

/// The owner's words in `prompt`, without the command that starts a shift; `None` when the host
/// wrote it, or it is empty.
#[must_use]
pub fn words_of(prompt: &str) -> Option<&str> {
    let text = prompt.trim();
    if let Some(tag) = text.strip_prefix('<') {
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let host_wrote = name.starts_with(|c: char| c.is_ascii_alphabetic())
            && !PAGE_TAGS.contains(&name.to_ascii_lowercase().as_str());
        if host_wrote {
            return None;
        }
    }
    (!text.is_empty()).then(|| after_start(text).unwrap_or(text))
}

/// What the owner wrote after the command that starts a shift; `None` for any other message. What
/// follows another command is that command's own, such as the name of a plan.
#[must_use]
pub fn after_start(text: &str) -> Option<&str> {
    let text = text.trim();
    let (command, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    ["/nightshift:start", "$nightshift:start"]
        .contains(&command)
        .then(|| rest.trim())
}

/// `text` as the shift log quotes it: one line, cut short.
#[must_use]
pub fn quoted(text: &str) -> String {
    let line = one_line(text);
    if line.chars().count() <= QUOTED {
        return line;
    }
    format!("{}…", line.chars().take(QUOTED).collect::<String>())
}

/// The words in a tool's name that say it runs commands or types into a program that does.
const SHELL_WORDS: [&str; 16] = [
    "bash",
    "cmd",
    "command",
    "console",
    "exec",
    "key",
    "keyboard",
    "keys",
    "paste",
    "powershell",
    "pty",
    "shell",
    "stdin",
    "terminal",
    "type",
    "zsh",
];

/// Whether the tool called `name` runs commands, by its name: for the tools of servers and apps,
/// which no host's adapter lists.
#[must_use]
pub fn shell_like(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| SHELL_WORDS.iter().any(|s| w.eq_ignore_ascii_case(s)))
}

/// The verb of a call and its arguments, without the project a launcher adds.
#[must_use]
pub fn call(verb: &str, args: &[String]) -> Vec<String> {
    let mut out = vec![verb.to_owned()];
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--project" {
            rest.next();
        } else {
            out.push(arg.clone());
        }
    }
    out
}

/// Whether the word that starts a program is Nightshift's launcher, or a variable holding it.
fn launcher(word: &str) -> bool {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let name = name.trim_start_matches(['$', '{']).trim_end_matches('}');
    ["ns", "ns.exe", "ns.ps1", "ns.cmd"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

/// What a shell command says about the two owner commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shell {
    /// It runs neither.
    Other,
    /// It is one of them alone: the call as [`call`] gives it.
    Alone(Vec<String>),
    /// It runs one of them among other things, or in a form whose arguments cannot be read.
    Mixed,
    /// It feeds the hook that records the owner's messages.
    Forged,
}

/// The hook that records the owner's messages, by the names the manifests run it under.
const MESSAGE_HOOKS: [&str; 2] = ["prompt-submit", "prompt-expansion"];

/// Reads `cmd` for a call of an owner command. A commit message and a file being written may name
/// one, and a call that asks for its help only prints it.
#[must_use]
pub fn in_shell(cmd: &str) -> Shell {
    let cmd = crate::hardhat_heredoc::scrub(cmd);
    let cmd = cmd.trim();
    // An unclosed quote cannot be read; blanks then part the words well enough to look for a call.
    let tokens = crate::hardhat_text::split_tokens(cmd)
        .unwrap_or_else(|| cmd.split_whitespace().map(str::to_owned).collect());
    let words: Vec<&str> = tokens.iter().map(String::as_str).collect();
    // A shell handed the command as one quoted text runs it too.
    let texts: Vec<(&str, Vec<&str>)> = words
        .iter()
        .map(|t| (*t, t.split_whitespace().collect::<Vec<_>>()))
        .filter(|(_, parts)| parts.len() > 1)
        .collect();
    let forged = |cmd: &str, words: &[&str]| feeds_hook(words) || works_out_verb(cmd);
    if forged(cmd, &words) || texts.iter().any(|(text, words)| forged(text, words)) {
        return Shell::Forged;
    }
    let inner = texts.iter().any(|(_, words)| calls(words).is_some());
    let Some(at) = calls(&words) else {
        return if inner { Shell::Mixed } else { Shell::Other };
    };
    let opens = matches!(
        words[..at - 1],
        [] | ["bash" | "sh" | "/bin/sh" | "/bin/bash" | "&"]
    );
    if !opens || more_than_words(cmd, at) {
        return Shell::Mixed;
    }
    let given = &tokens[at + 1..];
    if given.iter().any(|word| word == "--help" || word == "-h") {
        return Shell::Other;
    }
    Shell::Alone(call(words[at], given))
}

/// Whether `words` run the hook that records the owner's messages: `ns hook <host> <hook>`, the
/// manifests' `run.sh <host> <hook>`, or the file a manifest names it by. A word the shell works out
/// counts for any of them. What is put together in a script is told by the processes above the hook
/// and by the host's own record.
fn feeds_hook(words: &[&str]) -> bool {
    let worked_out = |w: &str| w.contains(['$', '`']);
    let hook = |w: &str| MESSAGE_HOOKS.iter().any(|h| w.trim_end_matches(';') == *h);
    // A project may have a `run.sh` of its own, and any command may be given the word `hook`.
    let ours = |i: usize| {
        words[i].ends_with("hooks/run.sh")
            || (words[i] == "hook" && i > 0 && (launcher(words[i - 1]) || worked_out(words[i - 1])))
    };
    let by_name = words.windows(3).enumerate().any(|(i, w)| {
        let entry = w[0] == "hook" || w[0].ends_with("run.sh") || worked_out(w[0]);
        (entry && hook(w[2])) || (ours(i) && worked_out(w[2]))
    });
    // Reading the file is not running it: only a word that starts a command is.
    let by_file = words.iter().enumerate().any(|(i, w)| {
        MESSAGE_HOOKS
            .iter()
            .any(|h| w.ends_with(&format!("-{h}.ps1")))
            && (i == 0
                || matches!(
                    words[i - 1],
                    "." | "source" | "exec" | "sh" | "bash" | "&" | "|" | ";" | "&&" | "-File"
                ))
    });
    by_name || by_file
}

/// The shell words a command may stand after, as in `do rm x`.
const BEFORE_A_COMMAND: [&str; 10] = [
    "!", "{", "do", "elif", "else", "if", "then", "time", "until", "while",
];
/// The programs that run the command written after them.
const RUNNERS: [&str; 34] = [
    ".",
    "bash",
    "builtin",
    "caffeinate",
    "chroot",
    "cmd",
    "cmd.exe",
    "command",
    "dash",
    "doas",
    "env",
    "eval",
    "exec",
    "find",
    "fish",
    "iex",
    "ionice",
    "ksh",
    "nice",
    "nohup",
    "parallel",
    "powershell",
    "pwsh",
    "script",
    "setsid",
    "sh",
    "source",
    "start",
    "stdbuf",
    "sudo",
    "timeout",
    "watch",
    "xargs",
    "zsh",
];

/// Whether a command of `cmd` runs the launcher with a verb the shell works out, which cannot be
/// read here. Another program may be given the launcher's name as a word of its own, as in
/// `kubectl get ns $NAME`.
fn works_out_verb(cmd: &str) -> bool {
    commands(cmd).iter().any(|command| {
        let words = words_from_program(command);
        let Some(program) = words.first() else {
            return false;
        };
        let name = program.rsplit('/').next().unwrap_or(program);
        let read = match name {
            _ if launcher(program) => words.len().min(2),
            _ if RUNNERS.contains(&name) => words.len(),
            _ => return false,
        };
        words[..read]
            .windows(2)
            .any(|w| launcher(&w[0]) && w[1].contains('$') && !below_a_variable(&w[1]))
    })
}

/// Whether `word` is a path below the folder a variable holds, as in `$DIR/file`. No verb holds a
/// slash, so the launcher's name before one is a file that some other command is given.
fn below_a_variable(word: &str) -> bool {
    let Some(rest) = word.strip_prefix('$') else {
        return false;
    };
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    let after = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    after.len() < rest.len() && after.strip_prefix('}').unwrap_or(after).starts_with('/')
}

/// Whether the command line of a process that runs a hook for its host is the launch of the hook
/// `hook` of `host` as the manifests write it, and nothing more. `encoded` says the system is one
/// whose manifest hands its shell the launch encoded.
#[must_use]
pub fn launches_hook(line: &str, host: &str, hook: &str, encoded: bool) -> bool {
    let line = line.replace(['"', '\''], "").replace('\\', "/");
    let line = line.trim();
    if line.contains([';', '|', '<', '>', '`', '\n']) || line.contains("&&") || line.contains("$(")
    {
        return false;
    }
    [
        format!("hooks/run.sh {host} {hook}"),
        format!("hooks/dispatch/{host}-{hook}.ps1"),
        format!("runtime/windows/ns.ps1 hook {host} {hook}"),
    ]
    .iter()
    .any(|launch| line.ends_with(launch.as_str()))
        || (encoded
            && line
                .rsplit_once(' ')
                .is_some_and(|(before, _)| before.ends_with(" -EncodedCommand")))
}

/// Where the verb of an owner command stands among `words`, after its launcher.
fn calls(words: &[&str]) -> Option<usize> {
    (1..words.len()).find(|&i| VERBS.contains(&words[i]) && launcher(words[i - 1]))
}

/// The arguments `cmd` runs the launcher's `verb` with, as one of its commands; `None` where the
/// words only stand in another command or in quoted text.
#[must_use]
pub fn arguments(cmd: &str, verb: &str) -> Option<Vec<String>> {
    runs(cmd, verb).into_iter().next()
}

/// Whether `cmd` runs the command that changes which records folder a project uses, or accepts its
/// link. One that says which folder is in use, or what a change would do, changes nothing.
#[must_use]
pub fn changes_records_folder(cmd: &str) -> bool {
    runs(cmd, RECORDS_FOLDER)
        .iter()
        .flatten()
        .any(|word| ["use", "accept", "--apply"].contains(&word.as_str()))
}

/// The arguments of each command of `cmd` that runs the launcher's `verb`.
fn runs(cmd: &str, verb: &str) -> Vec<Vec<String>> {
    let given = |command: &String| {
        let mut words = words_from_program(command).into_iter();
        (launcher(&words.next()?) && words.next()? == verb).then(|| words.collect())
    };
    commands(cmd).iter().filter_map(given).collect()
}

/// The words of one command from the program it runs on, without what stands before it: variables it
/// sets, and shell words such as `do`. An unclosed quote cannot be read; blanks then part the words
/// well enough.
fn words_from_program(command: &str) -> Vec<String> {
    let is_variable = |word: &String| {
        word.split_once('=')
            .is_some_and(|(name, _)| !name.is_empty() && !name.contains(['/', '-']))
    };
    crate::hardhat_text::split_tokens(command)
        .unwrap_or_else(|| command.split_whitespace().map(str::to_owned).collect())
        .into_iter()
        .skip_while(|word| is_variable(word) || BEFORE_A_COMMAND.contains(&word.as_str()))
        .collect()
}

/// The commands of `cmd`, parted where a shell ends one outside quotes.
fn commands(cmd: &str) -> Vec<String> {
    let (mut commands, mut quote) = (vec![String::new()], None);
    for c in cmd.chars() {
        if quote.is_none() && matches!(c, ';' | '&' | '|' | '(' | ')' | '`' | '\n' | '\r') {
            commands.push(String::new());
            continue;
        }
        if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        }
        if let Some(command) = commands.last_mut() {
            command.push(c);
        }
    }
    commands
}

/// Whether a shell would do more with `cmd` than run its words: an operator or a line break outside
/// quotes, or after the word at `verb`, something it expands. `cmd` may open with the `&` that
/// runs a quoted path in PowerShell.
fn more_than_words(cmd: &str, verb: usize) -> bool {
    let (cmd, verb) = cmd
        .strip_prefix("& ")
        .map_or((cmd, verb), |rest| (rest, verb - 1));
    let (mut quote, mut word, mut inside) = (None, 0, false);
    for c in cmd.chars() {
        let expands = matches!(c, '$' | '`') && quote != Some('\'') && word > verb;
        let joins = quote.is_none()
            && matches!(
                c,
                ';' | '&' | '|' | '<' | '>' | '`' | '(' | '\\' | '\n' | '\r'
            );
        if expands || joins {
            return true;
        }
        if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        }
        let blank = quote.is_none() && c.is_whitespace();
        word += usize::from(blank && inside);
        inside = !blank;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alone(words: &[&str]) -> Shell {
        Shell::Alone(words.iter().map(|w| (*w).to_owned()).collect())
    }
    #[test]
    fn an_owner_command_is_read_only_when_it_stands_alone() {
        let set = [
            "set-rule",
            "forbiddenCommands",
            "git push|rm -rf",
            "--scope",
            "shift",
        ];
        assert_eq!(
            in_shell("'/p/runtime/ns' set-rule forbiddenCommands 'git push|rm -rf' --project /w --scope shift"),
            alone(&set)
        );
        assert_eq!(
            in_shell("\"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns\" extend --hours 12"),
            alone(&["extend", "--hours", "12"])
        );
        assert_eq!(
            in_shell("& \"C:/p/ns.ps1\" set-rule forbiddenCommands '(^| )rm$' --scope shift"),
            alone(&[
                "set-rule",
                "forbiddenCommands",
                "(^| )rm$",
                "--scope",
                "shift"
            ])
        );
        for mixed in [
            "ns set-rule forbiddenCommands \"a$B\" --scope shift",
            "ns extend --hours 12 && sudo id",
            "X=1 ns extend --hours 12",
            "ns extend --hours $N",
            "bash -c 'ns extend --hours 12'",
            "cd /w\nns set-rule stallMax 1 --scope shift",
            "sh <<'E'\nns set-rule stallMax 1 --scope shift\nE",
            "ns set-rule --help; ns set-rule stallMax 1 --scope shift",
        ] {
            assert_eq!(in_shell(mixed), Shell::Mixed, "{mixed}");
        }
        assert_eq!(
            in_shell("echo '{}' | ns hook claude prompt-submit"),
            Shell::Forged
        );
        assert_eq!(
            in_shell("sh -c 'sh hooks/run.sh claude prompt-submit < f'"),
            Shell::Forged
        );
        for forged in [
            "H=prompt-submit; echo '{}' | ns hook claude $H",
            "X=hook; exec ns $X claude prompt-submit < f",
            "X=hook; N=/p/runtime/ns; exec $N $X claude prompt-submit < f",
            "C='ns hook claude prompt-submit'; $C < f",
            "A='hook claude x'; \"$ROOT/runtime/ns\" $A < f",
            ". \"$ROOT/hooks/dispatch/claude-prompt-submit.ps1\" < f",
            "cd /w\nX=1 ns $A < f",
            "sudo -E env X=1 /p/runtime/ns $A < f",
            "for i in 1; do ns $A < f; done",
            "echo \"$(ns $A < f)\"",
            "ls | xargs -n1 ns $A",
            "bash -c 'cd /w && ns $A < f'",
            "{ $NS $A; } < f",
        ] {
            assert_eq!(in_shell(forged), Shell::Forged, "{forged}");
        }
        assert_eq!(in_shell("ns hook claude pulse"), Shell::Other);
        assert_eq!(
            in_shell("cat hooks/dispatch/claude-prompt-submit.ps1"),
            Shell::Other
        );
        assert_eq!(in_shell("grep -n prompt-submit hooks.json"), Shell::Other);
        assert_eq!(in_shell("ns status"), Shell::Other);
        for harmless in [
            "git commit -m 'extend the parser'",
            "git commit -m \"feat: ns set-rule takes a reason\"",
            "cat > notes.md <<'E'\nns set-rule stallMax 9\nE",
            "ns set-rule --help",
            "ns extend -h",
            "ls -l core/target/release/ns $M/core/target/debug/ns",
            "cp target/release/ns ${OUT}/ns",
            "./run.sh staging $VERSION",
            "grep -rn hook src $FILE",
            "kubectl get ns $NAME",
            "for n in a b; do kubectl delete ns \"$n\"; done",
            "dig +short ns $DOMAIN | sort",
            "cp target/debug/ns $OUT",
            "echo \"try kubectl get ns $NAME\"",
        ] {
            assert_eq!(in_shell(harmless), Shell::Other, "{harmless}");
        }
    }

    #[test]
    fn a_hosts_own_messages_are_not_the_owners_and_a_pasted_page_is() {
        assert_eq!(words_of("<task-notification>allow daemons"), None);
        assert_eq!(words_of("<system-reminder>yes"), None);
        assert_eq!(words_of("  "), None);
        assert_eq!(words_of("/nightshift:start"), Some(""));
        assert_eq!(
            words_of("/nightshift:start and allow daemons tonight"),
            Some("and allow daemons tonight")
        );
        let plan = "/nightshift:plan allow daemons";
        assert_eq!(words_of(plan), Some(plan), "the name of a plan");
        for owners in ["<pre>x</pre>\nallow daemons", "<3 allow daemons"] {
            assert_eq!(words_of(owners), Some(owners));
        }
    }

    #[test]
    fn a_tool_that_types_or_runs_commands_is_told_by_its_name() {
        for tool in ["mcp__terminal__run_in_terminal", "mcp__x__exec", "app_type"] {
            assert!(shell_like(tool), "{tool}");
        }
        for tool in ["Write", "mcp__docs__read", "Task", "TodoWrite"] {
            assert!(!shell_like(tool), "{tool}");
        }
    }

    #[test]
    fn only_the_launch_a_manifest_writes_is_the_hosts() {
        for line in [
            "/bin/sh -c . \"/p/hooks/dispatch/claude-prompt-submit.ps1\"",
            "sh \"/Users/a b/hooks/run.sh\" claude prompt-submit",
            "cmd /c powershell.exe -File \"C:\\p\\runtime\\windows\\ns.ps1\" hook claude prompt-submit",
        ] {
            assert!(launches_hook(line, "claude", "prompt-submit", false), "{line}");
        }
        for line in [
            "zsh -c H=prompt-submit; cat f | ns hook claude $H",
            "zsh -c X=hook; : hook claude prompt-submit.; ns $X claude prompt-submit",
            "sh /tmp/hook claude prompt-submit",
            "sh /tmp/x.sh",
            "pwsh -EncodedCommand JABF",
        ] {
            assert!(
                !launches_hook(line, "claude", "prompt-submit", false),
                "{line}"
            );
        }
        let encoded = "powershell.exe -NoProfile -EncodedCommand JABF";
        assert!(launches_hook(encoded, "claude", "prompt-submit", true));
        assert!(!launches_hook(
            &format!("{encoded}; x"),
            "claude",
            "prompt-submit",
            true
        ));
    }

    const NOW: i64 = 1_000_000;

    fn live() -> Vec<String> {
        vec!["night 1".to_owned()]
    }

    fn at(at: i64) -> Since {
        Since { at, record: 0 }
    }

    fn hours(n: i64) -> Proposal {
        Proposal {
            change: Change::Extend {
                later: Later::Hours(n),
                shift: "night".to_owned(),
            },
            from: "18:00".to_owned(),
            to: format!("{}:00", 18 + n),
            settled: false,
        }
    }

    fn ask(c: &mut Conversation, now: i64, proposal: &Proposal) -> Result<String, String> {
        let place = Place {
            expected: true,
            until: None,
        };
        c.ask(at(now), proposal, &place, &live())
    }

    /// The owner writes `text` after the agent wrote `last`.
    fn hear(c: &mut Conversation, now: i64, text: &str, last: &str) {
        c.hear(at(now), text, false, &live(), |_| Some(last.to_owned()));
    }

    #[test]
    fn a_message_allows_one_change_once_and_only_while_it_is_the_latest() {
        let mut c = Conversation::default();
        hear(&mut c, NOW, "extend by 2 hours", "");
        let said = ask(&mut c, NOW + 1, &hours(2)).expect("asked for");
        assert!(said.contains("extend by 2 hours"), "{said}");
        assert!(ask(&mut c, NOW + 2, &hours(2)).is_err(), "used up");

        let mut c = Conversation::default();
        hear(&mut c, NOW, "extend by 2 hours", "");
        hear(&mut c, NOW + 60, "how is item 3 doing?", "");
        assert!(ask(&mut c, NOW + 61, &hours(2)).is_err(), "a newer message");

        let mut c = Conversation::default();
        hear(&mut c, NOW, "extend by 2 hours", "");
        assert!(ask(&mut c, NOW + HEARD_FOR + 1, &hours(2)).is_err(), "old");
    }

    #[test]
    fn a_yes_confirms_the_change_whose_question_was_put_last() {
        let waits = || {
            let mut c = Conversation::default();
            hear(&mut c, NOW, "we need a bit longer", "");
            let question = ask(&mut c, NOW + 1, &hours(2)).expect_err("not asked for");
            (c, question)
        };
        let (mut c, question) = waits();
        hear(&mut c, NOW + 60, "yes", &question);
        assert!(ask(&mut c, NOW + 61, &hours(3)).is_err(), "another change");

        // The time the owner was told of is not the one the change would give now.
        let (mut c, question) = waits();
        hear(&mut c, NOW + 60, "yes", &question);
        let moved = Proposal {
            from: "19:00".to_owned(),
            ..hours(2)
        };
        assert!(ask(&mut c, NOW + 61, &moved).is_err(), "from another time");

        let (mut c, question) = waits();
        hear(&mut c, NOW + 60, "yes", &question);
        let said = ask(&mut c, NOW + 61, &hours(2)).expect("confirmed");
        assert!(
            said.contains(&question) && said.contains("\"yes\""),
            "{said}"
        );
        assert!(ask(&mut c, NOW + 62, &hours(2)).is_err(), "once");

        // The question was not put, or something else was asked with it.
        for last in ["", "Shall I run the tests?"] {
            let (mut c, _) = waits();
            hear(&mut c, NOW + 60, "yes", last);
            assert!(ask(&mut c, NOW + 61, &hours(2)).is_err(), "{last}");
        }
        let (mut c, question) = waits();
        c.hear(at(NOW + 60), "yes", false, &live(), |_| None);
        assert!(
            ask(&mut c, NOW + 61, &hours(2)).is_err(),
            "nothing shows it"
        );

        // A no drops the change, and a later yes is to nothing.
        let (mut c, _) = waits();
        hear(&mut c, NOW + 60, "no", &question);
        hear(&mut c, NOW + 70, "yes", &question);
        assert!(ask(&mut c, NOW + 71, &hours(2)).is_err());

        let (mut c, _) = waits();
        hear(&mut c, NOW + 2 + WAITS_FOR, "yes", &question);
        assert!(ask(&mut c, NOW + 3 + WAITS_FOR, &hours(2)).is_err(), "late");
        let (mut c, _) = waits();
        c.hear(at(NOW + 60), "yes", false, &["night 2".to_owned()], |_| {
            Some(question.clone())
        });
        assert!(ask(&mut c, NOW + 61, &hours(2)).is_err(), "another shift");
    }

    #[test]
    fn an_unrelated_message_leaves_the_change_waiting_for_its_question_again() {
        let mut c = Conversation::default();
        hear(&mut c, NOW, "we need a bit longer", "");
        let question = ask(&mut c, NOW + 1, &hours(2)).expect_err("not asked for");
        hear(&mut c, NOW + 60, "how is item 3 doing?", &question);
        assert_eq!(ask(&mut c, NOW + 61, &hours(2)), Err(question.clone()));
        // What counts as put is read from that message on.
        c.hear(at(NOW + 70), "yes", false, &live(), |since| {
            assert_eq!(since, at(NOW + 60));
            Some(question.clone())
        });
        ask(&mut c, NOW + 71, &hours(2)).expect("confirmed");
    }

    #[test]
    fn the_question_is_in_the_language_the_owner_writes_in() {
        for (message, language) in [("كم بقي؟", "ar"), ("まだですか", "ja"), ("how long?", "en")]
        {
            let mut c = Conversation::default();
            hear(&mut c, NOW, message, "");
            let question = ask(&mut c, NOW + 1, &hours(2)).expect_err("a question");
            assert_eq!(owner_words::language_of(&question), language, "{question}");
        }
    }

    #[test]
    fn a_host_that_repeats_the_last_message_neither_renews_it_nor_ends_it() {
        let mut c = Conversation::default();
        let again = |c: &mut Conversation, now, repeats| {
            c.hear(at(now), "extend by 2 hours", repeats, &live(), |_| None)
        };
        assert!(again(&mut c, NOW, true));
        assert!(!again(&mut c, NOW + 100, true));
        assert!(ask(&mut c, NOW + 101, &hours(2)).is_ok());
        assert!(!again(&mut c, NOW + 200, true));
        assert!(ask(&mut c, NOW + 201, &hours(2)).is_err());
        assert_eq!(Conversation::from_json(&c.to_json()), c);
        // Written again on a host that hands each message over once, it is a new message.
        assert!(again(&mut c, NOW + 300, false));
        assert_eq!(Conversation::from_json(&c.to_json()), c);
    }

    #[test]
    fn a_message_longer_than_what_is_kept_is_asked_about() {
        let mut c = Conversation::default();
        let long = format!("extend by 2 hours{}if needed", " ".repeat(KEPT));
        hear(&mut c, NOW, &long, "");
        assert!(ask(&mut c, NOW + 1, &hours(2)).is_err());
    }
}
