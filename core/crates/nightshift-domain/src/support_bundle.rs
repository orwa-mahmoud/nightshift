//! What a support bundle may carry: paths written as tokens instead of the owner's folders, and
//! the resolved policy with its known sensitive values shipped as their length only.

use std::sync::LazyLock;

use regex::Regex;

/// The owner free-form rule patterns, which always ship as their length.
const FREE_FORM: [&str; 6] = [
    "forbiddenCommands",
    "protectedDirs",
    "neverCommitPatterns",
    "expectedEmail",
    "alsoTakeOutSecrets",
    "neverTakeOutSecrets",
];

/// A setting value longer than this ships as its length too.
const LONGEST_SHOWN: usize = 80;

static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|[[:space:]=])(/|file://)").expect("the absolute-path pattern compiles")
});

/// `text` with the work target, the workspace and the home folder written as `$WORK_TARGET`,
/// `$WORKSPACE` and `$HOME`, in that order; `None` when an absolute path is still left.
#[must_use]
pub fn tokenize(text: &str, home: &str, workspace: &str, target: &str) -> Option<String> {
    let mut out = text.to_owned();
    for (from, token) in [
        (target, "$WORK_TARGET"),
        (workspace, "$WORKSPACE"),
        (home, "$HOME"),
    ] {
        if !from.is_empty() {
            out = out.replace(from, token);
        }
    }
    (!ABSOLUTE.is_match(&out)).then_some(out)
}

/// One resolved setting as the bundle shows it: `name=value (source, expiry)`, a free-form
/// pattern or a long value as `<redacted N chars>`.
#[must_use]
pub fn policy_line(name: &str, text: &str, source: &str, expiry: &str) -> String {
    let len = text.chars().count();
    let shown = if FREE_FORM.contains(&name) || len > LONGEST_SHOWN {
        format!("<redacted {len} chars>")
    } else {
        text.to_owned()
    };
    format!("{name}={shown} ({source}, {expiry})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_tokens_or_are_omitted() {
        assert_eq!(
            tokenize("/h/w/t", "/h", "/h/w", "/h/w/t").as_deref(),
            Some("$WORK_TARGET")
        );
        assert_eq!(tokenize("/elsewhere", "/h", "/h/w", ""), None);
    }

    #[test]
    fn free_form_and_long_values_ship_as_their_length() {
        assert_eq!(
            policy_line("expectedEmail", "a@b", "rules", "permanent"),
            "expectedEmail=<redacted 3 chars> (rules, permanent)"
        );
        assert_eq!(policy_line("x", "on", "rules", "-"), "x=on (rules, -)");
    }
}
