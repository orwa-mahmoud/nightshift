//! Heredoc bodies and commit messages, as the guard reads them. A `cat` or `tee` write keeps its
//! target and loses its body: the words inside are the file being written, not a command. Every
//! other consumer keeps its body under inspection. A commit message is blanked before matching, so
//! a message cannot read as the command it mentions.

use std::sync::LazyLock;

use regex::Regex;

/// What a data body is replaced with.
pub const BODY: &str = "NIGHTSHIFT_HEREDOC_BODY";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static QUOTED_SINGLE: LazyLock<Regex> = LazyLock::new(|| re(r"^.*<<-?[[:space:]]*'([^']*)'.*$"));
static QUOTED_DOUBLE: LazyLock<Regex> = LazyLock::new(|| re(r#"^.*<<-?[[:space:]]*"([^"]*)".*$"#));
static UNQUOTED: LazyLock<Regex> =
    LazyLock::new(|| re(r"^.*<<-?[[:space:]]*([A-Za-z_][A-Za-z0-9_]*).*$"));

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

/// Whether the heredoc this line opens is written to a file by `cat` or `tee`: the last command of
/// the line, with nothing that runs its input.
#[must_use]
pub fn is_data_write(line: &str) -> bool {
    if line.matches("<<").count() > 1 {
        return false;
    }
    let mut last = line;
    for sep in ["&&", "||", ";"] {
        if let Some((_, after)) = last.rsplit_once(sep) {
            last = after;
        }
    }
    if !last.contains("<<") || last.contains(['|', ';', '&', '`', '$', '(']) {
        return false;
    }
    let word = last
        .trim_start_matches([' ', '\t'])
        .split([' ', '\t'])
        .next()
        .unwrap_or("");
    matches!(word, "cat" | "tee")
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

/// The command with every data heredoc reduced: a quoted body written by `cat` or `tee` becomes
/// the placeholder; an unquoted one keeps only its substitutions. An unterminated body leaves the
/// whole command under inspection.
#[must_use]
pub fn reduce_data_heredocs(input: &str) -> String {
    if !input.contains("<<") {
        return input.to_owned();
    }
    let mut out: Vec<String> = Vec::new();
    let (mut delim, mut open, mut strip, mut keep_subs) = (String::new(), false, false, false);
    for line in lines(input) {
        if open {
            if closes(line, &delim) {
                open = false;
                out.push(line.to_owned());
                continue;
            }
            if keep_subs {
                let kept = substitutions(line);
                if !kept.is_empty() {
                    out.push(kept);
                }
            } else if !strip {
                out.push(line.to_owned());
            }
            continue;
        }
        out.push(line.to_owned());
        keep_subs = false;
        strip = false;
        if let Some(found) = quoted_delimiter(line) {
            delim = found;
            open = true;
            if is_data_write(line) {
                strip = true;
                out.push(BODY.to_owned());
            }
            continue;
        }
        if let Some(found) = UNQUOTED.captures(line).map(|c| c[1].to_owned()) {
            if is_data_write(line) {
                delim = found;
                open = true;
                keep_subs = true;
            }
        }
    }
    if open {
        return input.to_owned();
    }
    rejoin(&out, input)
}

/// The command with the body of every quoted heredoc that is written to a file replaced by the
/// placeholder. An unquoted or unterminated body is left alone.
#[must_use]
pub fn strip_quoted_heredocs(input: &str) -> String {
    if !input.contains("<<") {
        return input.to_owned();
    }
    let mut out: Vec<String> = Vec::new();
    let (mut delim, mut open, mut strip) = (String::new(), false, false);
    for line in lines(input) {
        if open {
            if closes(line, &delim) {
                open = false;
                out.push(line.to_owned());
                continue;
            }
            if !strip {
                out.push(line.to_owned());
            }
            continue;
        }
        out.push(line.to_owned());
        if let Some(found) = quoted_delimiter(line) {
            delim = found;
            open = true;
            strip = is_data_write(line);
            if strip {
                out.push(BODY.to_owned());
            }
        }
    }
    if open {
        return input.to_owned();
    }
    rejoin(&out, input)
}

/// Blank the message argument of `-m` and `--message` when it is a literal: a message cannot
/// read as the command it mentions. A double-quoted message that runs a substitution is kept.
#[must_use]
pub fn scrub_options(input: &str) -> String {
    if !input.contains("-m") {
        return input.to_owned();
    }
    let text: Vec<char> = input.chars().collect();
    let len = text.len();
    let at = |k: usize| text.get(k).copied();
    let starts = |k: usize, w: &str| w.chars().enumerate().all(|(o, c)| at(k + o) == Some(c));
    let bound = |c: Option<char>| matches!(c, None | Some('=' | ' ' | '\t' | '\n' | '\'' | '"'));
    let mut out = String::with_capacity(len);
    let mut i = 0;
    while i < len {
        let after_space = i == 0 || matches!(text[i - 1], ' ' | '\t' | '\n');
        let option = if !after_space {
            0
        } else if starts(i, "--message") && bound(at(i + 9)) {
            9
        } else if starts(i, "-m") && bound(at(i + 2)) {
            2
        } else {
            0
        };
        if option == 0 {
            out.push(text[i]);
            i += 1;
            continue;
        }
        let mut j = i + option;
        if at(j) == Some('=') {
            j += 1;
        }
        while matches!(at(j), Some(' ' | '\t' | '\n')) {
            j += 1;
        }
        let head: String = text[i..j].iter().collect();
        match at(j) {
            Some('\'') => {
                if let Some(k) = (j + 1..len).find(|&k| text[k] == '\'') {
                    out.push_str(&head);
                    out.push_str("MSG");
                    i = k + 1;
                    continue;
                }
            }
            Some('"') => {
                let (mut k, mut dynamic, mut closed) = (j + 1, false, false);
                while k < len {
                    let c = text[k];
                    if c == '\\' {
                        k += 2;
                        continue;
                    }
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '`' || (c == '$' && at(k + 1) == Some('(')) {
                        dynamic = true;
                    }
                    k += 1;
                }
                if closed {
                    if dynamic {
                        out.extend(&text[i..=k]);
                    } else {
                        out.push_str(&head);
                        out.push_str("MSG");
                    }
                    i = k + 1;
                    continue;
                }
            }
            _ => {}
        }
        out.push(text[i]);
        i += 1;
    }
    out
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
        assert_eq!(scrub_options("make -mx"), "make -mx");
    }
}
