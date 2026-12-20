//! Names `ns` no longer takes, each with the current one, and where a shell command uses them: in
//! a call typed by hand, and in a command a scheduler keeps.

use crate::base64;

/// Each verb `ns` no longer takes, and the current one.
const VERBS: [(&str, &str); 4] = [
    ("attempts", "competition"),
    ("start-helper", "start-agent"),
    ("start-run", "start-shift"),
    ("workers", "agents"),
];

/// Each flag no verb takes any more, and the current one.
const FLAGS: [(&str, &str); 2] = [("--from-run", "--from-shift"), ("--run", "--shift")];

/// Each flag one verb no longer takes, and the current one: `(verb, old, now)`.
const VERB_FLAGS: [(&str, &str, &str); 6] = [
    ("agents", "--worker", "--builder"),
    ("competition", "--lane", "--candidate"),
    ("competition", "--take", "--candidate"),
    ("schedule", "--run", "--start"),
    ("start-agent", "--attempt", "--candidate"),
    ("start-agent", "--worker", "--custom"),
];

/// The variable that named the shift a command works on, and the one that names it now.
const VARIABLE: (&str, &str) = ("NIGHTSHIFT_RUN", "NIGHTSHIFT_SHIFT");

/// A name in a call that `ns` no longer takes, and the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replaced {
    Verb {
        old: String,
        now: &'static str,
    },
    Flag {
        verb: String,
        old: String,
        now: &'static str,
    },
    Variable {
        old: &'static str,
        now: &'static str,
    },
}

/// The first name in a call of `verb` with `args` that `ns` no longer takes; `None` for any other
/// call. What follows `--` belongs to the host's own command line.
#[must_use]
pub fn in_call(verb: &str, args: &[String]) -> Option<Replaced> {
    if let Some((old, now)) = VERBS.iter().find(|(old, _)| *old == verb) {
        return Some(Replaced::Verb {
            old: (*old).to_owned(),
            now,
        });
    }
    args.iter()
        .take_while(|a| *a != "--")
        .find_map(|arg| flag_now(verb, arg).map(|now| (arg, now)))
        .map(|(old, now)| Replaced::Flag {
            verb: verb.to_owned(),
            old: old.clone(),
            now,
        })
}

fn flag_now(verb: &str, flag: &str) -> Option<&'static str> {
    VERB_FLAGS
        .iter()
        .find(|(on, old, _)| *on == verb && *old == flag)
        .map(|(_, _, now)| *now)
        .or_else(|| {
            FLAGS
                .iter()
                .find(|(old, _)| *old == flag)
                .map(|(_, now)| *now)
        })
}

/// One simple command: its words with the quotes taken off, and the files its output goes to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Simple {
    pub words: Vec<String>,
    pub outputs: Vec<String>,
}

/// How deep a shell inside a shell is read.
const MAX_DEPTH: usize = 4;

/// The shells whose script argument is a command line of its own.
const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "dash", "ksh", "powershell", "pwsh"];

/// The simple commands of a command line, a shell's own script included. Quoted text stays one
/// word, so a prompt that mentions a command is not a call of it.
#[must_use]
pub fn commands(line: &str) -> Vec<Simple> {
    let mut out = Vec::new();
    read_line(line, 0, &mut out);
    out
}

/// The simple commands of a program started with `words` as its own argument list.
#[must_use]
pub fn program(words: &[String]) -> Vec<Simple> {
    let mut out = Vec::new();
    keep(
        Simple {
            words: words.to_vec(),
            outputs: Vec::new(),
        },
        0,
        &mut out,
    );
    out
}

/// Every name in `commands` that `ns` no longer takes, each once, in the order they stand.
#[must_use]
pub fn in_commands(commands: &[Simple]) -> Vec<Replaced> {
    let mut found = Vec::new();
    for command in commands {
        let set = command.words.iter().any(|w| sets_variable(w));
        let variable = set.then_some(Replaced::Variable {
            old: VARIABLE.0,
            now: VARIABLE.1,
        });
        let call = command
            .words
            .iter()
            .position(|w| program_name(w) == "ns")
            .and_then(|at| command.words.get(at + 1..))
            .and_then(|rest| rest.split_first())
            .and_then(|(verb, args)| in_call(verb, args));
        for one in variable.into_iter().chain(call) {
            if !found.contains(&one) {
                found.push(one);
            }
        }
    }
    found
}

/// Whether the word gives the old variable a value, as a POSIX shell or `PowerShell` spells it.
fn sets_variable(word: &str) -> bool {
    let name = word.split_once('=').map_or(word, |(name, _)| name);
    name.strip_prefix("$env:") == Some(VARIABLE.0) || (word.contains('=') && name == VARIABLE.0)
}

/// The program a word names: no folder, and none of the endings Windows adds.
fn program_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    [".exe", ".ps1", ".cmd"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name)
}

/// Keeps `command`, and reads the script it hands a shell as commands of their own.
fn keep(command: Simple, depth: usize, out: &mut Vec<Simple>) {
    let shell = command
        .words
        .iter()
        .position(|w| SHELLS.contains(&program_name(w)));
    let script = shell
        .filter(|_| depth < MAX_DEPTH)
        .and_then(|at| script_of(&command.words[at + 1..]));
    if !command.words.is_empty() || !command.outputs.is_empty() {
        out.push(command);
    }
    if let Some(script) = script {
        read_line(&script, depth + 1, out);
    }
}

/// The script among a shell's arguments: `-c` and its like, `-Command`, or `-EncodedCommand`.
fn script_of(args: &[String]) -> Option<String> {
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let flag = word.to_ascii_lowercase();
        if flag == "-encodedcommand" {
            return words.next().and_then(|text| decoded(text));
        }
        let short = flag.starts_with('-') && !flag.starts_with("--");
        if flag == "-command" || (short && flag.len() <= 4 && flag.ends_with('c')) {
            return words.next().cloned();
        }
    }
    None
}

/// What `PowerShell`'s `-EncodedCommand` holds: base64 of UTF-16LE.
#[must_use]
pub fn decoded(text: &str) -> Option<String> {
    let units: Vec<u16> = base64::decode(text)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&units).ok()
}

/// Reads a command line into its simple commands.
fn read_line(line: &str, depth: usize, out: &mut Vec<Simple>) {
    let mut reader = Reader::default();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                reader.open = true;
                reader
                    .word
                    .extend(chars.by_ref().take_while(|q| *q != '\''));
            }
            '"' => {
                reader.open = true;
                while let Some(q) = chars.next().filter(|q| *q != '"') {
                    let escaped = q == '\\' && matches!(chars.peek(), Some('"' | '\\' | '$' | '`'));
                    reader
                        .word
                        .extend(if escaped { chars.next() } else { Some(q) });
                }
            }
            // A backslash before anything else is part of a Windows path.
            '\\' if chars
                .peek()
                .is_some_and(|n| n.is_whitespace() || "'\"\\".contains(*n)) =>
            {
                reader.word.extend(chars.next());
            }
            '>' => {
                // The number or the star in front says which stream is sent.
                if reader.word.chars().all(|w| w.is_ascii_digit() || w == '*') {
                    reader.word.clear();
                }
                reader.end_word();
                if chars.peek() == Some(&'>') {
                    chars.next();
                }
                // `>&1` sends one stream to another, not to a file.
                if chars.peek() == Some(&'&') {
                    chars.next();
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                } else {
                    reader.to_file = true;
                }
            }
            ';' | '&' | '|' | '(' | ')' | '{' | '}' | '\n' => {
                keep(reader.end_command(), depth, out);
            }
            '#' if !reader.open && reader.word.is_empty() => {
                while chars.next().is_some_and(|n| n != '\n') {}
                keep(reader.end_command(), depth, out);
            }
            c if c.is_whitespace() => reader.end_word(),
            c => reader.word.push(c),
        }
    }
    keep(reader.end_command(), depth, out);
}

/// The command being read, and the word under construction.
#[derive(Default)]
struct Reader {
    command: Simple,
    word: String,
    /// Whether the word has a quoted part, so an empty one still counts.
    open: bool,
    /// Whether the next word is the file the output goes to.
    to_file: bool,
}

impl Reader {
    fn end_word(&mut self) {
        let word = std::mem::take(&mut self.word);
        if word.is_empty() && !std::mem::take(&mut self.open) {
            return;
        }
        self.open = false;
        if std::mem::take(&mut self.to_file) {
            self.command.outputs.push(word);
        } else {
            self.command.words.push(word);
        }
    }

    fn end_command(&mut self) -> Simple {
        self.end_word();
        self.to_file = false;
        std::mem::take(&mut self.command)
    }
}

#[cfg(test)]
mod tests {
    use super::{commands, in_call, in_commands, program, Replaced};

    fn call(words: &[&str]) -> Option<Replaced> {
        let args: Vec<String> = words[1..].iter().map(|a| (*a).to_owned()).collect();
        in_call(words[0], &args)
    }

    fn now(found: &Replaced) -> &'static str {
        match found {
            Replaced::Verb { now, .. }
            | Replaced::Flag { now, .. }
            | Replaced::Variable { now, .. } => now,
        }
    }

    #[test]
    fn a_name_no_longer_taken_is_answered_with_the_current_one() {
        for (words, current) in [
            (&["start-run", "--plan", "night"][..], "start-shift"),
            (&["status", "--run", "night"], "--shift"),
            (&["schedule", "show", "--run", "r123"], "--start"),
            (&["plan-new", "--from-run", "night"], "--from-shift"),
            (&["competition", "judge", "--take", "2"], "--candidate"),
            (&["start-agent", "--worker", "local"], "--custom"),
        ] {
            assert_eq!(call(words).as_ref().map(now), Some(current), "{words:?}");
        }
    }

    #[test]
    fn current_names_and_a_hosts_own_flags_pass() {
        assert_eq!(call(&["start-shift", "--plan", "night"]), None);
        assert_eq!(
            call(&["start-agent", "--item", "ab12", "--", "--run", "--worker"]),
            None
        );
    }

    #[test]
    fn a_kept_command_names_what_it_still_uses() {
        let found = |line: &str| -> Vec<&'static str> {
            in_commands(&commands(line)).iter().map(now).collect()
        };
        assert_eq!(
            found("cd '/w/it'\\''s mine' && nice '/opt/nightshift/runtime/ns' start-run --plan x >> /tmp/l 2>&1"),
            ["start-shift"]
        );
        assert_eq!(
            found("cd /w && NIGHTSHIFT_RUN='night' claude -p '/nightshift:start' >> /w/l 2>&1  # nightshift:w-1"),
            ["NIGHTSHIFT_SHIFT"]
        );
        assert_eq!(
            found("bash -lc \"cd /w; ns status --run night\""),
            ["--shift"]
        );
        assert_eq!(
            found("& { Set-Location -LiteralPath 'C:\\w'; $env:NIGHTSHIFT_RUN = 'night'; & 'C:\\ns\\runtime\\windows\\ns.ps1' start-run --plan x *>> 'C:\\w\\l' }"),
            ["NIGHTSHIFT_SHIFT", "start-shift"]
        );
        // What works, what only mentions a name, and another program's own flags.
        for line in [
            "cd /w && NIGHTSHIFT_SHIFT='night' claude -p '/nightshift:start' >> /w/l 2>&1",
            "cd /w && claude -p 'run ns start-run --plan x' # ns start-run",
            "cd /opt/ns && make --run night",
        ] {
            assert_eq!(found(line), [""; 0], "{line}");
        }
    }

    #[test]
    fn a_command_is_read_with_the_files_it_writes_to() {
        let read =
            commands("cd \"/w/a \\\"b\\\"\" && claude -p '/nightshift:start' >> '/w/run/l' 2>&1");
        assert_eq!(read[0].words, ["cd", "/w/a \"b\""]);
        assert_eq!(read[1].words, ["claude", "-p", "/nightshift:start"]);
        assert_eq!(read[1].outputs, ["/w/run/l"]);
        let started = program(&["/bin/sh", "-c", "ns start-run > /w/out"].map(str::to_owned));
        assert_eq!(started[1].words, ["ns", "start-run"]);
        assert_eq!(started[1].outputs, ["/w/out"]);
        let hidden = crate::base64::encode(
            &"& 'C:\\ns.exe' start-run"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<u8>>(),
        );
        let task = commands(&format!(
            "powershell.exe -NoProfile -EncodedCommand {hidden}"
        ));
        assert_eq!(
            in_commands(&task).iter().map(now).collect::<Vec<_>>(),
            ["start-shift"]
        );
    }
}
