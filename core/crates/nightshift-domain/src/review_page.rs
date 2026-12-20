//! The page of one review: its findings as a list a person reads and ticks off, and its verdict. A
//! Reviewer may write anything else on the page; only these lines are read.

use std::sync::LazyLock;

use regex::Regex;

pub const FINDINGS: &str = "## Findings";
const VERDICT: &str = "- Verdict: ";
const SERIOUS: &str = "serious";
const MINOR: &str = "minor";

static FINDING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- \[([ x])\] ([0-9]+)\. (serious|minor) · (.*)$").expect("compiles")
});

/// What a review came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Approved,
    ChangesRequested,
}

impl Verdict {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::ChangesRequested => "changes requested",
        }
    }
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Its number on the page, from 1.
    pub number: u32,
    pub serious: bool,
    pub what: String,
    /// Fixed and read again, or set aside.
    pub settled: bool,
}

impl Finding {
    fn line(&self) -> String {
        format!(
            "- [{}] {}. {} · {}",
            if self.settled { 'x' } else { ' ' },
            self.number,
            self.weight(),
            self.what
        )
    }

    #[must_use]
    pub fn weight(&self) -> &'static str {
        if self.serious {
            SERIOUS
        } else {
            MINOR
        }
    }
}

/// What a page says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// `None` while the review gave none.
    pub verdict: Option<Verdict>,
    pub findings: Vec<Finding>,
}

impl Page {
    /// The findings nobody settled yet.
    pub fn open(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| !f.settled)
    }
}

fn finding(line: &str) -> Option<Finding> {
    let c = FINDING.captures(line)?;
    Some(Finding {
        number: c[2].parse().ok()?,
        serious: &c[3] == SERIOUS,
        what: c[4].to_owned(),
        settled: &c[1] == "x",
    })
}

fn verdict(line: &str) -> Option<Verdict> {
    let said = line.strip_prefix(VERDICT)?;
    [Verdict::Approved, Verdict::ChangesRequested]
        .into_iter()
        .find(|v| said.starts_with(v.words()))
}

#[must_use]
pub fn parse(text: &str) -> Page {
    Page {
        verdict: text.lines().find_map(verdict),
        findings: text.lines().filter_map(finding).collect(),
    }
}

/// `text` as one line.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn joined(lines: &[String]) -> String {
    lines.iter().fold(String::new(), |out, l| out + l + "\n")
}

/// The page with one more finding, and its number. A page that approved the work asks for changes
/// now.
#[must_use]
pub fn add(text: &str, serious: bool, what: &str) -> (String, u32) {
    let page = parse(text);
    let number = page.findings.iter().map(|f| f.number).max().unwrap_or(0) + 1;
    let line = Finding {
        number,
        serious,
        what: flat(what),
        settled: false,
    }
    .line();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let last = lines.iter().rposition(|l| finding(l).is_some());
    if let Some(at) = last {
        lines.insert(at + 1, line);
    } else {
        let heading = lines.iter().position(|l| l.trim_end() == FINDINGS);
        let at = heading.unwrap_or_else(|| {
            lines.extend([String::new(), FINDINGS.to_owned()]);
            lines.len() - 1
        }) + 1;
        let rest = lines.get(at).is_some_and(|l| !l.trim().is_empty());
        lines.splice(at..at, [String::new(), line]);
        if rest {
            lines.insert(at + 2, String::new());
        }
    }
    let out = joined(&lines);
    if page.verdict == Some(Verdict::Approved) {
        return (decide(&out, Verdict::ChangesRequested, ""), number);
    }
    (out, number)
}

/// The page with the verdict `v`, given at `at`, in place of an earlier one.
#[must_use]
pub fn decide(text: &str, v: Verdict, at: &str) -> String {
    let said = if at.is_empty() {
        format!("{VERDICT}{}", v.words())
    } else {
        format!("{VERDICT}{} · {at}", v.words())
    };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if let Some(at) = lines.iter().position(|l| verdict(l).is_some()) {
        lines[at] = said;
        return joined(&lines);
    }
    let heading = lines.iter().position(|l| l.trim_end() == FINDINGS);
    let head = heading.unwrap_or(lines.len());
    let at = lines[..head]
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map_or(0, |n| n + 1);
    lines.insert(at, said);
    joined(&lines)
}

/// The page with finding `number` settled, and `why`; `None` when it has no such open finding.
#[must_use]
pub fn settle(text: &str, number: u32, why: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let (at, mut found) = lines
        .iter()
        .enumerate()
        .filter_map(|(n, l)| Some((n, finding(l)?)))
        .find(|(_, f)| f.number == number && !f.settled)?;
    found.settled = true;
    found.what = format!("{} · {}", found.what, flat(why));
    lines[at] = found.line();
    Some(joined(&lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str =
        "# Review 1: One\n\n- Reviewer: codex\n- Reads: the work of b, commit abc\n\n## Findings\n";

    #[test]
    fn findings_and_the_verdict_are_read_back_beside_what_the_reviewer_wrote() {
        let written = format!("{PAGE}\nIn my own words.\n");
        let (text, one) = add(&written, true, "It loses\n the file");
        let (text, two) = add(&text, false, "A name");
        let text = decide(&text, Verdict::ChangesRequested, "2026-12-20 05:00");
        assert_eq!((one, two), (1, 2));
        assert!(text.contains("- Reads: the work of b, commit abc\n- Verdict: changes requested · 2026-12-20 05:00\n\n## Findings\n\n- [ ] 1. serious · It loses the file\n- [ ] 2. minor · A name\n"), "{text}");
        assert!(text.contains("\nIn my own words.\n"), "{text}");
        let page = parse(&text);
        assert_eq!(page.verdict, Some(Verdict::ChangesRequested));
        assert_eq!(page.open().count(), 2);

        let text = settle(&text, 1, "set aside: it is meant so").expect("finding 1");
        assert!(settle(&text, 1, "again").is_none());
        let page = parse(&text);
        assert_eq!(page.open().map(|f| f.number).collect::<Vec<_>>(), [2]);
        assert!(text.contains("- [x] 1. serious · It loses the file · set aside: it is meant so\n"));
    }

    #[test]
    fn a_finding_after_an_approval_takes_the_approval_back() {
        let text = decide(PAGE, Verdict::Approved, "now");
        assert_eq!(parse(&text).verdict, Some(Verdict::Approved));
        let (text, _) = add(&text, true, "Seen late");
        assert_eq!(parse(&text).verdict, Some(Verdict::ChangesRequested));
        assert_eq!(text.matches("- Verdict:").count(), 1);
    }
}
