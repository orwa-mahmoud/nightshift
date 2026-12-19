//! What ties a change of an armed shift's rules or deadline to the owner's own words: the two
//! commands that make such a change, the words of a rule a message has to name, and the messages a
//! conversation's owner wrote.
//!
//! The text is checked, never understood. A message that names the rule counts, whatever it says
//! about it: that the owner meant this change, and not its opposite, is the agent's to read.

use serde_json::{json, Value};

/// The command that moves an armed shift's deadline later.
pub const EXTEND: &str = "extend";
/// The command that sets one rule.
pub const SET_RULE: &str = "set-rule";
/// The commands that need the owner's request while a shift is armed.
pub const VERBS: [&str; 2] = [EXTEND, SET_RULE];

/// How long a message of the owner's answers for a change, in seconds: long enough to settle a
/// question about it, short enough that the words a night began with do not last the night.
pub const HEARD_FOR: i64 = 60 * 60;
/// The most characters of a message the records keep.
const KEPT: usize = 2_000;
/// The most characters of a message the shift log quotes.
const QUOTED: usize = 200;
/// How many letters two words share at their start to be one word in two forms.
const STEM: usize = 5;
/// The shortest part of a rule's name that says which rule it is.
const SHORTEST: usize = 3;
/// Parts of a rule's name that many rules share, so a message with one names none of them.
const SHARED_WORDS: [&str; 6] = [
    "policy", "pattern", "shift", "shifts", "commands", "enabled",
];
/// What a message about the length of a shift says, beside the number of hours.
const LENGTH_WORDS: [&str; 6] = ["extend", "hours", "deadline", "longer", "until", "time"];

/// One message the owner wrote in a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// When it was sent, as a UNIX epoch.
    pub at: i64,
    pub text: String,
}

impl Heard {
    /// A message as the records keep it.
    #[must_use]
    pub fn new(at: i64, text: &str) -> Self {
        Self {
            at,
            text: text.chars().take(KEPT).collect(),
        }
    }

    /// Whether the message still answers for a change made at `now`.
    #[must_use]
    pub fn stands(&self, now: i64) -> bool {
        (0..=HEARD_FOR).contains(&(now - self.at))
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "at": self.at, "text": self.text })
    }

    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            at: v.get("at")?.as_i64()?,
            text: v.get("text")?.as_str()?.to_owned(),
        })
    }
}

/// The owner's words in `prompt`; `None` when it holds none: an empty one, a command with nothing
/// after it, or a text that opens with a tag, the way a host hands the agent a background task's
/// result or another agent's message.
#[must_use]
pub fn words_of(prompt: &str) -> Option<&str> {
    let text = prompt.trim();
    let tagged = text
        .strip_prefix('<')
        .is_some_and(|t| t.starts_with(|c: char| c.is_ascii_alphabetic()));
    if tagged {
        return None;
    }
    let said = if text.starts_with(['/', '$']) {
        text.split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim())
    } else {
        text
    };
    (!said.is_empty()).then_some(said)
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

/// The words of a message or a name, in lower case: a camel-case name is several.
fn words(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut lower = false;
    for c in text.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && lower) {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut()
                .expect("a word is open")
                .extend(c.to_lowercase());
        }
        lower = c.is_lowercase();
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Whether two words are one word, or two forms of one: `packages` and `package`.
fn same_word(a: &str, b: &str) -> bool {
    let stem = |w: &str| w.chars().take(STEM).collect::<String>();
    a == b || (a.chars().count() >= STEM && b.chars().count() >= STEM && stem(a) == stem(b))
}

fn says(message: &str, wanted: &[String]) -> bool {
    let said = words(message);
    wanted.iter().any(|w| said.iter().any(|s| same_word(s, w)))
}

/// Whether `message` names the rule `rule`, whole or by a word of its name.
#[must_use]
pub fn names_rule(message: &str, rule: &str) -> bool {
    let wanted: Vec<String> = words(rule)
        .into_iter()
        .filter(|w| w.chars().count() >= SHORTEST && !SHARED_WORDS.contains(&w.as_str()))
        .collect();
    message.to_lowercase().contains(&rule.to_lowercase()) || says(message, &wanted)
}

/// Whether `message` speaks of how long the shift runs: the number of hours, or a word for it.
#[must_use]
pub fn names_length(message: &str, hours: Option<&str>) -> bool {
    let wanted: Vec<String> = LENGTH_WORDS
        .into_iter()
        .chain(hours)
        .map(str::to_owned)
        .collect();
    says(message, &wanted)
}

/// Whether `message` speaks of the change `call` makes.
#[must_use]
pub fn names_change(message: &str, call: &[String]) -> bool {
    match call.split_first() {
        Some((verb, rest)) if verb == EXTEND => {
            let hours = rest
                .iter()
                .position(|a| a == "--hours")
                .and_then(|i| rest.get(i + 1));
            names_length(message, hours.map(String::as_str))
        }
        Some((verb, rest)) if verb == SET_RULE => {
            rest.first().is_some_and(|rule| names_rule(message, rule))
        }
        _ => false,
    }
}

/// A call as it is compared: the verb and its arguments, without the project a launcher adds.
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

/// Whether `words` run the hook that records the owner's messages: `ns hook <host> <hook>`, or the
/// manifests' `run.sh <host> <hook>`.
fn feeds_hook(words: &[&str]) -> bool {
    words
        .windows(3)
        .any(|w| MESSAGE_HOOKS.contains(&w[2]) && (w[0] == "hook" || w[0].ends_with("run.sh")))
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
    fn a_message_answers_only_for_the_rule_it_names() {
        for (message, rule) in [
            ("allow daemons for this shift", "elevation.daemons.policy"),
            (
                "let it install a global package",
                "elevation.global-packages.policy",
            ),
            ("stop forbidding git push", "forbiddenCommands"),
            ("اسمح بـ sudo الآن", "elevation.sudo.policy"),
            ("set STALLMAX to 4", "stallMax"),
        ] {
            assert!(names_rule(message, rule), "{message} names {rule}");
        }
        for (message, rule) in [
            ("start the shift", "elevation.daemons.policy"),
            (
                "keep going, and run this command again",
                "forbiddenCommands",
            ),
            ("allow containers", "elevation.sudo.policy"),
            ("yes", "toolDeny.WebSearch"),
        ] {
            assert!(!names_rule(message, rule), "{message} does not name {rule}");
        }
        assert!(names_length("مدد 12 ساعة", Some("12")));
        assert!(!names_length("how is item 3 doing?", Some("12")));
    }

    #[test]
    fn a_hosts_own_messages_and_bare_commands_are_not_the_owners_words() {
        assert_eq!(words_of("<task-notification>allow daemons"), None);
        assert_eq!(words_of("/nightshift:start"), None);
        assert_eq!(
            words_of("/nightshift:start allow daemons"),
            Some("allow daemons")
        );
        assert_eq!(words_of(" allow daemons "), Some("allow daemons"));
        assert_eq!(words_of("<3 allow daemons"), Some("<3 allow daemons"));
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
        assert_eq!(in_shell("grep -n prompt-submit hooks.json"), Shell::Other);
        assert_eq!(in_shell("ns status"), Shell::Other);
        assert_eq!(in_shell("git commit -m 'extend the parser'"), Shell::Other);
    }

    #[test]
    fn a_message_stops_answering_after_an_hour() {
        let heard = Heard::new(1_000, "allow daemons");
        assert!(heard.stands(1_000 + HEARD_FOR));
        assert!(!heard.stands(1_001 + HEARD_FOR));
        assert!(!heard.stands(999));
        assert_eq!(Heard::from_json(&heard.to_json()), Some(heard));
    }
}
