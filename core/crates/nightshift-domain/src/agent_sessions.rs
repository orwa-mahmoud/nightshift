//! What is read from the sessions that agents keep: the words that name one, the project one worked
//! in, and the sessions a text names.

use std::sync::LazyLock;

use regex::Regex;

use crate::helpers::task_line;
use crate::words::pattern;

/// The tags Cursor and Antigravity put around what the person wrote.
const ASKED: [&str; 2] = ["user_query", "USER_REQUEST"];
/// How the rules an agent adds to a conversation by itself begin.
const RULES: &str = "# AGENTS.md instructions";
/// The folders in which worktrees of a project are made, inside it.
const WORKTREES: [&str; 2] = ["/.nightshift/worktrees/", "/.claude/worktrees/"];

static ID: LazyLock<Regex> =
    LazyLock::new(|| pattern("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"));

/// Whether `name` is a session's id and nothing else.
#[must_use]
pub fn is_id(name: &str) -> bool {
    id_at_start(name) == Some(name)
}

/// The session's id that `name` begins with.
#[must_use]
pub fn id_at_start(name: &str) -> Option<&str> {
    ID.find(name)
        .filter(|found| found.start() == 0)
        .map(|found| found.as_str())
}

/// Every session's id in `text`.
pub fn ids_in(text: &str) -> impl Iterator<Item = &str> {
    ID.find_iter(text).map(|found| found.as_str())
}

/// The first words of a message of the person, without what the agent's program put around them;
/// `None` when nothing in it is theirs. A message that an agent cut short may end inside what was put
/// around it.
#[must_use]
pub fn first_words(message: &str) -> Option<String> {
    task_line(persons_words(message)?)
}

/// The words of a person in `message`, without what their agent's program put around them; `None` when
/// they wrote none of it.
#[must_use]
pub fn persons_words(message: &str) -> Option<&str> {
    let mut rest = message.trim();
    while let Some(tagged) = rest.strip_prefix('<') {
        let name: String = tagged
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            .collect();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            break;
        }
        let closed = rest.split_once(&format!("</{name}>"));
        if ASKED.contains(&name.as_str()) {
            let inside = closed.map_or(rest, |(inside, _)| inside);
            rest = inside.split_once('>')?.1;
            break;
        }
        rest = closed?.1.trim_start();
    }
    let rest = rest.trim();
    (!rest.is_empty() && !rest.starts_with(RULES)).then_some(rest)
}

/// The folder of the project that work in `folder` belongs to: a worktree made inside a project is
/// that project's.
#[must_use]
pub fn project_folder(folder: &str) -> &str {
    WORKTREES
        .iter()
        .filter_map(|inside| folder.find(inside))
        .min()
        .map_or(folder, |at| &folder[..at])
}

#[cfg(test)]
mod tests {
    use super::{first_words, id_at_start, ids_in, is_id, project_folder};

    const ID: &str = "0e6b6f0e-1111-4222-8333-444455556666";

    #[test]
    fn the_first_words_are_the_persons_and_not_what_a_program_put_around_them() {
        let asked = "<timestamp>Sunday</timestamp>\n<user_query>\nFix the\nheader\n</user_query>";
        assert_eq!(first_words(asked).as_deref(), Some("Fix the header"));
        assert_eq!(
            first_words("<system-reminder>x</system-reminder> Go on").as_deref(),
            Some("Go on")
        );
        assert_eq!(first_words("<command-name>/clear</command-name>"), None);
        assert_eq!(first_words("# AGENTS.md instructions\n\nRules"), None);
        assert_eq!(first_words("<3 this").as_deref(), Some("<3 this"));
        assert_eq!(
            first_words("<USER_REQUEST>\nFix the hea").as_deref(),
            Some("Fix the hea")
        );
        assert_eq!(first_words("<environment_context>\n<cwd>/w"), None);
    }

    #[test]
    fn work_in_a_worktree_is_its_projects() {
        for made in ["/.nightshift/worktrees/ab12", "/.claude/worktrees/x/src"] {
            assert_eq!(project_folder(&format!("/w/shop{made}")), "/w/shop");
        }
        assert_eq!(project_folder("/w/shop/api"), "/w/shop/api");
    }

    #[test]
    fn ids_are_told_from_other_names() {
        assert!(is_id(ID));
        assert!(!is_id(&format!("{ID}.jsonl")));
        assert_eq!(id_at_start(&format!("{ID}.jsonl")), Some(ID));
        assert_eq!(id_at_start(&format!("agent-{ID}")), None);
        assert_eq!(
            ids_in(&format!("a/{ID}.jsonl\tb")).collect::<Vec<_>>(),
            [ID]
        );
    }
}
