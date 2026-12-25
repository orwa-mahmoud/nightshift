//! The header of a record file and the prose after it. A header is a first line `---`, field
//! lines `key: value` (or `key:` when empty), then a line `---`. A file that does not open and close
//! that way has no header, so every field is empty and so is the body.

use crate::line_ends::without_mark;

fn bare(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn cr(line: &str) -> &'static str {
    if line.ends_with('\r') {
        "\r"
    } else {
        ""
    }
}

fn is_fence(line: &str) -> bool {
    bare(line) == "---"
}

/// The key of a field line: the text before its first colon when a space or nothing follows it.
fn field_key(line: &str) -> Option<&str> {
    let text = bare(line);
    let colon = text.find(':')?;
    if colon == 0 {
        return None;
    }
    let rest = &text[colon + 1..];
    (rest.is_empty() || rest.starts_with(' ')).then(|| &text[..colon])
}

fn field_value(line: &str) -> &str {
    let text = bare(line);
    text.find(':').map_or("", |colon| {
        let value = &text[colon + 1..];
        value.strip_prefix(' ').unwrap_or(value)
    })
}

/// The header line that holds the field `key`: the first written as records are, else one a person
/// wrote by hand, such as `status:approved` or `Status: approved`.
fn field_at(header: &[&str], key: &str) -> Option<usize> {
    let by_hand = |line: &str| {
        line.split_once(':')
            .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(key))
    };
    header
        .iter()
        .position(|l| field_key(l) == Some(key))
        .or_else(|| header.iter().position(|l| by_hand(l)))
}

/// The lines of a file as awk reads them, and whether its last byte is a newline.
fn lines(text: &str) -> (Vec<&str>, bool) {
    let ended = text.ends_with('\n');
    let body = text.strip_suffix('\n').unwrap_or(text);
    let lines = if text.is_empty() {
        Vec::new()
    } else {
        body.split('\n').collect()
    };
    (lines, ended)
}

fn closing(lines: &[&str]) -> Option<usize> {
    if !lines.first().is_some_and(|l| is_fence(without_mark(l))) {
        return None;
    }
    lines
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, l)| is_fence(l))
        .map(|(i, _)| i)
}

fn join(lines: &[String], ended: bool) -> String {
    let mut out = lines.join("\n");
    if ended && !lines.is_empty() {
        out.push('\n');
    }
    out
}

/// The value of one header field, or empty.
#[must_use]
pub fn get(text: &str, key: &str) -> String {
    let (lines, _) = lines(text);
    let Some(close) = closing(&lines) else {
        return String::new();
    };
    let header = &lines[1..close];
    field_at(header, key).map_or_default(|at| field_value(header[at]).to_owned())
}

/// The words after the header, without the navigation line; empty when there is no header.
#[must_use]
pub fn body(text: &str) -> String {
    let (lines, ended) = lines(text);
    let Some(close) = closing(&lines) else {
        return String::new();
    };
    let rest: Vec<String> = lines[close + 1..].iter().map(|l| (*l).to_owned()).collect();
    crate::nav::without(&join(&rest, ended))
}

/// The text with one header field replaced, or added before the closing fence; every other line
/// as it was, a Windows line ending included. `None` when there is no header, or the key or value
/// cannot be one field line.
#[must_use]
pub fn set(text: &str, key: &str, value: &str) -> Option<String> {
    let bad = |s: &str| s.contains(['\n', '\r']);
    if key.is_empty() || key.contains(':') || bad(key) || bad(value) {
        return None;
    }
    let (lines, ended) = lines(text);
    let close = closing(&lines)?;
    let written = |ending: &str| {
        if value.is_empty() {
            format!("{key}:{ending}")
        } else {
            format!("{key}: {value}{ending}")
        }
    };
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    if let Some(at) = field_at(&lines[1..close], key).map(|at| at + 1) {
        out[at] = written(cr(lines[at]));
    } else {
        let mut ending = cr(lines[close]);
        if ending.is_empty() && cr(lines[0]) == "\r" {
            ending = "\r";
        }
        out.insert(close, written(ending));
    }
    Some(join(&out, ended))
}

/// A header and body written fresh, fields in the order given.
#[must_use]
pub fn write(fields: &[(&str, &str)], body: &str) -> String {
    let mut out = String::from("---\n");
    for (key, value) in fields {
        out.push_str(key);
        out.push(':');
        if !value.is_empty() {
            out.push(' ');
            out.push_str(value);
        }
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows PowerShell writes the mark before a file it is asked to save as UTF-8.
    #[test]
    fn a_header_after_a_byte_order_mark_is_read_and_changed() {
        let text = "\u{feff}---\nstatus: open\n---\n# Title\n";
        assert_eq!(get(text, "status"), "open");
        let next = set(text, "status", "approved").expect("the field is set");
        assert_eq!(next, text.replace("open", "approved"));
        let found = crate::plan_records::decision("inbox/decisions/title-ab12.md", text);
        assert!(found.is_some_and(|d| d.title == "Title"));
    }

    #[test]
    fn a_field_written_by_hand_is_read_and_changed_in_its_place() {
        for line in ["status:approved", "Status: approved", "status : approved"] {
            let text = format!("---\nkind: decision\n{line}\n---\n# Title\n");
            assert_eq!(get(&text, "status"), "approved", "{line}");
            assert_eq!(
                set(&text, "status", "rejected").as_deref(),
                Some("---\nkind: decision\nstatus: rejected\n---\n# Title\n")
            );
        }
    }

    #[test]
    fn fields_read_and_change_in_place() {
        let text = "---\r\nkind: decision\r\nstatus: open\r\nby:\r\n---\r\n# Title\r\n";
        assert_eq!(get(text, "status"), "open");
        assert_eq!(get(text, "by"), "");
        assert_eq!(body(text), "# Title\r\n");
        let next = set(text, "status", "approved").expect("the field is set");
        assert_eq!(
            next,
            "---\r\nkind: decision\r\nstatus: approved\r\nby:\r\n---\r\n# Title\r\n"
        );
        let added = set(text, "answered", "2026-12-12").expect("the field is added");
        assert!(added.contains("by:\r\nanswered: 2026-12-12\r\n---\r\n"));
        assert_eq!(set("# no header\n", "a", "b"), None);
        assert_eq!(get("--- \nkind: x\n---\n", "kind"), "");
    }
}
