//! Heredoc bodies and commit messages, as the guard reads them. A `cat` or `tee` write keeps its
//! target and loses its body: the words inside are the file being written, not a command. A body
//! handed to a program that reads it rather than runs it is data in the same way. Every other
//! consumer keeps its body under inspection. A commit message is blanked before matching, so a
//! message cannot read as the command it mentions.

use std::sync::LazyLock;

use crate::words::pattern;
use regex::Regex;

/// What a data body is replaced with.
pub const BODY: &str = "NIGHTSHIFT_HEREDOC_BODY";

static QUOTED_SINGLE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^.*<<-?[[:space:]]*'([^']*)'.*$"));
static QUOTED_DOUBLE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^.*<<-?[[:space:]]*"([^"]*)".*$"#));
static UNQUOTED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^.*<<-?[[:space:]]*([A-Za-z_][A-Za-z0-9_]*).*$"));
/// A substitution that prints a heredoc, up to its body: the delimiter as it is quoted, or plain.
static CAT_HEREDOC: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"^\$\([[:space:]]*cat[[:blank:]]+<<-?[[:blank:]]*(?:'([^'\n]+)'|"([^"\n]+)"|([A-Za-z_][A-Za-z0-9_]*))[[:blank:]]*\n"#,
    )
});
static SUBSTITUTION_END: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"^[[:space:]]*\)[[:space:]]*""#));

/// The lines of `text` as `read` gives them: split on line feeds, a last line without one kept.
fn lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        v.pop();
    }
    v
}

/// The text rebuilt from `out` lines, ending in a line feed only when `input` did.
fn rejoin(out: &[String], input: &str) -> String {
    let mut s = out.join("\n");
    if input.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// The quoted delimiter a line opens a heredoc with, the last one on the line.
fn quoted_delimiter(line: &str) -> Option<String> {
    QUOTED_SINGLE
        .captures(line)
        .or_else(|| QUOTED_DOUBLE.captures(line))
        .map(|c| c[1].to_owned())
}

fn closes(line: &str, delim: &str) -> bool {
    line == delim || line.trim_start_matches([' ', '\t']) == delim
}

/// The command on `line` that opens its heredoc, when it is one command that runs nothing of its
/// own: no pipe, second command, substitution or subshell.
fn heredoc_command(line: &str) -> Option<&str> {
    if line.matches("<<").count() > 1 {
        return None;
    }
    // The command it is given to: another may follow on the line.
    let command = ["&&", "||", ";"].iter().fold(line, |text, separator| {
        text.split(separator)
            .find(|command| command.contains("<<"))
            .unwrap_or("")
    });
    (command.contains("<<") && !command.contains(['|', ';', '&', '`', '('])).then_some(command)
}

/// Whether the command on `line` reads what it hands its heredoc as data: an interpreter that takes
/// its input as a value. A body any other program may run stays under inspection, so a form nobody
/// listed is still checked, and so does one whose program the shell works out.
fn reads_as_data(line: &str) -> bool {
    if is_data_write(line) {
        return true;
    }
    let Some(command) = heredoc_command(line) else {
        return false;
    };
    // The words before the heredoc name the program it is handed to.
    let asked = command.split("<<").next().unwrap_or("");
    let Some(words) = crate::hardhat_text::split_tokens(asked) else {
        return false;
    };
    // A shell runs its input, and an interpreter's name after it is only an argument of the script.
    if crate::replaced::names_shell(&words) {
        return false;
    }
    let Some(at) = crate::replaced::started(&words) else {
        return false;
    };
    let program = crate::replaced::program_name(&words[at]).to_ascii_lowercase();
    crate::hardhat_lex::INTERPRETERS.contains(&program.as_str())
}

/// Whether the heredoc this line opens is data: written to a file by `cat` or `tee`, or a message
/// `git` reads, by its command on the line, with nothing that runs its input. A variable in the
/// file's path runs nothing.
#[must_use]
pub fn is_data_write(line: &str) -> bool {
    let Some(command) = heredoc_command(line) else {
        return false;
    };
    let word = command
        .trim_start_matches([' ', '\t'])
        .split([' ', '\t'])
        .next()
        .unwrap_or("");
    matches!(word, "cat" | "tee" | "git")
}

/// The command and backtick substitutions on one line, space-separated: one level, no nesting.
/// What remains of an expanded data body is the part the shell runs.
#[must_use]
pub fn substitutions(line: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut rest = line;
    loop {
        let dollar = rest.find("$(");
        let tick = rest.find('`');
        let use_dollar = match (dollar, tick) {
            (Some(_), _) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        if use_dollar {
            let at = dollar.unwrap_or(0);
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else {
                break;
            };
            out.push(format!("$({})", &after[..end]));
            rest = &after[end + 1..];
        } else {
            let at = tick.unwrap_or(0);
            let after = &rest[at + 1..];
            let Some(end) = after.find('`') else {
                break;
            };
            out.push(format!("`{}`", &after[..end]));
            rest = &after[end + 1..];
        }
    }
    out.join(" ")
}

/// What becomes of the lines of an open heredoc body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    /// The body stays under inspection.
    Keep,
    /// The body was replaced by the placeholder.
    Strip,
    /// Only the body's substitutions stay.
    Substitutions,
}

impl Body {
    /// Adds what is kept of one body line to `out`.
    fn emit(self, line: &str, out: &mut Vec<String>) {
        match self {
            Self::Keep => out.push(line.to_owned()),
            Self::Strip => {}
            Self::Substitutions => {
                let kept = substitutions(line);
                if !kept.is_empty() {
                    out.push(kept);
                }
            }
        }
    }
}

/// An open heredoc: the line that closes it and what becomes of its body.
struct Heredoc {
    delim: String,
    body: Body,
}

/// The heredoc a line opens with a quoted delimiter, its body data when `reads` says the command
/// reads it rather than runs it: the placeholder goes to `out` and the body is dropped.
fn quoted_heredoc(line: &str, out: &mut Vec<String>, reads: fn(&str) -> bool) -> Option<Heredoc> {
    let delim = quoted_delimiter(line)?;
    let body = if reads(line) {
        out.push(BODY.to_owned());
        Body::Strip
    } else {
        Body::Keep
    };
    Some(Heredoc { delim, body })
}

/// The heredoc a line opens with a quoted delimiter; a data write's body becomes the
/// placeholder, pushed to `out`.
fn open_quoted(line: &str, out: &mut Vec<String>) -> Option<Heredoc> {
    quoted_heredoc(line, out, is_data_write)
}

/// The heredoc a line opens with a quoted delimiter its program reads as data: the shell runs nothing
/// in a quoted body, so the words are the program's value, not a command.
fn open_read(line: &str, out: &mut Vec<String>) -> Option<Heredoc> {
    quoted_heredoc(line, out, reads_as_data)
}

/// The heredoc a line opens with an unquoted delimiter: followed only when it is a data write, and
/// keeping its substitutions.
fn open_unquoted(line: &str) -> Option<Heredoc> {
    let delim = UNQUOTED.captures(line).map(|c| c[1].to_owned())?;
    is_data_write(line).then_some(Heredoc {
        delim,
        body: Body::Substitutions,
    })
}

/// The heredoc a line opens with an unquoted delimiter its program reads as data: the shell expands
/// what stands in it and runs none of the rest, so only its substitutions stay.
fn open_unquoted_read(line: &str) -> Option<Heredoc> {
    let delim = UNQUOTED.captures(line).map(|c| c[1].to_owned())?;
    reads_as_data(line).then_some(Heredoc {
        delim,
        body: Body::Substitutions,
    })
}

/// The heredoc a line opens, quoted or not; an unquoted one is followed only when it is a data
/// write, and keeps its substitutions.
fn open_data(line: &str, out: &mut Vec<String>) -> Option<Heredoc> {
    open_quoted(line, out).or_else(|| open_unquoted(line))
}

/// The heredoc a line opens, as the calls of `git` are read: one its program reads as data is no
/// command, so a quoted body is dropped and an unquoted one keeps only what the shell expands in it.
fn open_read_or_data(line: &str, out: &mut Vec<String>) -> Option<Heredoc> {
    open_read(line, out).or_else(|| open_unquoted_read(line))
}

/// The command with each heredoc `opener` recognizes reduced as its body says. An unterminated
/// body leaves the whole command as it was.
fn reduce_heredocs(input: &str, opener: fn(&str, &mut Vec<String>) -> Option<Heredoc>) -> String {
    if !input.contains("<<") {
        return input.to_owned();
    }
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<Heredoc> = None;
    for line in lines(input) {
        let Some(heredoc) = &open else {
            out.push(line.to_owned());
            open = opener(line, &mut out);
            continue;
        };
        if closes(line, &heredoc.delim) {
            out.push(line.to_owned());
            open = None;
        } else {
            heredoc.body.emit(line, &mut out);
        }
    }
    if open.is_some() {
        return input.to_owned();
    }
    rejoin(&out, input)
}

/// The command with every data heredoc reduced: a quoted body written by `cat` or `tee` becomes
/// the placeholder; an unquoted one keeps only its substitutions. An unterminated body leaves the
/// whole command under inspection.
#[must_use]
pub fn reduce_data_heredocs(input: &str) -> String {
    reduce_heredocs(input, open_data)
}

/// The command with the body of every quoted heredoc that is written to a file replaced by the
/// placeholder. An unquoted or unterminated body is left alone.
#[must_use]
pub fn strip_quoted_heredocs(input: &str) -> String {
    reduce_heredocs(input, open_quoted)
}

/// The command with the body of every heredoc its program reads as data replaced by the
/// placeholder: a `cat`, `tee` or `git` write, or an interpreter taking its input as a value. Those
/// words are the program's data, so a `git` call written in them is no call of it, and a quote in
/// them leaves nothing open. Every other body stays under inspection, and so does an unterminated
/// one.
#[must_use]
pub fn reduce_heredocs_read_as_data(input: &str) -> String {
    reduce_heredocs(input, open_read_or_data)
}

/// Blank the message argument of `-m`, a bundle such as `-am`, and `--message`, and the `--title` and
/// `--body` of a pull request, when it is a literal, a heredoc that `cat` prints included: a message cannot read as the command it mentions. A
/// double-quoted message that runs another substitution is kept.
#[must_use]
pub fn scrub_options(input: &str) -> String {
    if !input.contains('-') {
        return input.to_owned();
    }
    let text: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some((end, kept)) = message_at(&text, i) {
            out.push_str(&kept);
            i = end;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// Whether `text` holds `word` from `k`.
fn starts_with_at(text: &[char], k: usize, word: &str) -> bool {
    word.chars()
        .enumerate()
        .all(|(o, c)| text.get(k + o) == Some(&c))
}

/// Whether `c` ends an option name: the end of the text, `=`, a blank or a quote.
fn ends_option(c: Option<&char>) -> bool {
    matches!(c, None | Some('=' | ' ' | '\t' | '\n' | '\'' | '"'))
}

/// The length of the message option that starts a word at `i`, or `None`.
fn message_option(text: &[char], i: usize) -> Option<usize> {
    let after_space = i == 0 || matches!(text[i - 1], ' ' | '\t' | '\n');
    if !after_space {
        return None;
    }
    let long = ["--message", "--body", "--title"]
        .into_iter()
        .find(|o| starts_with_at(text, i, o));
    let length = if let Some(long) = long {
        long.len()
    } else if text[i] == '-' {
        let letters = text[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        (letters > 0 && text[i + letters] == 'm').then_some(1 + letters)?
    } else {
        return None;
    };
    ends_option(text.get(i + length)).then_some(length)
}

/// Where the double-quoted span whose content starts at `from` closes, when that content is one
/// heredoc printed by `cat` and the shell runs nothing in it.
fn printed_heredoc_end(text: &[char], from: usize) -> Option<usize> {
    let rest: String = text[from..].iter().collect();
    let open = CAT_HEREDOC.captures(&rest)?;
    let expanded = open.get(3).is_some();
    let delim = open.iter().skip(1).flatten().next()?.as_str();
    let mut at = open.get(0)?.end();
    for line in rest[at..].split_inclusive('\n') {
        at += line.len();
        if closes(line.trim_end_matches('\n'), delim) {
            let end = at + SUBSTITUTION_END.find(&rest[at..])?.end();
            return Some(from + rest[..end].chars().count() - 1);
        }
        if expanded && (line.contains("$(") || line.contains('`')) {
            return None;
        }
    }
    None
}

/// A message option at `i` with a quoted argument: where the scan resumes and the text that
/// replaces it. `None` when `i` starts no such option.
fn message_at(text: &[char], i: usize) -> Option<(usize, String)> {
    let mut j = i + message_option(text, i)?;
    if text.get(j) == Some(&'=') {
        j += 1;
    }
    while matches!(text.get(j), Some(' ' | '\t' | '\n')) {
        j += 1;
    }
    let blanked = || format!("{}MSG", text[i..j].iter().collect::<String>());
    match text.get(j) {
        Some('\'') => {
            let k = (j + 1..text.len()).find(|&k| text[k] == '\'')?;
            Some((k + 1, blanked()))
        }
        Some('"') => {
            if let Some(k) = printed_heredoc_end(text, j + 1) {
                return Some((k + 1, blanked()));
            }
            let (k, dynamic) = double_quoted_end(text, j + 1)?;
            let kept = if dynamic {
                text[i..=k].iter().collect()
            } else {
                blanked()
            };
            Some((k + 1, kept))
        }
        _ => None,
    }
}

/// The closing `"` of a double-quoted span whose content starts at `from`, and whether the span
/// runs a substitution; `None` when it never closes.
fn double_quoted_end(text: &[char], from: usize) -> Option<(usize, bool)> {
    let (mut k, mut dynamic) = (from, false);
    while k < text.len() {
        let c = text[k];
        if c == '\\' {
            k += 2;
            continue;
        }
        if c == '"' {
            return Some((k, dynamic));
        }
        if c == '`' || (c == '$' && text.get(k + 1) == Some(&'(')) {
            dynamic = true;
        }
        k += 1;
    }
    None
}

/// The command the guards match: quoted data heredocs and literal commit messages blanked.
#[must_use]
pub fn scrub(cmd: &str) -> String {
    scrub_options(&strip_quoted_heredocs(cmd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_heredoc_keeps_its_target_and_loses_its_body() {
        let cmd = "cat > notes.md <<'EOF'\nrm -rf / and git push\nEOF\n";
        assert_eq!(
            reduce_data_heredocs(cmd),
            format!("cat > notes.md <<'EOF'\n{BODY}\nEOF\n")
        );
        let elsewhere = "D=/w; tee \"$D/a.md\" <<'EOF'\nrm x\nEOF";
        assert_eq!(
            reduce_data_heredocs(elsewhere),
            format!("D=/w; tee \"$D/a.md\" <<'EOF'\n{BODY}\nEOF")
        );
        for piped in ["cat <<'EOF' > >(sh)\nrm x\nEOF", "$S <<'EOF'\nrm x\nEOF"] {
            assert_eq!(reduce_data_heredocs(piped), piped);
        }
        let run = "bash <<'EOF'\nrm x\nEOF";
        assert_eq!(reduce_data_heredocs(run), run);
        let open = "cat > a <<'EOF'\nno end";
        assert_eq!(reduce_data_heredocs(open), open);
        let expanded = "cat > a <<EOF\nhello $(touch b) world\nEOF";
        assert_eq!(
            reduce_data_heredocs(expanded),
            "cat > a <<EOF\n$(touch b)\nEOF"
        );
    }

    #[test]
    fn a_body_its_program_reads_is_data() {
        let script = "python3 - <<'EOF'\ntext = '''the owner's rule'''\nEOF\ngit add a";
        assert_eq!(
            reduce_heredocs_read_as_data(script),
            format!("python3 - <<'EOF'\n{BODY}\nEOF\ngit add a")
        );
        let timed = "timeout 60 python3 - <<'EOF'\nit's\nEOF";
        assert_eq!(
            reduce_heredocs_read_as_data(timed),
            format!("timeout 60 python3 - <<'EOF'\n{BODY}\nEOF")
        );
        let node = "node - <<'EOF'\nconst x = `a`; // it's\nEOF\nrm x";
        assert_eq!(
            reduce_heredocs_read_as_data(node),
            format!("node - <<'EOF'\n{BODY}\nEOF\nrm x")
        );
        // A body a program may run stays under inspection, handed over in any of the ways a shell
        // takes its script, and one whose program the shell works out.
        for read in [
            "bash <<'EOF'\ngit add a\nEOF",
            "bash - <<'EOF'\ngit add a\nEOF",
            "bash -s one <<'EOF'\ngit add a\nEOF",
            "bash /dev/stdin <<'EOF'\ngit add a\nEOF",
            "source /dev/stdin <<'EOF'\ngit add a\nEOF",
            ". /dev/stdin <<'EOF'\ngit add a\nEOF",
            "su deploy <<'EOF'\ngit add a\nEOF",
            "docker exec -i box bash <<'EOF'\ngit add a\nEOF",
            "sudo bash -eu <<'EOF'\ngit add a\nEOF",
            "bash -s node <<'EOF'\ngit add a\nEOF",
            "su node <<'EOF'\ngit add a\nEOF",
            "sudo bash -s python3 <<'EOF'\ngit add a\nEOF",
            "/bin/bash -s node <<EOF\ngit add a\nEOF",
            "$S <<'EOF'\nrm x\nEOF",
            "bash - <<EOF\ngit add a\nEOF",
            "sh -c cat <<'EOF'\nrm x\nEOF",
        ] {
            assert_eq!(reduce_heredocs_read_as_data(read), read);
        }
        // An unquoted data write keeps only what the shell runs in it.
        let expanded = "cat > a <<EOF\nhello $(touch b) world\nEOF";
        assert_eq!(
            reduce_heredocs_read_as_data(expanded),
            "cat > a <<EOF\n$(touch b)\nEOF"
        );
        // An unquoted body its program reads keeps its substitutions and loses the rest.
        let script = "python3 - <<EOF\ntext = \"the owner's rule\"\n$(touch b)\nEOF\ngit add a";
        assert_eq!(
            reduce_heredocs_read_as_data(script),
            "python3 - <<EOF\n$(touch b)\nEOF\ngit add a"
        );
        let open = "python3 - <<'EOF'\nno end";
        assert_eq!(reduce_heredocs_read_as_data(open), open);
    }

    #[test]
    fn a_literal_commit_message_is_blanked() {
        assert_eq!(
            scrub_options("git commit -m 'git push now'"),
            "git commit -m MSG"
        );
        assert_eq!(
            scrub_options("git commit --message=\"x\""),
            "git commit --message=MSG"
        );
        assert_eq!(
            scrub_options("git commit -m \"$(git push)\""),
            "git commit -m \"$(git push)\""
        );
        assert_eq!(
            scrub_options("gh pr create --title 'no git push' --body=\"x\""),
            "gh pr create --title MSG --body=MSG"
        );
        assert_eq!(scrub_options("make -mx"), "make -mx");
        assert_eq!(
            scrub_options("git commit -am \"no git push\" && git log"),
            "git commit -am MSG && git log"
        );
    }

    #[test]
    fn a_message_in_a_heredoc_is_blanked_unless_the_shell_runs_a_part_of_it() {
        let message = |open: &str, body: &str| {
            format!("git commit -m \"$(cat <<{open}\n{body}\nEOF\n)\" && git push")
        };
        let blank = "git commit -m MSG && git push";
        assert_eq!(scrub(&message("'EOF'", "say \"git push\" $(x)")), blank);
        assert_eq!(scrub(&message("EOF", "refuse git push")), blank);
        let run = message("EOF", "refuse $(git push)");
        assert_eq!(scrub(&run), run);
        assert_eq!(
            scrub("git commit -F - <<'EOF'\nrefuse git push\nEOF"),
            format!("git commit -F - <<'EOF'\n{BODY}\nEOF")
        );
    }
}
