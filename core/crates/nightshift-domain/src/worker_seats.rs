//! Who does an item's work: its `Builder`, `Review` and `Fallback` lines. A seat is a host with an
//! optional model and effort (`cursor model grok effort xhigh`), and `claude/work` is an agent on one of
//! its connections; a review may be `none`; a
//! fallback is one or more seats joined by `;` or the word `then`. A line can also name the
//! character and the skills its agent works with, as [`Assignment`] reads them.

use std::ops::Range;

use crate::agent_identity::Seat;
use crate::assignment::{Assignment, Unreadable};
use crate::written_list;

/// Who a line names after its colon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// The word `none`.
    Nobody,
    Agent(Seat),
}

impl Who {
    /// The agent it names.
    #[must_use]
    pub fn seat(self) -> Option<Seat> {
        match self {
            Self::Nobody => None,
            Self::Agent(seat) => Some(seat),
        }
    }
}

/// Read the seat a line names. `known` says whether a host is one this plugin knows, `name_ok`
/// whether a model or effort is a name a host accepts. `None` for a line that cannot be read, or
/// that leaves the agent to a wider one.
pub fn parse(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<Who> {
    if spec.trim() == "none" {
        return Some(Who::Nobody);
    }
    let said = Assignment::read(spec, known, name_ok).ok()?;
    said.seat.map(Who::Agent)
}

/// The words its line holds after the colon.
#[must_use]
pub fn render(who: &Who) -> String {
    match who {
        Who::Nobody => "none".to_owned(),
        Who::Agent(seat) => seat.text(),
    }
}

/// A Builder's line in its written form; `none` is not one.
pub fn canon_builder(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let said = Assignment::read(spec, known, name_ok).ok()?;
    Some(said.to_string())
}

/// A review line in its written form, `none` included.
pub fn canon_review(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if spec.trim() == NOBODY {
        return Some(render(&Who::Nobody));
    }
    canon_list(reviewers(spec, known, name_ok))
}

/// A list in its written form: its entries joined by `; `; `None` with one that cannot be read.
fn canon_list(entries: Vec<Result<Assignment, Unreadable>>) -> Option<String> {
    let entries = entries
        .into_iter()
        .map(|said| said.ok().map(|a| a.to_string()))
        .collect::<Option<Vec<String>>>()?;
    (!entries.is_empty()).then(|| entries.join("; "))
}

/// Where the entries of a review line's words are, one for each Reviewer. `none` is one entry.
pub(crate) fn review_entries(spec: &str) -> Vec<Range<usize>> {
    written_list::entries(spec, &[';'], &[])
}

/// The Reviewers of a review line, in order, each read on its own; nobody for `none`.
pub fn reviewers(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Vec<Result<Assignment, Unreadable>> {
    if spec.trim() == NOBODY {
        return Vec::new();
    }
    review_entries(spec)
        .into_iter()
        .map(|at| Assignment::read(&spec[at], known, name_ok))
        .collect()
}

/// The entries of a fallback line, in order, each read on its own. An entry names its agent: it
/// takes over from one that is gone, so there is no other to leave the choice to.
pub fn fallbacks(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Vec<Result<Assignment, Unreadable>> {
    fallback_entries(spec)
        .into_iter()
        .map(|at| fallback(&spec[at], known, name_ok))
        .collect()
}

/// Where the entries of a fallback line's words are.
pub(crate) fn fallback_entries(spec: &str) -> Vec<Range<usize>> {
    written_list::entries(spec, &[';'], &[" then "])
}

/// One entry of a fallback line.
pub(crate) fn fallback(
    entry: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Result<Assignment, Unreadable> {
    let said = Assignment::read(entry, known, name_ok)?;
    if said.seat.is_none() {
        return Err(Unreadable::WithoutAgent(entry.to_owned()));
    }
    Ok(said)
}

/// A fallback list in its written form: its entries joined by `; `.
pub fn canon_fallback(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    canon_list(fallbacks(spec, known, name_ok))
}

/// What a review line says when nobody reviews.
pub const NOBODY: &str = "none";

/// The word an earlier plan's line gives an item's Builder.
pub const EARLIER_BUILDER: &str = "Worker";

/// The words of the roles' lines, one for each of [`Role::ALL`], empty where there is no line.
pub type Specs = [String; Role::ALL.len()];

/// Which of an item's lines a seat line is: who works on it, or how those who do agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Builder,
    Review,
    Fallback,
    /// How several Reviewers agree.
    Reviewing,
    /// The most rounds of review.
    ReviewRounds,
    /// What a Reviewer past the soft limit of rounds is told.
    ReviewMessage,
}

impl Role {
    /// Every seat line, in the order the lines of an item are read in.
    pub const ALL: [Self; 6] = [
        Self::Builder,
        Self::Review,
        Self::Fallback,
        Self::Reviewing,
        Self::ReviewRounds,
        Self::ReviewMessage,
    ];

    /// The word its line opens with, on an item and in the contract.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Builder => "Builder",
            Self::Review => "Review",
            Self::Fallback => "Fallback",
            Self::Reviewing => "Reviewing",
            Self::ReviewRounds => "Review rounds",
            Self::ReviewMessage => "Review message",
        }
    }

    /// Every word a role's line opens with, as one choice of a pattern.
    #[must_use]
    pub fn any_label() -> String {
        let labels = Self::ALL.map(Self::label);
        [&[EARLIER_BUILDER], &labels[..]].concat().join("|")
    }

    /// The word the `agents` report names the line by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Builder => "builder",
            Self::Review => "review",
            Self::Fallback => "fallback",
            Self::Reviewing => "reviewing",
            Self::ReviewRounds => "review-rounds",
            Self::ReviewMessage => "review-message",
        }
    }

    /// Whether the line names agents.
    #[must_use]
    pub fn names_agents(self) -> bool {
        matches!(self, Self::Builder | Self::Review | Self::Fallback)
    }

    /// The line as an item carries it.
    #[must_use]
    pub fn line(self, spec: &str) -> String {
        format!("  - {}: {spec}", self.label())
    }

    /// The role and the spec of an item line, when it is a seat line. A plan written earlier names
    /// its Builder in a `Worker:` line.
    fn of(line: &str) -> Option<(Self, &str)> {
        let rest = line.trim_start().strip_prefix("- ")?;
        let (label, spec) = rest.split_once(':')?;
        Some((Self::named(label)?, spec.trim_start()))
    }

    /// The role whose line opens with `label`, an earlier plan's word for it included.
    #[must_use]
    pub fn named(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| r.label() == label || (*r == Self::Builder && label == EARLIER_BUILDER))
    }
}

fn is_box(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 5
        && line.starts_with("- [")
        && matches!(b[3], b' ' | b'x' | b'X' | b'-')
        && b[4] == b']'
}

/// The item's box line and the last line under it: the lines up to the next box, heading or
/// unindented line.
#[must_use]
pub fn span(lines: &[&str], id: &str) -> Option<(usize, usize)> {
    let text = |i: usize| lines[i].strip_suffix('\r').unwrap_or(lines[i]);
    let start = (0..lines.len()).find(|&i| is_box(text(i)) && crate::plan::carries(text(i), id))?;
    let end = (start + 1..lines.len())
        .find(|&i| {
            let t = text(i);
            is_box(t)
                || t.starts_with("## ")
                || (!t.is_empty() && !t.starts_with(char::is_whitespace))
        })
        .map_or(lines.len() - 1, |i| i - 1);
    Some((start, end))
}

/// The item's seat lines, each role's spec, empty when it has none; `None` when no item carries
/// `id`.
#[must_use]
pub fn read(text: &str, id: &str) -> Option<Specs> {
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = span(&lines, id)?;
    let mut specs: Specs = Default::default();
    for line in &lines[start + 1..=end] {
        let line = crate::line_ends::bare(line);
        if let Some((role, spec)) = Role::of(line) {
            spec.clone_into(&mut specs[role as usize]);
        }
    }
    Some(specs)
}

/// The report of an item's seat lines; those that name no agents only where a line says them.
#[must_use]
pub fn report(specs: &Specs) -> String {
    let mut out = String::new();
    let is_told = |r: &Role| r.names_agents() || !specs[*r as usize].is_empty();
    for r in Role::ALL.into_iter().filter(is_told) {
        out.push_str(r.word());
        out.push(' ');
        out.push_str(&specs[r as usize]);
        out.push('\n');
    }
    out
}

/// The list with the item's seat lines set: for each role in `set`, its line replaced by the
/// given one, added under the box when the item had none, or removed for `None`. `None` when no
/// item carries `id`.
#[must_use]
pub fn rewrite(text: &str, id: &str, set: &[(Role, Option<String>)]) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bare: Vec<&str> = lines.iter().map(|l| l.trim_end_matches('\n')).collect();
    let (start, end) = span(&bare, id)?;
    let has = |role: Role| {
        bare[start + 1..=end]
            .iter()
            .any(|l| Role::of(crate::line_ends::bare(l)).is_some_and(|(r, _)| r == role))
    };
    let mut out = String::new();
    // A new line stands in as the item's others do, and ends as the item's own does.
    let lead = bare[start + 1..=end]
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| &l[..l.len() - l.trim_start().len()]);
    for (i, raw) in lines.iter().enumerate() {
        if i == start {
            push_line(&mut out, raw);
            add_missing(&mut out, set, has, lead, end_of(raw));
            continue;
        }
        write_seat(&mut out, raw, bare[i], i, start, end, set);
    }
    Some(out)
}

/// How the line `raw` ends.
fn end_of(raw: &str) -> &'static str {
    if raw.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Seat lines the item had none of, added under its box in role order.
fn add_missing(
    out: &mut String,
    set: &[(Role, Option<String>)],
    has: impl Fn(Role) -> bool,
    lead: Option<&str>,
    ending: &str,
) {
    for role in Role::ALL.into_iter().filter(|role| !has(*role)) {
        if let Some(Some(line)) = wanted(set, role) {
            match lead {
                Some(lead) => {
                    out.push_str(lead);
                    out.push_str(line.trim_start());
                }
                None => out.push_str(line),
            }
            out.push_str(ending);
        }
    }
}

/// One later line: a seat line of the item replaced or taken out when `set` names it.
fn write_seat(
    out: &mut String,
    raw: &str,
    bare: &str,
    i: usize,
    start: usize,
    end: usize,
    set: &[(Role, Option<String>)],
) {
    let t = crate::line_ends::bare(bare);
    let next = (i > start && i <= end)
        .then(|| Role::of(t))
        .flatten()
        .and_then(|(role, _)| wanted(set, role));
    match next {
        Some(Some(line)) => {
            out.push_str(&t[..t.len() - t.trim_start().len()]);
            out.push_str(line.trim_start());
            out.push_str(end_of(raw));
        }
        Some(None) => {}
        None => push_line(out, raw),
    }
}

/// The line `set` gives `role`: `Some(None)` to remove it, `None` when `set` leaves it alone.
fn wanted(set: &[(Role, Option<String>)], role: Role) -> Option<&Option<String>> {
    set.iter().find(|(r, _)| *r == role).map(|(_, l)| l)
}

/// Writes `raw`, ending it with a line feed when it has none.
fn push_line(out: &mut String, raw: &str) {
    out.push_str(raw);
    if !raw.ends_with('\n') {
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(h: &str) -> bool {
        matches!(h, "claude" | "codex" | "cursor")
    }

    fn name_ok(n: &str) -> bool {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }

    #[test]
    fn seats_read_and_write_as_the_items_carry_them() {
        assert_eq!(
            canon_builder("  cursor model grok effort xhigh ", &known, &name_ok).as_deref(),
            Some("cursor model grok effort xhigh")
        );
        assert_eq!(canon_builder("none", &known, &name_ok), None);
        assert_eq!(
            canon_review("none", &known, &name_ok).as_deref(),
            Some("none")
        );
        assert_eq!(
            canon_builder("claude effort high", &known, &name_ok),
            None,
            "an effort needs a model"
        );
        assert_eq!(canon_builder("vim", &known, &name_ok), None);
        assert_eq!(
            canon_fallback("cursor model a then claude; ; codex", &known, &name_ok).as_deref(),
            Some("cursor model a; claude; codex")
        );
        assert_eq!(canon_fallback(" ; ", &known, &name_ok), None);
    }

    #[test]
    fn a_character_stays_on_its_line_and_its_seat_is_read_apart() {
        let line = r#"claude model opus as "Ada; then" (k3x9) without personal/pdf"#;
        let canon = [canon_builder, canon_review, canon_fallback]
            .map(|canon| canon(&format!("  {line} "), &known, &name_ok));
        assert_eq!(canon, [(); 3].map(|()| Some(line.to_owned())));
        assert_eq!(
            parse(line, &known, &name_ok).map(|s| render(&s)).as_deref(),
            Some("claude model opus")
        );
        assert_eq!(
            canon_fallback(&format!("{line} then codex"), &known, &name_ok),
            Some(format!("{line}; codex"))
        );
        assert_eq!(
            canon_fallback("codex; as no character", &known, &name_ok),
            None,
            "a fallback names its agent"
        );
        assert_eq!(canon_review("none as no character", &known, &name_ok), None);
    }

    #[test]
    fn an_items_lines_are_replaced_added_and_removed_in_place() {
        let list = "## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Done when: x\n- [ ] **2. Two.** <!-- id: bb22 -->\n";
        let next = rewrite(
            list,
            "aa11",
            &[
                (Role::Builder, None),
                (Role::Review, Some(Role::Review.line("none"))),
            ],
        )
        .expect("the item is found");
        assert_eq!(next, "## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: none\n  - Done when: x\n- [ ] **2. Two.** <!-- id: bb22 -->\n");
        assert_eq!(
            report(&read(&next, "aa11").expect("found")),
            "builder \nreview none\nfallback \n"
        );
        assert!(rewrite(list, "zz99", &[]).is_none());
    }
}
