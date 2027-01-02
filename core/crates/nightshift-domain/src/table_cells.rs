//! The cells of a Markdown table's row, where a `|` that belongs to the text has a backslash before
//! it.

/// `text` as one cell holds it: on one line, no `|` of its own ending the cell early.
#[must_use]
pub fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// The cells of `row`, given without its outer `|`, each as it is written.
#[must_use]
pub fn split(row: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut from = 0;
    for (at, _) in row.match_indices('|') {
        if !row[..at].ends_with('\\') {
            cells.push(&row[from..at]);
            from = at + 1;
        }
    }
    cells.push(&row[from..]);
    cells
}

/// The table row `line` with `text` in its cell `at`, counted from zero, and every other cell and its
/// line end as they were; `line` itself when it has no such cell.
#[must_use]
pub fn with_cell(line: &str, at: usize, text: &str) -> String {
    let set = format!(" {} ", cell(text));
    let row = line.trim_end_matches(['\r', '\n']);
    let Some(inner) = row.strip_prefix('|').and_then(|r| r.strip_suffix('|')) else {
        return line.to_owned();
    };
    let mut cells = split(inner);
    let Some(old) = cells.get_mut(at) else {
        return line.to_owned();
    };
    *old = &set;
    format!("|{}|{}", cells.join("|"), &line[row.len()..])
}

#[cfg(test)]
mod tests {
    use super::{cell, split};

    #[test]
    fn a_bar_in_the_text_ends_no_cell() {
        let row = format!("{}|ticked", cell("Support a | b"));
        assert_eq!(split(&row), ["Support a \\| b", "ticked"]);
        assert_eq!(split("a||b"), ["a", "", "b"]);
    }
}
