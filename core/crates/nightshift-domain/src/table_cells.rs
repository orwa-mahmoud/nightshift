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
