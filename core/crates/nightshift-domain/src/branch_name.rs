//! What can be wrong with a branch name, in the words a person reads before anything starts.

use crate::normal_form::composed;

/// The most bytes a branch's name takes: Git keeps it as a file, and a worktree's record beside it.
const LONGEST: usize = 200;
/// The characters Git keeps for naming revisions and patterns.
const GITS_OWN: [char; 7] = ['~', '^', ':', '?', '*', '[', '\\'];

/// One thing that keeps a name from being a shift's branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Spaces,
    Characters,
    Dash,
    Slashes,
    Dots,
    Lock,
    Reserved,
    Long,
    /// A branch whose name opens or continues this one is there.
    Clash,
    /// The branch is checked out in another folder.
    Held,
    /// Git refuses it for a reason of its own.
    Refused,
}

impl Problem {
    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Spaces => "spaces",
            Self::Characters => "characters",
            Self::Dash => "dash",
            Self::Slashes => "slashes",
            Self::Dots => "dots",
            Self::Lock => "lock",
            Self::Reserved => "reserved",
            Self::Long => "long",
            Self::Clash => "clash",
            Self::Held => "held",
            Self::Refused => "refused",
        }
    }

    fn why(self) -> String {
        match self {
            Self::Spaces => "it has spaces; use dashes instead".to_owned(),
            Self::Characters => {
                "it has a character Git keeps for itself: ~ ^ : ? * [ \\ or a control character"
                    .to_owned()
            }
            Self::Dash => "it starts with a dash".to_owned(),
            Self::Slashes => "it starts or ends with a slash, or has two in a row".to_owned(),
            Self::Dots => {
                "it ends with a dot, has two dots in a row, or a part of it starts with one"
                    .to_owned()
            }
            Self::Lock => "a part of it ends with .lock".to_owned(),
            Self::Reserved => "Git uses HEAD, @ and @{ for itself".to_owned(),
            Self::Long => format!("it is longer than the {LONGEST} bytes Git has room for"),
            Self::Clash => "another branch has that name as a part of its own".to_owned(),
            Self::Held => "it is checked out in another folder".to_owned(),
            Self::Refused => "Git does not accept it".to_owned(),
        }
    }

    /// The sentence that says why `name` cannot be used.
    #[must_use]
    pub fn of_name(self, name: &str) -> String {
        format!("\"{name}\" cannot be used as a branch name: {}", self.why())
    }
}

/// What Git's naming rules hold against `name`; `None` when they hold nothing.
#[must_use]
pub fn problem(name: &str) -> Option<Problem> {
    let parts = || name.split('/');
    [
        (name.contains(' '), Problem::Spaces),
        (
            name.contains(|c: char| c.is_control() || GITS_OWN.contains(&c)),
            Problem::Characters,
        ),
        (name.starts_with('-'), Problem::Dash),
        (parts().any(str::is_empty), Problem::Slashes),
        (
            name.contains("@{") || ["@", "HEAD"].contains(&name),
            Problem::Reserved,
        ),
        (
            name.ends_with('.') || name.contains("..") || parts().any(|p| p.starts_with('.')),
            Problem::Dots,
        ),
        (
            parts().any(|p| p.strip_suffix(".lock").is_some()),
            Problem::Lock,
        ),
        (name.len() > LONGEST, Problem::Long),
    ]
    .into_iter()
    .find_map(|(wrong, problem)| wrong.then_some(problem))
}

/// `name` as a disk that ignores case, and how an accent was typed, compares it, letter by letter.
#[must_use]
pub fn folded(name: &str) -> String {
    let folded: String = name
        .chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect();
    composed(&folded)
}

#[cfg(test)]
mod tests {
    use super::{folded, problem, Problem};

    #[test]
    fn names_that_differ_by_case_alone_fold_to_one_in_any_script() {
        for (a, b) in [
            ("Feat/Main", "feat/main"),
            ("ÉTÉ", "e\u{301}te\u{301}"),
            ("ΟΔΟΣ", "οδος"),
        ] {
            assert_eq!(folded(a), folded(b));
        }
        assert_ne!(folded("main"), folded("máin"));
    }

    #[test]
    fn a_name_git_refuses_is_told_what_is_wrong_and_one_it_takes_is_not() {
        for (name, wrong) in [
            ("my new branch", Problem::Spaces),
            ("a:b", Problem::Characters),
            ("a\tb", Problem::Characters),
            ("-x", Problem::Dash),
            ("", Problem::Slashes),
            ("a//b", Problem::Slashes),
            ("a/", Problem::Slashes),
            ("a..b", Problem::Dots),
            ("a/.b", Problem::Dots),
            ("a.", Problem::Dots),
            ("a.lock/b", Problem::Lock),
            ("HEAD", Problem::Reserved),
            ("a@{1}", Problem::Reserved),
        ] {
            assert_eq!(problem(name), Some(wrong), "{name:?}");
        }
        for name in [
            "feat/export-notes",
            "v1.2",
            "ميزة/تصدير",
            "user@host",
            "fix_#12",
        ] {
            assert_eq!(problem(name), None, "{name:?}");
        }
        assert_eq!(problem(&"ميزة".repeat(40)), Some(Problem::Long));
    }
}
