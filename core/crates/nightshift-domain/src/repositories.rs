//! The repositories a workspace works on: the names and paths its owner chose, as the work-target
//! record keeps them, and the ones an item's own `Repositories:` line narrows its work to.

use std::sync::LazyLock;

use regex::Regex;

/// The word that opens a chosen repository's line in the work-target record.
const FIELD: &str = "repository=";

/// The word an item's own line of repositories opens with.
pub const LINE_NAME: &str = "Repositories";

/// An item's own line that names the repositories it works in.
static LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+- Repositories:(.*)$").expect("compiles"));
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_][A-Za-z0-9._-]*$").expect("compiles"));

/// One chosen repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// What plans and records call it; it also names a folder, so it is one plain word.
    pub name: String,
    /// Its folder, relative to the workspace, with `/` between folders.
    pub path: String,
}

/// Whether `name` can name a repository.
#[must_use]
pub fn is_name(name: &str) -> bool {
    NAME.is_match(name)
}

/// The name a repository goes by when its owner gives none: its folder's, with `-` for each
/// character a name cannot hold.
#[must_use]
pub fn name_for(folder: &str) -> String {
    let plain: String = folder
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') => c,
            _ => '-',
        })
        .collect();
    plain.trim_start_matches(['.', '-']).to_owned()
}

/// The line that records `repository`.
#[must_use]
pub fn record_line(repository: &Repository) -> String {
    format!("{FIELD}{} {}", repository.name, repository.path)
}

/// The repositories a work-target record names, on the lines under its first.
///
/// # Errors
/// A line is not a repository's.
pub fn recorded(record: &str) -> Result<Vec<Repository>, String> {
    record
        .lines()
        .enumerate()
        .skip(1)
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(at, line)| {
            line.strip_prefix(FIELD)
                .and_then(|rest| rest.split_once(' '))
                .filter(|(name, path)| is_name(name) && !path.is_empty())
                .map(|(name, path)| Repository {
                    name: name.to_owned(),
                    path: path.to_owned(),
                })
                .ok_or_else(|| {
                    format!(
                        "line {} of the work-target record names no repository: {line}",
                        at + 1
                    )
                })
        })
        .collect()
}

/// The names of `repositories`, for a person to read.
#[must_use]
pub fn names(repositories: &[Repository]) -> String {
    repositories
        .iter()
        .map(|r| r.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The line that has an item work in the repositories `names`.
#[must_use]
pub fn line(names: &[String]) -> String {
    format!("- {LINE_NAME}: {}", names.join(", "))
}

/// The repositories an item's own lines name; `None` when it has no such line.
#[must_use]
pub fn named(body: &[String]) -> Option<Vec<String>> {
    let lines: Vec<String> = body
        .iter()
        .filter_map(|line| LINE.captures(line).map(|c| c[1].to_owned()))
        .collect();
    (!lines.is_empty()).then(|| {
        lines
            .iter()
            .flat_map(|said| said.split(','))
            .map(|name| name.trim().trim_matches('`').to_owned())
            .filter(|name| !name.is_empty())
            .collect()
    })
}

/// The repositories an item with the lines `body` works in, of the ones `chosen` for the
/// workspace: the ones it names, or all of them when it names none.
///
/// # Errors
/// Its line is empty, or names a repository that is not among the chosen ones.
pub fn scope<'a>(body: &[String], chosen: &'a [Repository]) -> Result<Vec<&'a Repository>, String> {
    let Some(named) = named(body) else {
        return Ok(chosen.iter().collect());
    };
    if named.is_empty() {
        return Err(format!(
            "its Repositories line is empty; name some of {}, or remove the line to work in all of them",
            names(chosen)
        ));
    }
    if let Some(unknown) = named.iter().find(|n| !chosen.iter().any(|r| r.name == **n)) {
        return Err(format!(
            "its Repositories line names {unknown}, which is not one of the workspace's repositories: {}",
            names(chosen)
        ));
    }
    Ok(chosen.iter().filter(|r| named.contains(&r.name)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_edit::{self, Edit, Parts};
    use crate::plan_records;

    fn chosen() -> Vec<Repository> {
        ["api apps/the api", "web web", "docs docs"]
            .iter()
            .map(|said| {
                let (name, path) = said.split_once(' ').unwrap();
                Repository {
                    name: name.to_owned(),
                    path: path.to_owned(),
                }
            })
            .collect()
    }

    fn scoped(text: &str) -> Vec<Result<String, String>> {
        let chosen = chosen();
        plan_records::plan("", text, None)
            .items
            .iter()
            .map(|i| {
                scope(&i.body, &chosen).map(|of| {
                    of.iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
            })
            .collect()
    }

    const PLAN: &str = "# Punch List — n\n\n## Items\n\n- [ ] **One.** <!-- id: a1aa -->\n  - Build it.\n  - Verify: it runs.\n  - Repositories: `web`, api\n  - Worker: cursor\n- [ ] **Two.** <!-- id: b2bb -->\n  - Build it.\n- [ ] **Three.** <!-- id: c3cc -->\n  - Repositories: api, shop\n- [ ] **Four.** <!-- id: d4dd -->\n  - Repositories:\n";

    #[test]
    fn an_item_works_in_the_repositories_it_names_or_in_all_of_them() {
        let all = scoped(PLAN);
        assert_eq!(all[0].as_deref(), Ok("api web"));
        assert_eq!(all[1].as_deref(), Ok("api web docs"));
        assert!(all[2].as_ref().is_err_and(|why| why.contains("shop")));
        assert!(all[3].is_err());
    }

    #[test]
    fn an_items_repositories_stay_when_its_words_are_written_again() {
        let text = plan_edit::apply(
            PLAN,
            &Edit::Change {
                id: "a1aa".into(),
                title: Some("One more".into()),
                parts: Parts {
                    what: Some("Build both.".into()),
                    verify: Some(String::new()),
                    ..Parts::default()
                },
            },
        )
        .expect("the edit is made");
        assert_eq!(scoped(&text)[0].as_deref(), Ok("api web"));
        let moved = plan_edit::apply(
            &text,
            &Edit::Move {
                id: "a1aa".into(),
                place: 2,
            },
        )
        .expect("the edit is made");
        assert_eq!(scoped(&moved)[1].as_deref(), Ok("api web"));
    }

    #[test]
    fn a_record_gives_back_the_repositories_it_was_written_from() {
        let lines: Vec<String> = chosen().iter().map(record_line).collect();
        let record = format!(".\n{}\n", lines.join("\n"));
        assert_eq!(recorded(&record), Ok(chosen()));
        assert!(recorded(".\nrepository=../up web\n").is_err());
        assert!(recorded(".\nweb\n").is_err());
    }
}
