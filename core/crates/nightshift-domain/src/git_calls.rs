//! The calls of `git` one shell command makes, in the order it makes them, each with the folders
//! the command moved through before it; and how a `git commit` picks what it writes. The words
//! are read as the shell reads them, so a path with a space is one path and a quoted text that
//! mentions a command is no call of it.

use crate::hardhat_heredoc::reduce_heredocs_read_as_data;
use crate::replaced::{commands, program_name, started};

/// The options of `git` itself whose value is the next word.
pub(crate) const GLOBAL_VALUES: [&str; 5] = ["-C", "-c", "--git-dir", "--work-tree", "--namespace"];

/// One call of `git`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitCall {
    /// The folders it moves to from where the command starts, each from the one before.
    pub folders: Vec<String>,
    /// The variables set for it and the options before its verb, without `-C`.
    pub options: Vec<String>,
    pub verb: String,
    pub args: Vec<String>,
}

impl GitCall {
    /// Whether it names its repository's folders itself, apart from the folder it runs in.
    #[must_use]
    pub fn moves_git_folder(&self) -> bool {
        ["--git-dir", "--work-tree", "GIT_DIR=", "GIT_WORK_TREE="]
            .iter()
            .any(|named| self.options.iter().any(|o| o.starts_with(named)))
    }

    /// Whether it sets the author's address on its own command line.
    #[must_use]
    pub fn sets_author(&self) -> bool {
        let configured = |o: &String| o.to_ascii_lowercase().starts_with("user.email=");
        let author = |a: &String| a == "--author" || a.starts_with("--author=");
        self.options.iter().any(configured) || self.args.iter().any(author)
    }
}

/// The calls of `git` the command `line` makes, in order.
#[must_use]
pub fn git_calls(line: &str) -> Vec<GitCall> {
    let mut folders: Vec<String> = Vec::new();
    let mut calls = Vec::new();
    for simple in commands(&reduce_heredocs_read_as_data(line)) {
        let words = without_input(simple.words);
        let Some(at) = started(&words) else {
            continue;
        };
        let args = &words[at + 1..];
        match program_name(&words[at]) {
            "cd" | "pushd" | "Set-Location" => match args.first().map(String::as_str) {
                Some("-") => drop(folders.pop()),
                None => folders.push("~".into()),
                Some(_) => folders.extend(args.iter().find(|a| !a.starts_with('-')).cloned()),
            },
            "popd" => drop(folders.pop()),
            "git" => calls.extend(call(&words[..at], args, &folders)),
            _ => {}
        }
    }
    calls
}

/// The words without what is read from a file or a heredoc: `<`, `<<` and `<<<` with what each
/// names.
pub(crate) fn without_input(words: Vec<String>) -> Vec<String> {
    let mut named = false;
    let input = |w: &String| {
        let skip = std::mem::take(&mut named);
        named = matches!(w.as_str(), "<" | "<<" | "<<-" | "<<<");
        !(skip || w.starts_with('<'))
    };
    words.into_iter().filter(input).collect()
}

fn call(set: &[String], words: &[String], folders: &[String]) -> Option<GitCall> {
    let mut made = GitCall {
        folders: folders.to_vec(),
        options: set.to_vec(),
        ..GitCall::default()
    };
    let mut rest = words.iter();
    loop {
        let word = rest.next()?;
        if !word.starts_with('-') {
            made.verb.clone_from(word);
            made.args = rest.cloned().collect();
            return Some(made);
        }
        let takes_one = GLOBAL_VALUES.contains(&word.as_str());
        match rest.as_slice().first().filter(|_| takes_one) {
            Some(folder) if word == "-C" => made.folders.push(folder.clone()),
            Some(value) => made.options.extend([word.clone(), value.clone()]),
            None => made.options.push(word.clone()),
        }
        if takes_one {
            rest.next();
        }
    }
}

/// What a `git commit` writes besides, or in place of, what is staged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picks {
    /// What is staged.
    Staged,
    /// Every change of a tracked file too.
    Tracked,
    /// The paths it names too.
    Include,
    /// Only the paths it names.
    Only,
}

/// The options of a commit whose value is the next word.
const COMMIT_VALUES: [&str; 10] = [
    "--message",
    "--file",
    "--author",
    "--date",
    "--cleanup",
    "--trailer",
    "--template",
    "--reuse-message",
    "--reedit-message",
    "--fixup",
];
/// The options of a commit that pick by hand, or rewrite an earlier commit.
const COMMIT_UNREAD: [&str; 4] = [
    "--amend",
    "--patch",
    "--interactive",
    "--pathspec-from-file",
];

/// How a `git commit` with `args` picks what it writes, and the paths it names.
///
/// # Errors
/// The word that makes what it writes unknown before it runs.
pub fn commit_picks(args: &[String]) -> Result<(Picks, Vec<String>), String> {
    let (mut picks, mut paths) = (Picks::Staged, Vec::new());
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let name = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
        if word == "--" {
            paths.extend(words.by_ref().cloned());
        } else if COMMIT_UNREAD.contains(&name) {
            return Err(word.clone());
        } else if word.starts_with("--") {
            picks = named_pick(name).unwrap_or(picks);
            if COMMIT_VALUES.contains(&word.as_str()) {
                words.next();
            }
        } else if let Some(letters) = word.strip_prefix('-').filter(|l| !l.is_empty()) {
            if commit_letters(letters, &mut picks).ok_or_else(|| word.clone())? {
                words.next();
            }
        } else {
            paths.push(word.clone());
        }
    }
    if picks == Picks::Staged && !paths.is_empty() {
        picks = Picks::Only;
    }
    Ok((picks, paths))
}

/// How a commit's long option `name` picks what is written; `None` for any other option.
fn named_pick(name: &str) -> Option<Picks> {
    match name {
        "--all" => Some(Picks::Tracked),
        "--include" => Some(Picks::Include),
        "--only" => Some(Picks::Only),
        _ => None,
    }
}

/// Reads a bundle of a commit's short options, and says whether the next word is the value of the
/// last one. `None` when one of them picks by hand.
fn commit_letters(letters: &str, picks: &mut Picks) -> Option<bool> {
    for (at, letter) in letters.char_indices() {
        match letter {
            'a' => *picks = Picks::Tracked,
            'i' => *picks = Picks::Include,
            'o' => *picks = Picks::Only,
            'p' => return None,
            // What follows in the word is the option's own value.
            'm' | 'F' | 'C' | 'c' | 't' => return Some(at + 1 == letters.len()),
            'S' | 'u' => return Some(false),
            _ => {}
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn each_call_stands_in_the_folder_the_command_moved_to() {
        let calls = git_calls(
            "cd '/w/my app' && git add \"my file\" b \\\n  c 2>&1 | tail -3; git -C web -c a=b commit -m x < note; echo git push",
        );
        let read: Vec<(Vec<String>, String, Vec<String>)> = calls
            .into_iter()
            .map(|c| (c.folders, c.verb, c.args))
            .collect();
        assert_eq!(
            read,
            [
                (
                    vec!["/w/my app".to_owned()],
                    "add".to_owned(),
                    vec!["my file".to_owned(), "b".into(), "c".into()]
                ),
                (
                    vec!["/w/my app".into(), "web".into()],
                    "commit".into(),
                    words("-m x")
                ),
            ]
        );
        let there_and_back = git_calls("cd api; git add a; cd -; git add b <<'X'\ngit push\nX");
        assert_eq!(there_and_back[1].folders, Vec::<String>::new());
        assert_eq!(there_and_back[1].args, ["b"]);
    }

    #[test]
    fn a_script_its_program_reads_hides_no_call_after_it() {
        let cmd = "python3 - <<'EOF'\ntext = '''the owner's rule'''\nEOF\ngit add src/key.txt && git commit -m 'feat: a key'";
        let verbs: Vec<String> = git_calls(cmd).into_iter().map(|c| c.verb).collect();
        assert_eq!(verbs, ["add", "commit"], "{cmd}");
        // A shell handed its script through stdin still runs it, so its calls are the command's own.
        for run in [
            "bash <<'EOF'\ngit add a\ngit commit -m x\nEOF",
            "bash - <<'EOF'\ngit add a\ngit commit -m x\nEOF",
            "bash -s one <<'EOF'\ngit add a\ngit commit -m x\nEOF",
            "bash /dev/stdin <<'EOF'\ngit add a\ngit commit -m x\nEOF",
            "su deploy <<'EOF'\ngit add a\ngit commit -m x\nEOF",
            "docker exec -i box bash <<'EOF'\ngit add a\ngit commit -m x\nEOF",
        ] {
            let verbs: Vec<String> = git_calls(run).into_iter().map(|c| c.verb).collect();
            assert_eq!(verbs, ["add", "commit"], "{run}");
        }
    }

    #[test]
    fn a_commit_says_what_it_picks() {
        for (line, picks, paths) in [
            ("-q -m MSG --trailer x", Picks::Staged, &[][..]),
            ("-am MSG", Picks::Tracked, &[]),
            ("-sm MSG src", Picks::Only, &["src"]),
            ("-i a -F - -- -b", Picks::Include, &["a", "-b"]),
        ] {
            let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
            assert_eq!(commit_picks(&words(line)), Ok((picks, paths)), "{line}");
        }
        assert_eq!(commit_picks(&words("--amend")), Err("--amend".into()));
        assert_eq!(commit_picks(&words("-vp")), Err("-vp".into()));
    }
}
