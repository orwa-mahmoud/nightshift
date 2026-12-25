//! The navigation line under a record's heading, between two markers: where the record is listed,
//! its neighbours, and what it came from and led to. The line belongs to the runtime, so a reader
//! of the record's own words leaves it out.

/// The line before the navigation.
pub const OPEN: &str = "<!-- nightshift:nav -->";
/// The line after it.
pub const CLOSE: &str = "<!-- /nightshift:nav -->";

fn blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// One link of the line.
#[must_use]
pub fn link(label: &str, target: &str) -> String {
    format!(
        "[{}]({})",
        label.replace(['[', ']'], ""),
        target.replace(' ', "%20")
    )
}

/// The record with `nav` under its first heading, between the markers. A record with no heading
/// is returned unchanged.
#[must_use]
pub fn set(text: &str, nav: &str) -> String {
    let raw: Vec<&str> = text.split_terminator('\n').collect();
    let plain: Vec<&str> = raw
        .iter()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let joined = |lines: &[&str]| lines.iter().fold(String::new(), |out, l| out + l + "\n");
    let Some(h) = plain.iter().position(|l| l.starts_with("# ")) else {
        return joined(&raw);
    };
    let start = plain[h + 1..]
        .iter()
        .position(|l| !blank(l))
        .map(|i| h + 1 + i)
        .filter(|&i| plain[i] == OPEN);
    let end = start.and_then(|s| {
        plain[s + 1..]
            .iter()
            .position(|l| *l == CLOSE)
            .map(|i| s + 1 + i)
    });
    if let (Some(s), Some(e)) = (start, end) {
        if e == s + 2 && plain[s + 1] == nav {
            return joined(&raw);
        }
        let mut out: Vec<&str> = raw[..=s].to_vec();
        out.push(nav);
        out.extend(&raw[e..]);
        return joined(&out);
    }
    let mut out: Vec<&str> = raw[..=h].to_vec();
    out.extend(["", OPEN, nav, CLOSE, ""]);
    let (mut i, mut skipped) = (h + 1, false);
    while i < raw.len() {
        if plain[i] == OPEN {
            if let Some(c) = plain[i + 1..].iter().position(|l| *l == CLOSE) {
                i += c + 2;
                continue;
            }
        }
        if !skipped && blank(plain[i]) {
            skipped = true;
            i += 1;
            continue;
        }
        skipped = true;
        out.push(raw[i]);
        i += 1;
    }
    joined(&out)
}

/// The navigation the text has; `None` when it has none.
#[must_use]
pub fn line(text: &str) -> Option<String> {
    text.lines()
        .skip_while(|l| *l != OPEN)
        .nth(1)
        .filter(|l| *l != CLOSE)
        .map(str::to_owned)
}

/// The text without its navigation and the blank line [`set`] puts after it; text with none is
/// returned as it is.
#[must_use]
pub fn without(text: &str) -> String {
    let bare = |l: &str| l.trim_end_matches(['\n', '\r']).to_owned();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(open) = lines.iter().position(|l| bare(l) == OPEN) else {
        return text.to_owned();
    };
    let Some(close) = lines[open..].iter().position(|l| bare(l) == CLOSE) else {
        return text.to_owned();
    };
    let mut after = open + close + 1;
    if lines.get(after).is_some_and(|l| blank(l)) {
        after += 1;
    }
    let mut out = lines[..open].concat();
    out.push_str(&lines[after..].concat());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_reads_the_same_with_navigation_and_without() {
        for text in [
            "# Title\n\nWords.\n",
            "# Title\n\nWords.\n\nMore.\n",
            "# Title\r\n\r\nWords.\r\n",
        ] {
            let shown = set(text, "[Index](a.md)");
            assert!(shown.contains("[Index](a.md)"));
            assert_eq!(without(&shown).replace('\r', ""), text.replace('\r', ""));
            assert_eq!(set(&shown, "[Index](a.md)"), shown);
            assert_eq!(line(&shown).as_deref(), Some("[Index](a.md)"));
            assert_eq!(line(text), None);
        }
        assert_eq!(without("No marker.\n"), "No marker.\n");
        assert_eq!(without(&format!("{OPEN}\ncut\n")), format!("{OPEN}\ncut\n"));
    }
}
