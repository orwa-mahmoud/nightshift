//! The page of one review: its findings as a list a person reads and ticks off, and its verdict. A
//! finding written by hand in another form is read too. Whatever else stands under the findings is
//! kept as a line nobody could read, so it is never taken for silence; above them, and under a
//! heading of its own, a Reviewer may write anything.

use std::sync::LazyLock;

use regex::Regex;

use crate::line_ends::one_line;

pub const FINDINGS: &str = "## Findings";
const VERDICT: &str = "- Verdict: ";
/// The line of a page that says who reviews.
pub const REVIEWER: &str = "- Reviewer: ";
const ROUND: &str = "- Round: ";
const BY_REVIEWER: &str = " \u{b7} Reviewer ";
const FIXED: &str = "fixed, as review ";
const SET_ASIDE: &str = "set aside by the Coordinator: ";
const SERIOUS: &str = "serious";
const MINOR: &str = "minor";

static FINDING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- \[([ x])\] ([0-9]+)\. (serious|minor) · (.*)$").expect("compiles")
});

/// A list item under the findings, as a person writes one: a mark, then perhaps a box, a number and a
/// weight, with anything between them.
static WRITTEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s{0,3}(?:[-*+]|([0-9]+)[.)])\s+(?:\[([ xX]?)\]\s*)?(?:#?([0-9]+)[.):]?\s+)?(.*)$",
    )
    .expect("compiles")
});
/// The weight a finding opens with, in bold or brackets or neither, and what divides it from the
/// rest.
static WEIGHT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[*_\[(`]*(serious|blocker|blocking|critical|major|severe|high|medium|minor|low|nit|nitpick|trivial|cosmetic|suggestion)s?[*_\])`]*\s*(?:[-\u{2013}\u{2014}:\u{b7}|.]+\s*)?[*_]*\s*(.*)$")
        .expect("compiles")
});
const SMALL: [&str; 7] = [
    MINOR,
    "low",
    "nit",
    "nitpick",
    "trivial",
    "cosmetic",
    "suggestion",
];
/// What a person writes when there is nothing to list.
static NOTHING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[\s\-*+_]*(?:none|n/a|nothing(?: found| to report)?|no (?:open |further )?(?:findings?|issues?|problems?)(?: found)?)[\s.*_]*$")
        .expect("compiles")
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

/// What became of a finding that was settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// The work changed, and review `u32` read it again.
    Fixed(u32),
    /// The Coordinator let it stand, for this reason.
    SetAside(String),
}

impl Settled {
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Fixed(review) => format!("{FIXED}{review} read it"),
            Self::SetAside(why) => format!("{SET_ASIDE}{why}"),
        }
    }

    fn parse(words: &str) -> Option<Self> {
        if let Some(why) = words.strip_prefix(SET_ASIDE) {
            return Some(Self::SetAside(why.to_owned()));
        }
        let review = words.strip_prefix(FIXED)?.strip_suffix(" read it")?;
        review.parse().ok().map(Self::Fixed)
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

    /// What was found, and what became of it where the page says so.
    #[must_use]
    pub fn outcome(&self) -> (&str, Option<Settled>) {
        if self.settled {
            for (at, _) in self.what.match_indices(" · ") {
                let words = &self.what[at + " · ".len()..];
                if let Some(settled) = Settled::parse(words) {
                    return (&self.what[..at], Some(settled));
                }
            }
        }
        (&self.what, None)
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

/// Which Reviewer of an item gives a review, and in which round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn {
    /// From 1; every Reviewer reads the same work once in a round.
    pub round: u32,
    /// The Reviewer's number, as the plan lists them.
    pub reviewer: usize,
}

impl Turn {
    /// Its line on the page, for one of `of` Reviewers.
    #[must_use]
    pub fn line(self, of: usize) -> String {
        if of < 2 {
            return format!("{ROUND}{}", self.round);
        }
        format!(
            "{ROUND}{}{BY_REVIEWER}{} of {of}",
            self.round, self.reviewer
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let said = line.strip_prefix(ROUND)?;
        let (round, reviewer) = match said.split_once(BY_REVIEWER) {
            Some((round, rest)) => (round, rest.split_whitespace().next()?.parse().ok()?),
            None => (said, 1),
        };
        Some(Self {
            round: round.trim().parse().ok()?,
            reviewer,
        })
    }
}

/// What a page says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// Who reviews, as the page names it; empty where it does not.
    pub reviewer: String,
    /// Where the page says none, the one Reviewer of its item gave it, in a round of its own.
    pub turn: Option<Turn>,
    /// `None` while the review gave none.
    pub verdict: Option<Verdict>,
    /// When it was given, as the page writes it; empty where it does not.
    pub decided: String,
    pub findings: Vec<Finding>,
    /// The lines under the findings that cannot be read as one.
    pub unread: Vec<String>,
}

impl Page {
    /// Its turn, for the review `number`.
    #[must_use]
    pub fn turn_of(&self, number: u32) -> Turn {
        self.turn.unwrap_or(Turn {
            round: number,
            reviewer: 1,
        })
    }

    /// The findings nobody settled yet.
    pub fn open(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| !f.settled)
    }
}

/// A finding in the form Nightshift writes.
fn finding(line: &str) -> Option<Finding> {
    let c = FINDING.captures(line)?;
    Some(Finding {
        number: c[2].parse().ok()?,
        serious: &c[3] == SERIOUS,
        what: c[4].to_owned(),
        settled: &c[1] == "x",
    })
}

/// A finding in another form, with the number it gives itself, 0 for none. One that names no weight
/// is serious until somebody says otherwise.
fn written(line: &str) -> Option<Finding> {
    let c = WRITTEN.captures(line)?;
    let text = |n: usize| c.get(n).map_or("", |m| m.as_str());
    let number = [text(3), text(1)]
        .iter()
        .find_map(|n| n.parse().ok())
        .unwrap_or(0);
    let rest = text(4).trim();
    let (serious, what) = match WEIGHT.captures(rest) {
        Some(w) => (
            !SMALL.contains(&w[1].to_ascii_lowercase().as_str()),
            w[2].trim().to_owned(),
        ),
        None => (true, rest.to_owned()),
    };
    (!what.is_empty()).then(|| Finding {
        number,
        serious,
        what,
        settled: text(2).eq_ignore_ascii_case("x"),
    })
}

/// What one line of a page is.
enum Line {
    Finding(Finding),
    /// It says nothing about a finding.
    Other,
    Unread,
}

/// Give each finding without a number, or with one that is taken, the next free one.
fn number_findings(out: &mut [(&str, Line)]) {
    let mut taken: Vec<u32> = out
        .iter()
        .filter(|(line, _)| finding(line).is_some())
        .filter_map(|(_, kind)| match kind {
            Line::Finding(f) => Some(f.number),
            _ => None,
        })
        .collect();
    for (line, kind) in out {
        let Line::Finding(found) = kind else { continue };
        if finding(line).is_some() {
            continue;
        }
        if found.number == 0 || taken.contains(&found.number) {
            found.number = taken.iter().max().map_or(1, |last| last + 1);
        }
        taken.push(found.number);
    }
}

/// Each line of `text` with what it is. Findings without a number, or with one that is taken, get
/// the next free one.
fn lines(text: &str) -> Vec<(&str, Line)> {
    let mut within = false;
    // Whether the line before belongs to a finding, which indented lines go on.
    let mut after = false;
    let mut out: Vec<(&str, Line)> = Vec::new();
    for line in text.lines() {
        let heading = line.starts_with("# ") || line.starts_with("## ");
        if heading {
            within = line.trim_end() == FINDINGS;
        }
        after &= !heading;
        let boxed = line.starts_with("- [");
        let silent = heading
            || line.trim().is_empty()
            || !within && !boxed
            || NOTHING.is_match(line)
            || after && line.starts_with([' ', '\t']);
        let kind = if let Some(found) = finding(line) {
            Line::Finding(found)
        } else if silent {
            Line::Other
        } else {
            written(line).map_or(Line::Unread, Line::Finding)
        };
        after = matches!(kind, Line::Finding(_)) || after && matches!(kind, Line::Other);
        out.push((line, kind));
    }
    number_findings(&mut out);
    out
}

/// The page with every finding written in the one form the other changes work on.
fn tidy(text: &str) -> String {
    lines(text)
        .into_iter()
        .fold(String::new(), |mut out, (line, kind)| {
            match kind {
                Line::Finding(found) if finding(line).is_none() => out.push_str(&found.line()),
                _ => out.push_str(line),
            }
            out.push('\n');
            out
        })
}

/// The verdict a line gives, and when.
fn verdict(line: &str) -> Option<(Verdict, &str)> {
    let said = line.strip_prefix(VERDICT)?;
    [Verdict::Approved, Verdict::ChangesRequested]
        .into_iter()
        .find_map(|v| {
            let rest = said.strip_prefix(v.words())?;
            if rest.trim().is_empty() {
                return Some((v, ""));
            }
            Some((v, rest.strip_prefix(" \u{b7} ")?.trim()))
        })
}

#[must_use]
pub fn parse(text: &str) -> Page {
    let (verdict, decided) = text.lines().find_map(verdict).unzip();
    let mut page = Page {
        reviewer: text
            .lines()
            .find_map(|line| line.strip_prefix(REVIEWER))
            .map_or_default(|who| who.trim().to_owned()),
        turn: text.lines().find_map(Turn::parse),
        verdict,
        decided: decided.map_or_default(str::to_owned),
        ..Page::default()
    };
    for (line, kind) in lines(text) {
        match kind {
            Line::Finding(found) => page.findings.push(found),
            Line::Unread => page.unread.push(line.trim().to_owned()),
            Line::Other => {}
        }
    }
    page
}

fn joined(lines: &[String]) -> String {
    lines.iter().fold(String::new(), |out, l| out + l + "\n")
}

/// The page with one more finding, and its number. A page that approved the work asks for changes
/// now.
#[must_use]
pub fn add(text: &str, serious: bool, what: &str) -> (String, u32) {
    let (text, page) = (&*tidy(text), parse(text));
    let number = page.findings.iter().map(|f| f.number).max().unwrap_or(0) + 1;
    let line = Finding {
        number,
        serious,
        what: one_line(what),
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
    let mut lines: Vec<String> = tidy(text).lines().map(str::to_owned).collect();
    let (at, mut found) = lines
        .iter()
        .enumerate()
        .filter_map(|(n, l)| Some((n, finding(l)?)))
        .find(|(_, f)| f.number == number && !f.settled)?;
    found.settled = true;
    found.what = format!("{} · {}", found.what, one_line(why));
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
        assert_eq!(parse(&text).turn_of(4).round, 4);
        let turn = Turn {
            round: 2,
            reviewer: 3,
        };
        let one_of_three = format!("{text}\n{}\n", turn.line(3));
        assert_eq!(parse(&one_of_three).turn, Some(turn));
        let alone = format!("{text}\n{}\n", turn.line(1));
        assert_eq!(
            parse(&alone).turn_of(9),
            Turn {
                round: 2,
                reviewer: 1
            }
        );
        assert!(text.contains("- Reads: the work of b, commit abc\n- Verdict: changes requested · 2026-12-20 05:00\n\n## Findings\n\n- [ ] 1. serious · It loses the file\n- [ ] 2. minor · A name\n"), "{text}");
        assert!(text.contains("\nIn my own words.\n"), "{text}");
        let page = parse(&text);
        assert_eq!(page.verdict, Some(Verdict::ChangesRequested));
        assert_eq!(page.open().count(), 2);

        let text = settle(&text, 1, "set aside: it is meant so").expect("finding 1");
        assert!(settle(&text, 1, "again").is_none());
        let text = settle(
            &text,
            2,
            &Settled::SetAside("it · is meant".to_owned()).words(),
        )
        .expect("finding 2");
        let page = parse(&text);
        assert_eq!(
            (page.reviewer.as_str(), page.decided.as_str()),
            ("codex", "2026-12-20 05:00")
        );
        assert_eq!(
            page.findings[0].outcome(),
            ("It loses the file · set aside: it is meant so", None),
            "words somebody wrote by hand stay in the finding"
        );
        assert_eq!(
            page.findings[1].outcome(),
            (
                "A name",
                Some(Settled::SetAside("it · is meant".to_owned()))
            )
        );
        assert_eq!(
            Settled::parse(&Settled::Fixed(3).words()),
            Some(Settled::Fixed(3))
        );
        assert_eq!(page.open().count(), 0);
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

    #[test]
    fn a_finding_in_another_form_is_read_and_what_is_none_is_never_silence() {
        let text = format!(
            "{PAGE}\n- [ ] 1. serious - it loses data\n  in `save`, on a full disk\n- **Blocker:** deletes the file\n* [x] nit: a name\n2) no check for an empty list\n"
        );
        let page = parse(&text);
        assert_eq!(page.unread, Vec::<String>::new());
        let read: Vec<(u32, bool, bool, &str)> = page
            .findings
            .iter()
            .map(|f| (f.number, f.serious, f.settled, f.what.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (1, true, false, "it loses data"),
                (2, true, false, "deletes the file"),
                (3, false, true, "a name"),
                (4, true, false, "no check for an empty list"),
            ]
        );
        let text = settle(&text, 2, "fixed").expect("the second one");
        assert!(
            text.contains("- [x] 2. serious · deletes the file · fixed\n"),
            "{text}"
        );
        assert_eq!(parse(&text).open().count(), 2);

        let prose = format!("{PAGE}\nThe save path deletes the file.\n\n## Notes\n\n- Nice.\n");
        let page = parse(&prose);
        assert_eq!(page.unread, ["The save path deletes the file."]);
        assert_eq!(page.findings, []);
        for nothing in ["None.", "- No findings", "Nothing found"] {
            let page = parse(&format!("{PAGE}\n{nothing}\n"));
            assert_eq!(page.unread.len() + page.findings.len(), 0, "{nothing}");
        }
    }

    #[test]
    fn an_approval_with_a_condition_is_no_approval() {
        let text = PAGE.replace(
            "\n## Findings",
            "- Verdict: approved once the tests pass\n\n## Findings",
        );
        assert_eq!(parse(&text).verdict, None);
    }
}
