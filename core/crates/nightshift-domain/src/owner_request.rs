//! What ties a change of an armed shift's rules or deadline to the owner's own words: the two
//! commands that make such a change, the exact change each names, and what one conversation holds of
//! it: the owner's latest message, and the one change that waits for their yes.
//!
//! A message allows one change, once, and only while it is the owner's latest. It does so by stating
//! that change plainly ([`crate::owner_words`]), or by answering yes to the question that named it.

use serde_json::{json, Value};

use crate::owner_words::{self, Place};

/// The command that moves an armed shift's deadline later.
pub const EXTEND: &str = "extend";
/// The command that sets one rule.
pub const SET_RULE: &str = "set-rule";
/// The commands that need the owner's request while a shift is armed.
pub const VERBS: [&str; 2] = [EXTEND, SET_RULE];

/// How long the owner's latest message allows the change it asks for, in seconds.
pub const HEARD_FOR: i64 = 60 * 60;
/// How long a change waits for the owner's yes, in seconds.
pub const WAITS_FOR: i64 = 30 * 60;
/// Within how many seconds the same words from a host are one message handed over twice.
const SAME_MESSAGE: i64 = 5;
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
        }
        .to_string()
    }

    /// Whether the change reaches every shift of the project.
    #[must_use]
    pub fn for_project(&self) -> bool {
        matches!(self, Self::Rule { shift: None, .. })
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
}

impl Heard {
    fn new(at: i64, text: &str) -> Self {
        Self {
            at,
            text: text.chars().take(KEPT).collect(),
            cut: text.chars().nth(KEPT).is_some(),
            used: false,
        }
    }

    /// Whether the message still answers for a change made at `now`.
    #[must_use]
    pub fn stands(&self, now: i64) -> bool {
        (0..=HEARD_FOR).contains(&(now - self.at))
    }

    fn to_json(&self) -> Value {
        json!({ "at": self.at, "text": self.text, "cut": self.cut, "used": self.used })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            at: v.get("at")?.as_i64()?,
            text: v.get("text")?.as_str()?.to_owned(),
            cut: v.get("cut")?.as_bool()?,
            used: v.get("used")?.as_bool()?,
        })
    }
}

/// A change that waits for the owner's yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// When it was asked, as a UNIX epoch.
    pub at: i64,
    /// [`Change::key`] of the change.
    pub key: String,
    /// The question that names the change.
    pub question: String,
    /// The armed shifts it was asked under, each by what tells it from a later one of its name.
    pub shifts: Vec<String>,
}

impl Waiting {
    /// Whether the change can still be confirmed at `now`, while the shifts `live` are armed.
    #[must_use]
    pub fn stands(&self, now: i64, live: &[String]) -> bool {
        (0..=WAITS_FOR).contains(&(now - self.at)) && self.shifts.iter().any(|s| live.contains(s))
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "at": self.at, "key": self.key, "question": self.question, "shifts": self.shifts })
    }

    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        let text = |name: &str| v.get(name)?.as_str().map(str::to_owned);
        Some(Self {
            at: v.get("at")?.as_i64()?,
            key: text("key")?,
            question: text("question")?,
            shifts: v
                .get("shifts")?
                .as_array()?
                .iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect(),
        })
    }
}

/// What one conversation holds of the owner's requests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversation {
    pub heard: Option<Heard>,
    pub waiting: Option<Waiting>,
    /// The change the latest message confirmed, by its key, and how it was said.
    confirmed: Option<(String, String)>,
    /// The conversation's agent was started without a person, so nobody's message is heard there.
    pub nobody: bool,
}

impl Conversation {
    /// The owner wrote `text` at `now`: it confirms the change that waits or drops it, and ends
    /// what every earlier message allowed. `repeats` says the host hands over the last message
    /// again at every step. False when this is the last message again.
    pub fn hear(&mut self, now: i64, text: &str, repeats: bool, live: &[String]) -> bool {
        let mut message = Heard::new(now, text);
        let again = self.heard.as_ref().is_some_and(|last| {
            last.text == message.text && (repeats || now - last.at <= SAME_MESSAGE)
        });
        if again {
            return false;
        }
        let before = self.heard.take().map_or_default(|h| h.text);
        self.confirmed = self
            .waiting
            .take()
            .filter(|w| w.stands(now, live) && owner_words::agrees(text))
            .map(|w| {
                let first = if before.is_empty() {
                    String::new()
                } else {
                    format!("after \"{}\", ", quoted(&before))
                };
                let said = format!(
                    "confirmed: {first}the owner was asked \"{}\" and answered \"{}\"",
                    w.question,
                    quoted(text)
                );
                (w.key, said)
            });
        message.used = self.confirmed.is_some();
        self.heard = Some(message);
        self.nobody = false;
        true
    }

    /// How the owner's latest message allows `change` at `now`, which uses the message up; or
    /// `None`, and the change then waits for their yes to `question`.
    pub fn ask(
        &mut self,
        now: i64,
        change: &Change,
        place: &Place,
        question: &str,
        live: &[String],
    ) -> Option<String> {
        let key = change.key();
        if let Some(heard) = self.heard.as_mut().filter(|h| h.stands(now)) {
            if self.confirmed.as_ref().is_some_and(|(k, _)| *k == key) {
                return self.confirmed.take().map(|(_, said)| said);
            }
            if !heard.used && !heard.cut && owner_words::states(&heard.text, change, place) {
                heard.used = true;
                self.waiting = None;
                return Some(format!(
                    "said outright: the owner wrote \"{}\"",
                    quoted(&heard.text)
                ));
            }
        }
        let asked_already = self
            .waiting
            .as_ref()
            .is_some_and(|w| w.key == key && w.stands(now, live));
        if !asked_already {
            self.waiting = Some(Waiting {
                at: now,
                key,
                question: question.to_owned(),
                shifts: live.to_vec(),
            });
        }
        None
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

/// The owner's words in `prompt`, empty for a command with nothing after it; `None` when the host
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
    if text.starts_with(['/', '$']) {
        return Some(
            text.split_once(char::is_whitespace)
                .map_or("", |(_, rest)| rest.trim()),
        );
    }
    (!text.is_empty()).then_some(text)
}

/// `text` as the shift log quotes it: one line, cut short.
#[must_use]
pub fn quoted(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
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

/// Reads `cmd` for a call of an owner command.
#[must_use]
pub fn in_shell(cmd: &str) -> Shell {
    let cmd = cmd.trim();
    // An unclosed quote cannot be read; blanks then part the words well enough to look for a call.
    let tokens = crate::hardhat_text::split_tokens(cmd)
        .unwrap_or_else(|| cmd.split_whitespace().map(str::to_owned).collect());
    let words: Vec<&str> = tokens.iter().map(String::as_str).collect();
    // A shell handed the command as one quoted text runs it too.
    let texts: Vec<Vec<&str>> = words
        .iter()
        .map(|t| t.split_whitespace().collect::<Vec<_>>())
        .filter(|parts| parts.len() > 1)
        .collect();
    if feeds_hook(&words) || texts.iter().any(|t| feeds_hook(t)) {
        return Shell::Forged;
    }
    let inner = texts.iter().any(|t| calls(t).is_some());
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
    Shell::Alone(call(words[at], &tokens[at + 1..]))
}

/// Whether `words` run the hook that records the owner's messages: `ns hook <host> <hook>`, the
/// manifests' `run.sh <host> <hook>`, or the file a manifest names it by. A hook whose name the
/// shell works out counts: it cannot be read here.
fn feeds_hook(words: &[&str]) -> bool {
    let named = |w: &str| MESSAGE_HOOKS.contains(&w) || w.contains(['$', '`']);
    let by_name = words
        .windows(3)
        .any(|w| named(w[2]) && (w[0] == "hook" || w[0].ends_with("run.sh")));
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

/// Whether the command line of a process that runs a hook for its host is the launch of the hook
/// `hook` of `host`, as the manifests write it.
#[must_use]
pub fn launches_hook(line: &str, host: &str, hook: &str) -> bool {
    let line = line.replace(['"', '\''], "");
    ["run.sh", "hook"]
        .iter()
        .any(|entry| line.contains(&format!("{entry} {host} {hook}")))
        || line
            .split_whitespace()
            .any(|w| w.ends_with(&format!("{host}-{hook}.ps1")))
        // A manifest for Windows hands PowerShell the launch encoded.
        || line.contains("-EncodedCommand")
}

/// Where the verb of an owner command stands among `words`, after its launcher.
fn calls(words: &[&str]) -> Option<usize> {
    (1..words.len()).find(|&i| VERBS.contains(&words[i]) && launcher(words[i - 1]))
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
            ". \"$ROOT/hooks/dispatch/claude-prompt-submit.ps1\" < f",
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
        assert_eq!(in_shell("git commit -m 'extend the parser'"), Shell::Other);
    }

    #[test]
    fn a_hosts_own_messages_are_not_the_owners_and_a_pasted_page_is() {
        assert_eq!(words_of("<task-notification>allow daemons"), None);
        assert_eq!(words_of("<system-reminder>yes"), None);
        assert_eq!(words_of("  "), None);
        assert_eq!(words_of("/nightshift:status"), Some(""));
        assert_eq!(
            words_of("/nightshift:start and allow daemons tonight"),
            Some("and allow daemons tonight")
        );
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
    fn a_hook_started_by_a_shell_that_does_not_name_it_is_not_the_hosts() {
        for line in [
            "/bin/sh -c . \"/p/hooks/dispatch/claude-prompt-submit.ps1\"",
            "sh \"/p/hooks/run.sh\" claude prompt-submit",
        ] {
            assert!(launches_hook(line, "claude", "prompt-submit"), "{line}");
        }
        for line in [
            "zsh -c H=prompt-submit; cat f | ns hook claude $H",
            "sh /tmp/x.sh",
        ] {
            assert!(!launches_hook(line, "claude", "prompt-submit"), "{line}");
        }
    }

    const NOW: i64 = 1_000_000;

    fn live() -> Vec<String> {
        vec!["night 1".to_owned()]
    }

    fn hours(n: i64) -> Change {
        Change::Extend {
            later: Later::Hours(n),
            shift: "night".to_owned(),
        }
    }

    fn place() -> Place {
        Place {
            shift: "night".to_owned(),
            expected: true,
            ..Place::default()
        }
    }

    fn ask(c: &mut Conversation, now: i64, change: &Change) -> Option<String> {
        c.ask(now, change, &place(), "Extend it?", &live())
    }

    #[test]
    fn a_message_allows_one_change_once_and_only_while_it_is_the_latest() {
        let mut c = Conversation::default();
        c.hear(NOW, "extend by 2 hours", false, &live());
        let said = ask(&mut c, NOW + 1, &hours(2)).expect("stated");
        assert!(said.contains("extend by 2 hours"), "{said}");
        assert_eq!(ask(&mut c, NOW + 2, &hours(2)), None, "used up");

        let mut c = Conversation::default();
        c.hear(NOW, "extend by 2 hours", false, &live());
        c.hear(NOW + 60, "how is item 3 doing?", false, &live());
        assert_eq!(ask(&mut c, NOW + 61, &hours(2)), None, "a newer message");

        let mut c = Conversation::default();
        c.hear(NOW, "extend by 2 hours", false, &live());
        assert_eq!(ask(&mut c, NOW + HEARD_FOR + 1, &hours(2)), None, "old");
    }

    #[test]
    fn the_next_message_confirms_a_waiting_change_or_drops_it() {
        let waits = || {
            let mut c = Conversation::default();
            c.hear(NOW, "we need a bit longer", false, &live());
            assert_eq!(ask(&mut c, NOW + 1, &hours(2)), None);
            c
        };
        let mut c = waits();
        c.hear(NOW + 60, "yes", false, &live());
        assert_eq!(ask(&mut c, NOW + 61, &hours(3)), None, "another change");
        let mut c = waits();
        c.hear(NOW + 60, "yes", false, &live());
        let said = ask(&mut c, NOW + 61, &hours(2)).expect("confirmed");
        assert!(
            said.contains("we need a bit longer") && said.contains("\"yes\""),
            "{said}"
        );
        assert_eq!(ask(&mut c, NOW + 62, &hours(2)), None, "once");

        for answer in ["no", "yes, wait, cancel that", "what is left?"] {
            let mut c = waits();
            c.hear(NOW + 60, answer, false, &live());
            c.hear(NOW + 70, "yes", false, &live());
            assert_eq!(ask(&mut c, NOW + 71, &hours(2)), None, "{answer}");
        }
        let mut c = waits();
        c.hear(NOW + 2 + WAITS_FOR, "yes", false, &live());
        assert_eq!(ask(&mut c, NOW + 3 + WAITS_FOR, &hours(2)), None, "late");
        let mut c = waits();
        c.hear(NOW + 60, "yes", false, &["night 2".to_owned()]);
        assert_eq!(ask(&mut c, NOW + 61, &hours(2)), None, "another shift");
    }

    #[test]
    fn a_host_that_repeats_the_last_message_neither_renews_it_nor_ends_it() {
        let mut c = Conversation::default();
        assert!(c.hear(NOW, "extend by 2 hours", true, &live()));
        assert!(!c.hear(NOW + 100, "extend by 2 hours", true, &live()));
        assert!(ask(&mut c, NOW + 101, &hours(2)).is_some());
        assert!(!c.hear(NOW + 200, "extend by 2 hours", true, &live()));
        assert_eq!(ask(&mut c, NOW + 201, &hours(2)), None);
        // Written again on a host that hands each message over once, it is a new message.
        assert!(c.hear(NOW + 300, "extend by 2 hours", false, &live()));
        assert_eq!(Conversation::from_json(&c.to_json()), c);
    }

    #[test]
    fn a_message_longer_than_what_is_kept_is_asked_about() {
        let mut c = Conversation::default();
        let long = format!("extend by 2 hours. {}", "please. ".repeat(400));
        c.hear(NOW, &long, false, &live());
        assert_eq!(ask(&mut c, NOW + 1, &hours(2)), None);
    }
}
