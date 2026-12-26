//! A `PowerShell` command told in the words of a Unix shell, the one form the guard reads: its
//! paths with `/`, its quotes and here-strings as that shell quotes a text, and its cmdlets by one
//! name whatever their case or alias.

/// The cmdlets the guard knows, each with the aliases it does not know as commands of their own.
const CMDLETS: [(&str, &[&str]); 15] = [
    ("Remove-Item", &["ri", "rd"]),
    ("Move-Item", &["mi", "move"]),
    ("Rename-Item", &["rni", "ren"]),
    ("Copy-Item", &["cpi", "copy"]),
    ("New-Item", &["ni"]),
    ("Clear-Content", &["clc"]),
    ("Set-Content", &["sc"]),
    ("Add-Content", &["ac"]),
    ("Out-File", &[]),
    ("Get-Content", &["gc", "type"]),
    ("Get-ChildItem", &["gci", "dir"]),
    ("Test-Path", &[]),
    ("Select-String", &["sls"]),
    ("Write-Host", &[]),
    ("Write-Output", &["write"]),
];

/// `cmd`, a `PowerShell` command, as a Unix shell would say it.
#[must_use]
pub fn as_shell(cmd: &str) -> String {
    let text: Vec<char> = cmd.replace("\r\n", "\n").chars().collect();
    let mut told = Told {
        text: &text,
        at: 0,
        out: String::new(),
        opens: true,
        called: false,
        variable: false,
    };
    while told.at < told.text.len() {
        told.step();
    }
    told.out
}

/// `cmd` without the texts of its here-strings, whose lines are what a command writes or passes on. One
/// that does not close is left as it is.
#[must_use]
pub fn without_here_strings(cmd: &str) -> String {
    let mut kept = Vec::new();
    let mut lines = cmd.lines();
    while let Some(line) = lines.next() {
        kept.push(line);
        let end = match line.trim_end() {
            opens if opens.ends_with("@'") => "'@",
            opens if opens.ends_with("@\"") => "\"@",
            _ => continue,
        };
        let mut after = lines.clone();
        if let Some(closes) = after.find(|line| line.starts_with(end)) {
            kept.push(closes);
            lines = after;
        }
    }
    kept.join("\n")
}

struct Told<'a> {
    text: &'a [char],
    at: usize,
    out: String,
    /// The next word opens a command.
    opens: bool,
    /// The next word is the program that `&` calls.
    called: bool,
    /// A variable opened the command: what `=` gives it is a command of its own.
    variable: bool,
}

impl Told<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.text.get(self.at + ahead).copied()
    }

    fn step(&mut self) {
        let c = self.text[self.at];
        let next = self.peek(1);
        match c {
            '@' if matches!(next, Some('\'' | '"')) && self.here_string() => {}
            '\'' | '"' => {
                self.prints();
                self.at += 1;
                self.quoted(c);
            }
            '<' if next == Some('#') => {
                while self.at < self.text.len()
                    && (self.text[self.at], self.peek(1)) != ('#', Some('>'))
                {
                    self.at += 1;
                }
                self.at += 2;
            }
            '#' if self.out.is_empty() || self.out.ends_with([' ', '\t', '\n', ';']) => {
                while self.at < self.text.len() && self.text[self.at] != '\n' {
                    self.out.push(self.text[self.at]);
                    self.at += 1;
                }
            }
            '\n' | ';' | '|' | '(' | ')' | '{' | '}' | '&' => {
                self.out.push(c);
                self.at += 1;
                self.called = c == '&' && next != Some('&') && self.opens;
                self.opens = true;
                self.variable = false;
            }
            c if c.is_whitespace() => {
                self.out.push(c);
                self.at += 1;
            }
            _ => self.word(),
        }
    }

    /// A text that opens a command is printed, unless `&` calls it.
    fn prints(&mut self) {
        if self.opens && !self.called {
            self.out.push_str("echo ");
        }
        self.opens = false;
        self.called = false;
    }

    /// Reads a word without quotes, up to what ends it.
    fn word(&mut self) {
        let mut word = String::new();
        while let Some(c) = self.peek(0) {
            match c {
                '`' => {
                    self.at += 1;
                    if let Some(escaped) = self.peek(0) {
                        word.extend(['\\', escaped]);
                    }
                }
                '\\' => word.push('/'),
                c if c.is_whitespace() || ";|(){}&'\"\n".contains(c) => break,
                c => word.push(c),
            }
            self.at += 1;
        }
        if self.opens {
            self.variable = word.starts_with('$');
            self.opens = false;
            self.called = false;
            self.out.push_str(cmdlet(&word).unwrap_or(&word));
        } else if self.variable && matches!(word.as_str(), "=" | "+=") {
            self.variable = false;
            self.opens = true;
            self.out.push_str(&word);
            self.out.push(';');
        } else {
            self.out.push_str(&word);
        }
    }

    /// Reads the text up to the quote `end`, which opened before here.
    fn quoted(&mut self, end: char) {
        let mut text = String::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                c if c == end && self.peek(0) == Some(end) => {
                    self.at += 1;
                    text.push(end);
                }
                c if c == end => break,
                '`' if end == '"' => {
                    if let Some(escaped) = self.peek(0) {
                        self.at += 1;
                        text.push_str(match escaped {
                            'n' => "\n",
                            '$' => "\\$",
                            '`' => "\\`",
                            _ => "",
                        });
                        if !matches!(escaped, 'n' | '$' | '`') {
                            text.push(escaped);
                        }
                    }
                }
                '\\' => text.push('/'),
                c => text.push(c),
            }
        }
        self.say(&text, end);
    }

    /// Reads a here-string, whose text ends at a line that opens with its quote; `false` when it is
    /// none.
    fn here_string(&mut self) -> bool {
        let end = self.text[self.at + 1];
        let body = self.at + 3;
        let close = ['\n', end, '@'];
        let from = body.saturating_sub(1);
        let found = self.peek(2) == Some('\n');
        let Some(len) = found
            .then(|| self.text[from..].windows(3).position(|w| w == close))
            .flatten()
        else {
            return false;
        };
        let text: String = self.text[body..(from + len).max(body)].iter().collect();
        self.prints();
        self.at = from + len + close.len();
        self.say(&text.replace('`', "\\`"), end);
        true
    }

    /// Writes `text` as one word in the quotes `quote`.
    fn say(&mut self, text: &str, quote: char) {
        let text = if quote == '\'' {
            text.replace('\'', "'\\''")
        } else {
            text.replace('"', "\\\"")
        };
        self.out.push(quote);
        self.out.push_str(&text);
        self.out.push(quote);
    }
}

/// The cmdlet `word` calls, by its one name.
fn cmdlet(word: &str) -> Option<&'static str> {
    CMDLETS
        .iter()
        .find(|(name, aliases)| {
            name.eq_ignore_ascii_case(word) || aliases.iter().any(|a| a.eq_ignore_ascii_case(word))
        })
        .map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_told_with_its_paths_quotes_and_cmdlets() {
        for (typed, told) in [
            (r"git add src\a.txt", "git add src/a.txt"),
            (
                r#"& "C:\Program Files\n.exe" b.js"#,
                r#"& "C:/Program Files/n.exe" b.js"#,
            ),
            (
                r"remove-item -Recurse .\build; npm test",
                "Remove-Item -Recurse ./build; npm test",
            ),
            ("if ($a) { rd dist }", "if ($a) { Remove-Item dist }"),
            ("'it''s' | sc a.md", r"echo 'it'\''s' | Set-Content a.md"),
            (r#"echo "a `"b`" `$c""#, r#"echo "a \"b\" \$c""#),
            ("npm test `\n  -- one", "npm test \\\n  -- one"),
            (
                "@'\nuse \"it\"\n'@ | Out-File a",
                "echo 'use \"it\"' | Out-File a",
            ),
            (
                "git commit -m @\"\nroses\n\"@; ls",
                "git commit -m \"roses\"; ls",
            ),
            ("$a = 'x'; $b = git push", "$a =; echo 'x'; $b =; git push"),
            ("a <# b #> c", "a  c"),
        ] {
            assert_eq!(as_shell(typed), told, "{typed}");
        }
    }

    #[test]
    fn the_text_of_a_here_string_is_left_out() {
        for (typed, left) in [
            ("@'\r\nnpm test\r\n'@ | sc a.md; ls", "@'\n'@ | sc a.md; ls"),
            ("$a = @\"\nnpm test\n\"@\nls", "$a = @\"\n\"@\nls"),
            ("@'\n\"@\n'@\n@'\nb\n'@", "@'\n'@\n@'\n'@"),
            ("$a = @' \nb '@\n '@\nc\n'@", "$a = @' \n'@"),
            ("git show 'HEAD@'\nnpm test", "git show 'HEAD@'\nnpm test"),
        ] {
            assert_eq!(without_here_strings(typed), left, "{typed}");
        }
    }
}
