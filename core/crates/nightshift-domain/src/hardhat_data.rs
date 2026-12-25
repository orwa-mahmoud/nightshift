//! A shell command without its data, as the guard's patterns read it: what a command prints or
//! searches for, the bodies of data heredocs and the comments name commands and run none. What a
//! substitution runs inside them stays, and so does everything after them.

use std::iter::Peekable;
use std::str::Chars;

use crate::git_calls::{git_calls, GLOBAL_VALUES};
use crate::hardhat_heredoc::reduce_data_heredocs;

/// The commands whose words are text they print or look for.
const PRINT_OR_SEARCH: [&str; 9] = [
    "echo",
    "printf",
    "grep",
    "rg",
    "egrep",
    "fgrep",
    "Write-Host",
    "Write-Output",
    "Select-String",
];

/// The text the owner's forbidden commands are looked for in: the command without its data, then
/// each call of `git` with the options before its verb left out, so `git push` finds
/// `git -C web push`.
#[must_use]
pub fn forbidden_subject(cmd: &str) -> String {
    let mut text = without_data(cmd);
    for call in git_calls(cmd) {
        let mut kept = Kept::default();
        for word in ["git", &call.verb]
            .into_iter()
            .chain(call.args.iter().map(String::as_str))
        {
            kept.word(word, false);
        }
        text.push('\n');
        text.push_str(&kept.text);
    }
    text
}

/// The command without data: comments, the bodies of data heredocs, and what a command prints or
/// searches for. A text whose quotes do not close is read line by line, and a line of it whose
/// quotes do not close is kept as it is.
#[must_use]
pub fn without_data(cmd: &str) -> String {
    let text = reduce_data_heredocs(cmd);
    scan(&text).unwrap_or_else(|| {
        let lines = text.split('\n');
        lines
            .map(|line| scan(line).unwrap_or_else(|| line.to_owned()))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The words and separators kept so far, and where the scan stands in its command.
#[derive(Default)]
struct Kept {
    text: String,
    /// The words that follow are what a printing or searching command is given.
    data: bool,
    next: Next,
    git: Git,
}

/// What the word that follows is.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Next {
    #[default]
    OwnWord,
    /// A redirection's target.
    Target,
    /// What a git command looks for.
    Sought,
    /// The value of an option before git's verb.
    Value,
}

/// How far a call of `git` is read.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Git {
    #[default]
    No,
    BeforeVerb,
    AfterVerb,
}

impl Kept {
    /// Reads one word, its quotes removed. `redirects` says that a redirection stands in it outside
    /// quotes.
    fn word(&mut self, word: &str, redirects: bool) {
        let is = std::mem::take(&mut self.next);
        if is == Next::Target {
            return self.keep(word);
        }
        if redirects {
            if word.ends_with(['<', '>', '-']) {
                self.next = Next::Target;
            }
            return self.keep(word);
        }
        let runs = word.contains("$(") || word.contains('`');
        if self.data || is == Next::Sought {
            if runs {
                self.keep(word);
            }
            return;
        }
        let shown = self.git_word(word, is).filter(|_| !runs).unwrap_or(word);
        self.keep(shown);
        if self.git == Git::No && !word.contains('=') {
            let program = word.rsplit('/').next().unwrap_or("");
            self.data = PRINT_OR_SEARCH.contains(&program);
            if program == "git" {
                self.git = Git::BeforeVerb;
            }
        }
    }

    /// Reads a word of a call of `git`: the option alone, for one that carries what it looks for.
    fn git_word<'a>(&mut self, word: &'a str, is: Next) -> Option<&'a str> {
        match self.git {
            Git::No => None,
            Git::BeforeVerb => {
                if is == Next::Value {
                    return None;
                }
                if GLOBAL_VALUES.contains(&word) {
                    self.next = Next::Value;
                } else if !word.starts_with('-') {
                    self.git = Git::AfterVerb;
                    self.data = word == "grep";
                }
                None
            }
            Git::AfterVerb => {
                if word == "--grep" {
                    self.next = Next::Sought;
                }
                ["--grep=", "-S", "-G"]
                    .into_iter()
                    .find(|option| word.starts_with(option))
            }
        }
    }

    /// Ends the command being read: the word after `mark` starts another.
    fn separator(&mut self, mark: char) {
        *self = Self {
            text: std::mem::take(&mut self.text),
            ..Self::default()
        };
        if mark == '\n' {
            self.text.push('\n');
        } else {
            self.keep(mark.encode_utf8(&mut [0; 4]));
        }
    }

    fn keep(&mut self, word: &str) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push(' ');
        }
        self.text.push_str(word);
    }
}

/// A word being read.
#[derive(Default)]
struct Word {
    text: String,
    /// It has begun, also when it is an empty quoted one.
    begun: bool,
    redirects: bool,
}

/// `text` without the words that are data and without its comments; `None` when a quote does not
/// close.
fn scan(text: &str) -> Option<String> {
    let mut kept = Kept::default();
    let mut word = Word::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                word.begun = true;
                quoted(&mut chars, c, &mut word.text)?;
            }
            '\\' => escaped(chars.next(), &mut kept, &mut word),
            '#' if !word.begun => while chars.next_if(|next| *next != '\n').is_some() {},
            '&' if word.text.ends_with(['>', '<']) || chars.peek() == Some(&'>') => {
                word.begun = true;
                word.redirects = true;
                word.text.push(c);
            }
            // The two marks of `&&` and `||` stay together, as the patterns know them.
            '&' | '|' => {
                ends(&mut kept, &mut word, Some(c));
                if chars.next_if_eq(&c).is_some() {
                    kept.text.push(c);
                }
            }
            ';' | '(' | ')' | '\n' => {
                if c == '(' && word.text.ends_with('$') {
                    substitutes(&mut kept, &mut word);
                } else {
                    ends(&mut kept, &mut word, Some(c));
                }
            }
            '`' => ends(&mut kept, &mut word, Some(c)),
            c if c.is_whitespace() => ends(&mut kept, &mut word, None),
            c => {
                word.begun = true;
                word.redirects |= matches!(c, '<' | '>');
                word.text.push(c);
            }
        }
    }
    ends(&mut kept, &mut word, None);
    Some(kept.text)
}

/// Ends the word being read, and the command too at the separator `mark`.
fn ends(kept: &mut Kept, word: &mut Word, mark: Option<char>) {
    let done = std::mem::take(word);
    if done.begun && !(done.text.is_empty() && mark.is_some()) {
        kept.word(&done.text, done.redirects);
    }
    if let Some(mark) = mark {
        kept.separator(mark);
    }
}

/// Takes the character `next` that a backslash stands before.
fn escaped(next: Option<char>, kept: &mut Kept, word: &mut Word) {
    match next {
        // A line goes on after it.
        Some('\n') | None => {}
        // `find` ends the command it runs with it.
        Some(';') => ends(kept, word, Some(';')),
        Some(next) => {
            word.begun = true;
            word.text.extend(['\\', next]);
        }
    }
}

/// Ends the word before a `$(`, which keeps its mark at the word that runs in it.
fn substitutes(kept: &mut Kept, word: &mut Word) {
    word.text.pop();
    ends(kept, word, None);
    kept.separator('$');
    kept.text.push('(');
}

/// Adds the text up to the quote `end` to `into`; `None` when it does not close.
fn quoted(chars: &mut Peekable<Chars<'_>>, end: char, into: &mut String) -> Option<()> {
    loop {
        match chars.next()? {
            c if c == end => return Some(()),
            '\\' if end == '"' => into.extend(['\\', chars.next()?]),
            c => into.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_after_a_printed_text_is_read() {
        for runs in [
            "echo hi; sudo id",
            "echo hi;sudo id",
            "echo hi|sudo tee x",
            "echo hi&&sudo id",
            "echo hi >f; sudo id",
            "echo hi 2>&1; sudo id",
            "if grep -q x f; then sudo id; fi",
            "{ echo hi; sudo id; }",
            "echo \"$(sudo id)\"",
            "echo $(sudo id)",
            "echo `whoami; sudo id`",
            "grep x f # why\nsudo id",
            "echo it's\nsudo id",
            "find . -exec grep x {} \\; -exec sudo rm {} \\;",
            "git log --grep=x; sudo id",
            "git log --grep=\"$(sudo id)\"",
        ] {
            assert!(without_data(runs).contains("sudo"), "{runs}");
        }
    }

    #[test]
    fn a_text_that_only_names_a_command_is_left_out() {
        for named in [
            "echo \"First\n1. sudo id\n2. git push\" > deploy.md",
            "printf 'a\nsudo id\n' >> a.md",
            "ls # then git push, and sudo id",
            "cd docs\n# git push comes later\nls",
            "git -C web grep 'git push'",
            "git log -S'git push' --oneline",
            "git log --grep 'git push' --grep='sudo id'",
            "rg 'a \\'\"git push\" f",
        ] {
            let read = forbidden_subject(named);
            assert!(
                !read.contains("git push") && !read.contains("sudo"),
                "{named}: {read}"
            );
        }
        assert!(forbidden_subject("echo a > out.txt").contains("> out.txt"));
        assert!(without_data("echo a >out.txt").contains(">out.txt"));
        assert!(without_data("echo ${#names} $# a#b; ls").ends_with("; ls"));
    }

    #[test]
    fn a_forbidden_command_is_found_where_it_runs_and_not_where_it_is_named() {
        let finds = |cmd: &str| forbidden_subject(cmd).contains("git push");
        for runs in [
            "git push",
            "git -C '/w/my app' push origin x",
            "cd web && git -c a=b push",
            "bash -c 'git push'",
        ] {
            assert!(finds(runs), "{runs}");
        }
        for names in [
            "grep -rn 'git push' docs | head",
            "echo 'never git push' >> notes.md",
            "cat >> notes.md <<EOF\nnever git push\nEOF",
            "git -C web add src/push.rs",
        ] {
            assert!(!finds(names), "{names}");
        }
    }
}
