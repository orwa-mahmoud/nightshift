//! The commands a project's own notes tell a reader to run, such as how its README says to test it.

/// The longest line kept, in characters.
const LINE: usize = 200;
/// The most lines kept from one file.
const LINES: usize = 30;

/// The lines of a Markdown note that hold a command: those of its code blocks, and any with code in
/// them, in order.
#[must_use]
pub fn in_note(markdown: &str) -> Vec<String> {
    let mut fenced = false;
    markdown
        .lines()
        .map(str::trim)
        .filter(|line| {
            let fence = line.starts_with("```") || line.starts_with("~~~");
            fenced ^= fence;
            !fence && !line.is_empty() && (fenced || line.matches('`').count() >= 2)
        })
        .map(|line| line.chars().take(LINE).collect())
        .take(LINES)
        .collect()
}

/// The targets a Makefile names, in order.
#[must_use]
pub fn in_makefile(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(':')?;
            let plain = !name.is_empty()
                && !rest.starts_with('=')
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            plain.then(|| name.to_owned())
        })
        .take(LINES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{in_makefile, in_note};

    #[test]
    fn a_note_gives_its_commands_and_not_its_prose() {
        let readme = "# Tides\n\nNotes about the tide.\n\nRun the tests with `python3 -m unittest`.\n\n```bash\nnpm run build\n\nnpm test\n```\n\nThat is all.\n";
        assert_eq!(
            in_note(readme),
            [
                "Run the tests with `python3 -m unittest`.",
                "npm run build",
                "npm test"
            ]
        );
    }

    #[test]
    fn a_makefile_gives_its_targets_and_not_its_variables() {
        assert_eq!(
            in_makefile("CC := gcc\n.PHONY: test\ntest: build\n\tgo test ./...\nbuild-all:\n"),
            ["test", "build-all"]
        );
    }
}
