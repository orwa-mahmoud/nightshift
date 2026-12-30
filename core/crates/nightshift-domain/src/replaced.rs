//! Names `ns` no longer takes, each with the current one, and where a shell command uses them: in
//! a call typed by hand, and in a command a scheduler keeps.

use std::iter::Peekable;
use std::str::Chars;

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
        .map(|arg| arg.split_once('=').map_or(arg.as_str(), |(flag, _)| flag))
        .find_map(|flag| flag_now(verb, flag).map(|now| (flag, now)))
        .map(|(old, now)| Replaced::Flag {
            verb: verb.to_owned(),
            old: old.to_owned(),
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
const SHELLS: [&str; 9] = [
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "su",
    "cmd",
    "powershell",
    "pwsh",
];

/// The options of a shell whose value is the next word, when it is given a script file.
const SHELL_VALUES: [&str; 5] = ["-o", "+o", "-executionpolicy", "-windowstyle", "-version"];

/// The shell's own words that stand before a command.
const KEYWORDS: [&str; 8] = ["!", "do", "elif", "else", "if", "then", "until", "while"];

/// The programs that start the one named after them: each with its options whose value is the next
/// word, and how many operands stand before that program.
const WRAPPERS: [(&str, &[&str], usize); 16] = [
    ("arch", &[], 0),
    ("caffeinate", &["-t", "-w"], 0),
    ("command", &[], 0),
    ("doas", &["-u", "-C"], 0),
    ("env", &["-u", "-C", "-P"], 0),
    ("exec", &["-a"], 0),
    ("flock", &["-w", "-E"], 1),
    ("ionice", &["-c", "-n"], 0),
    ("nice", &["-n"], 0),
    ("nohup", &[], 0),
    ("setsid", &[], 0),
    ("stdbuf", &["-i", "-o", "-e"], 0),
    ("sudo", &["-u", "-g", "-h", "-p"], 0),
    ("systemd-inhibit", &[], 0),
    ("time", &["-o", "-f"], 0),
    ("timeout", &["-s", "-k"], 1),
];

/// The commands that set the variables named after them.
const SETTERS: [&str; 4] = ["declare", "export", "readonly", "set"];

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

/// Every name in `commands` that `ns` no longer takes, each once, in the order they stand. The old
/// variable beside the current one changes nothing, so it is not one of them.
#[must_use]
pub fn in_commands(commands: &[Simple]) -> Vec<Replaced> {
    let mut found = Vec::new();
    let named = commands.iter().any(|c| sets(&c.words, VARIABLE.1));
    for command in commands {
        let set = !named && sets(&command.words, VARIABLE.0);
        let variable = set.then_some(Replaced::Variable {
            old: VARIABLE.0,
            now: VARIABLE.1,
        });
        let call = started(&command.words)
            .filter(|at| program_name(&command.words[*at]) == "ns")
            .and_then(|at| command.words[at + 1..].split_first())
            .and_then(|(verb, args)| in_call(verb, args));
        for one in variable.into_iter().chain(call) {
            if !found.contains(&one) {
                found.push(one);
            }
        }
    }
    found
}

/// Where in `words` the program they start stands: past the variables set for it, the shell's own
/// words, and the programs that only start another; a shell given a script stands for itself.
/// `None` when they start none.
#[must_use]
pub fn started(words: &[String]) -> Option<usize> {
    let mut at = 0;
    loop {
        at += words
            .get(at..)?
            .iter()
            .take_while(|w| variable_of(w).is_some() || KEYWORDS.contains(&w.as_str()))
            .count();
        let program = program_name(words.get(at)?);
        let (values, operands): (&[&str], usize) = if SHELLS.contains(&program) {
            if script_of(&words[at + 1..]).is_some() {
                return Some(at);
            }
            (&SHELL_VALUES, 0)
        } else if let Some((_, values, operands)) = WRAPPERS.iter().find(|w| w.0 == program) {
            (values, *operands)
        } else {
            return Some(at);
        };
        at += 1;
        while let Some(option) = words.get(at).filter(|w| w.len() > 1 && w.starts_with('-')) {
            let takes_one = values.iter().any(|v| v.eq_ignore_ascii_case(option));
            at += 1 + usize::from(takes_one);
            if option == "--" {
                break;
            }
        }
        at += operands;
    }
}

/// Whether a shell is named anywhere in `words`: it may run what the command is given as its input,
/// whatever its other arguments are called.
#[must_use]
pub(crate) fn names_shell(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| SHELLS.contains(&program_name(word).to_ascii_lowercase().as_str()))
}

/// The variable a word gives a value, as a POSIX shell spells it: `NAME=value`.
fn variable_of(word: &str) -> Option<&str> {
    let (name, _) = word.split_once('=')?;
    let fits = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (fits && name.bytes().next().is_some_and(|b| !b.is_ascii_digit())).then_some(name)
}

/// Whether a command gives `variable` a value for itself or for what follows it, as a POSIX shell,
/// `cmd` or `PowerShell` spells it. A word handed to another program is that program's own.
fn sets(words: &[String], variable: &str) -> bool {
    let at = started(words).unwrap_or(words.len());
    let program = words.get(at).map_or("", String::as_str);
    let given = if SETTERS.contains(&program) {
        words
    } else {
        &words[..at]
    };
    let power_shell = program.split_once('=').map_or(program, |(name, _)| name);
    given.iter().any(|w| variable_of(w) == Some(variable))
        || power_shell.strip_prefix("$env:") == Some(variable)
}

/// The program a word names: no folder, and none of the endings Windows adds.
#[must_use]
pub fn program_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    [".exe", ".ps1", ".cmd"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name)
}

/// Keeps `command`, and reads the script it hands a shell as commands of their own.
fn keep(command: Simple, depth: usize, out: &mut Vec<Simple>) {
    let script = started(&command.words)
        .filter(|at| depth < MAX_DEPTH && SHELLS.contains(&program_name(&command.words[*at])))
        .and_then(|at| script_of(&command.words[at + 1..]));
    if !command.words.is_empty() || !command.outputs.is_empty() {
        out.push(command);
    }
    match script {
        Some(Script::Line(line)) => read_line(&line, depth + 1, out),
        Some(Script::Words(words)) => keep(
            Simple {
                words,
                outputs: Vec::new(),
            },
            depth + 1,
            out,
        ),
        None => {}
    }
}

/// What a shell is handed to run.
enum Script {
    Line(String),
    /// A program and its arguments, the quotes already taken off.
    Words(Vec<String>),
}

/// The script among a shell's arguments: `-c` and its like, `-Command`, `-EncodedCommand`, or what
/// follows `cmd`'s `/c`.
fn script_of(args: &[String]) -> Option<Script> {
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let flag = word.to_ascii_lowercase();
        if flag == "-encodedcommand" {
            return words
                .next()
                .and_then(|text| decoded(text))
                .map(Script::Line);
        }
        if flag == "/c" || flag == "/k" {
            return match words.as_slice() {
                [] => None,
                [line] => Some(Script::Line(line.clone())),
                program => Some(Script::Words(program.to_vec())),
            };
        }
        let short = flag.starts_with('-') && !flag.starts_with("--");
        if flag == "-command" || (short && flag.len() <= 4 && flag.ends_with('c')) {
            return words.next().cloned().map(Script::Line);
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

/// Reads what stands in double quotes, up to the closing one.
fn read_quoted(reader: &mut Reader, chars: &mut Peekable<Chars<'_>>) {
    reader.open = true;
    while let Some(q) = chars.next().filter(|q| *q != '"') {
        let escaped = q == '\\' && matches!(chars.peek(), Some('"' | '\\' | '$' | '`'));
        reader
            .word
            .extend(if escaped { chars.next() } else { Some(q) });
    }
}

/// Reads a `>` and where it sends the stream.
fn read_output(reader: &mut Reader, chars: &mut Peekable<Chars<'_>>) {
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
                read_quoted(&mut reader, &mut chars);
            }
            // The command goes on in the next line.
            '\\' if chars.peek() == Some(&'\n') => {
                chars.next();
            }
            // A backslash before anything else is part of a Windows path.
            '\\' if chars
                .peek()
                .is_some_and(|n| n.is_whitespace() || "'\"\\".contains(*n)) =>
            {
                reader.word.extend(chars.next());
            }
            '>' => {
                read_output(&mut reader, &mut chars);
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
            "cp -r /opt/ns workers",
            "git -C ns log --run",
            "timeout 5 cp /opt/ns start-run",
            "echo bash -c 'ns start-run'",
            "make NIGHTSHIFT_RUN=night",
            "NIGHTSHIFT_RUN=night NIGHTSHIFT_SHIFT=night claude -p go",
        ] {
            assert_eq!(found(line), [""; 0], "{line}");
        }
    }

    #[test]
    fn a_call_is_found_behind_what_starts_it() {
        for line in [
            "nice -n 5 /opt/ns start-run",
            "env -u X A=b ns start-run",
            "timeout -k 5 10h caffeinate -i ns start-run",
            "flock /w/lock ns start-run",
            "if ! ns start-run; then exit 1; fi",
            "bash -o pipefail /opt/runtime/ns start-run",
            "powershell.exe -ExecutionPolicy Bypass -File C:\\ns\\ns.ps1 start-run",
            "cmd.exe /c \"C:\\My Tools\\ns.exe\" start-run",
            "cmd /c \"cd C:\\w & ns start-run\"",
            "ns status --run=night",
            "export NIGHTSHIFT_RUN=night",
        ] {
            assert_eq!(in_commands(&commands(line)).len(), 1, "{line}");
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
