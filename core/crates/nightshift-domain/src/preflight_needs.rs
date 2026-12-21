//! Which elevation categories tonight's open items will need, read from their words. An item is
//! its checkbox line plus the lines under it, up to the next box or heading. Every box is numbered
//! so the report's item numbers are the ones the owner counts in the file; only open boxes are
//! scanned. Matching is the caller's: the guard's own `grep -E` runs over [`Scan::lines`].

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::elevation::scrub;
use crate::json;
use crate::resolve::CATEGORIES;

/// One open item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub source: String,
    pub index: usize,
    pub title: String,
}

/// The open items and the lines a pattern is matched against: `source<TAB>index<TAB>text`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scan {
    pub items: Vec<Item>,
    pub lines: Vec<String>,
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')
}

/// The text after `- [?]` when the line is a box: `(mark, rest)`.
fn boxed(line: &str) -> Option<(char, &str)> {
    let rest = line.trim_start_matches(space).strip_prefix('-')?;
    let rest = rest.trim_start_matches(space).strip_prefix('[')?;
    let mut chars = rest.chars();
    let mark = chars.next()?;
    let ok = space(mark) || matches!(mark, 'x' | 'X' | '-');
    let rest = chars.as_str().strip_prefix(']')?;
    ok.then_some((mark, rest))
}

fn emitted(line: &str) -> String {
    line.chars()
        .map(|c| match c {
            '\t' | '*' | '`' => ' ',
            '\n' | '\r' => c,
            c if c.is_ascii_control() => ' ',
            c => c,
        })
        .collect()
}

fn title_of(rest: &str) -> String {
    let t = scrub(&rest.trim_start_matches(space).replace(['*', '`'], ""));
    let mut out = String::with_capacity(t.len());
    let mut gap = false;
    for c in t.chars() {
        if space(c) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    if gap {
        out.push(' ');
    }
    let out = out.strip_prefix(' ').unwrap_or(&out);
    out.strip_suffix(' ').unwrap_or(out).to_owned()
}

/// The lines as `awk` reads them: split on newlines, carriage returns kept.
fn raw_lines(text: &str) -> impl Iterator<Item = &str> {
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .filter(move |_| !text.is_empty())
}

/// From the `## Items` heading to the end, as `sed` prints it.
#[must_use]
pub fn items_section(text: &str) -> String {
    let mut on = false;
    let mut out = String::new();
    for line in raw_lines(text) {
        on = on
            || line
                .strip_prefix("## Items")
                .is_some_and(|t| t.chars().all(space));
        if on {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

impl Scan {
    /// Add the boxes of one file, labelled `source`.
    pub fn add(&mut self, source: &str, text: &str) {
        let (mut n, mut open) = (0, false);
        for line in raw_lines(text) {
            if let Some((mark, rest)) = boxed(line) {
                n += 1;
                open = space(mark);
                if open {
                    self.items.push(Item {
                        source: source.to_owned(),
                        index: n,
                        title: title_of(rest),
                    });
                    self.lines.push(format!("{source}\t{n}\t{}", emitted(line)));
                }
                continue;
            }
            if line
                .strip_prefix("##")
                .is_some_and(|t| t.starts_with(space))
            {
                open = false;
                continue;
            }
            if open {
                self.lines.push(format!("{source}\t{n}\t{}", emitted(line)));
            }
        }
    }

    /// The `(source, index)` of each line a match vector marks.
    #[must_use]
    pub fn hits(&self, matched: &[bool]) -> Vec<(String, usize)> {
        self.lines
            .iter()
            .zip(matched)
            .filter(|(_, m)| **m)
            .filter_map(|(l, _)| {
                let mut f = l.splitn(3, '\t');
                let source = f.next()?.to_owned();
                Some((source, f.next()?.parse().ok()?))
            })
            .collect()
    }
}

/// What each item needs: `(source, index, category)`.
pub type Needs = BTreeSet<(String, usize, String)>;

/// How the open items stand against the policy: how many there are, how many have a gap, and
/// each gap as `category (item N)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    pub items: usize,
    pub gapped: usize,
    pub gaps: Vec<String>,
}

/// The tally of the open items' needs against `verdict`.
#[must_use]
pub fn tally(scan: &Scan, needs: &Needs, verdict: &dyn Fn(&str) -> String) -> Tally {
    let mut parts = Parts::default();
    for item in &scan.items {
        parts.add_item(item, needs, verdict);
    }
    Tally {
        items: scan.items.len(),
        gapped: parts.gapped,
        gaps: parts.summary,
    }
}

/// The report, as text and as JSON.
#[must_use]
pub fn report(
    scan: &Scan,
    needs: &Needs,
    verdict: &dyn Fn(&str) -> String,
    pattern_errors: &[String],
    as_json: bool,
) -> String {
    let mut parts = Parts::default();
    for item in &scan.items {
        parts.add_item(item, needs, verdict);
    }
    let Parts {
        text,
        gaps_json,
        items_json,
        summary,
        gapped,
    } = parts;
    if as_json {
        let errors: Vec<String> = pattern_errors.iter().map(|c| json::string(c)).collect();
        return format!(
            "{{\"gaps\":[{}],\"items\":[{}],\"patternErrors\":[{}],\"schemaVersion\":1}}\n",
            gaps_json.join(","),
            items_json.join(","),
            errors.join(",")
        );
    }
    let mut out = format!(
        "preflight: {} open items, {gapped} with gaps\n{text}",
        scan.items.len()
    );
    for category in pattern_errors {
        put!(out, "pattern error: elevation.{category}.pattern is not a valid grep -E pattern; the category counts as needed\n");
    }
    if summary.is_empty() {
        out.push_str("gaps: none\n");
    } else {
        put!(out, "gaps: {}\n", summary.join(", "));
    }
    out
}

/// The report's pieces, gathered item by item.
#[derive(Default)]
struct Parts {
    text: String,
    gaps_json: Vec<String>,
    items_json: Vec<String>,
    summary: Vec<String>,
    /// How many items have a gap.
    gapped: usize,
}

impl Parts {
    /// One item: each category it needs, how tonight's policy resolves it, and its gaps.
    fn add_item(&mut self, item: &Item, needs: &Needs, verdict: &dyn Fn(&str) -> String) {
        let title = json::string(&item.title);
        let (mut block, mut needs_json, mut has_gap) = (String::new(), Vec::new(), false);
        for category in CATEGORIES
            .iter()
            .filter(|c| needs.contains(&(item.source.clone(), item.index, (**c).to_owned())))
        {
            let resolved = verdict(category);
            let allowed = resolved == "allow";
            needs_json.push(format!(
                "{{\"allowed\":{allowed},\"category\":\"{category}\",\"resolved\":\"{resolved}\"}}"
            ));
            block.push_str(&need_line(category, &resolved));
            if allowed {
                continue;
            }
            self.gaps_json
                .push(format!("{{\"category\":\"{category}\",\"title\":{title}}}"));
            self.summary
                .push(format!("{category} (item {})", item.index));
            has_gap = true;
        }
        self.gapped += usize::from(has_gap);
        if block.is_empty() {
            block.push_str("  needs nothing\n");
        }
        put!(
            self.text,
            "item {} [{}] {}\n{block}",
            item.index,
            item.source,
            item.title
        );
        self.items_json.push(format!(
            "{{\"needs\":[{}],\"source\":{},\"title\":{title}}}",
            needs_json.join(","),
            json::string(&item.source)
        ));
    }
}

/// The report's line for one category an item needs, by how the policy resolves it.
fn need_line(category: &str, resolved: &str) -> String {
    match resolved {
        "allow" => format!("  needs {category} (allowed)\n"),
        "exact-plan" => format!("  needs {category} (allowed only for the approved plan)\n"),
        _ => format!("  needs {category} (denied)\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_box_is_counted_and_only_open_ones_are_scanned() {
        let mut scan = Scan::default();
        scan.add(
            "punch-list",
            "## Items\n\n- [x] **1. Done.**\n- [ ] **2. Run `sudo` here.**\n  - Done when: ok\n## Next\nafter\n",
        );
        assert_eq!(
            scan.items,
            vec![Item {
                source: "punch-list".into(),
                index: 2,
                title: "2. Run sudo here.".into()
            }]
        );
        assert_eq!(
            scan.lines,
            vec![
                "punch-list\t2\t- [ ]   2. Run  sudo  here.  ",
                "punch-list\t2\t  - Done when: ok"
            ]
        );
    }
}
