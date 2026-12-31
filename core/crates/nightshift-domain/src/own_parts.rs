//! The two parts of a list that Nightshift works by and that are not its contract's words: the gates,
//! kept in a file of their own, and who works it, kept in its rules. In the list read as one text they
//! stand under `## Shift` and `## Gates`, between the contract and the items. The contract is only the
//! person's text: a line of it that would read as one of those parts carries a mark in the one text,
//! which its file never has.

use std::fmt::Write as _;

use crate::plan_edit::{section_text, GATES, ITEMS, NO_GATES};
use crate::plan_records::PLAN_FIELD;
use crate::shift_choices::{self, EARLIER_HEADING, HEADING};
use crate::team::EARLIER_BUILDERS;
use crate::worker_seats::Role;
use crate::{line_ends, nav, team};

/// The file with the gates, beside the contract.
pub const GATES_FILE: &str = "gates.md";
/// The block of a plan's or a shift's own rules that says who works it, each line by its name.
pub const TEAM_RULE: &str = "team";

/// What a line of the contract carries in the one text when it would read as Nightshift's own.
const MARK: &str = " <!-- contract -->";
/// What a heading of the gates' file carries in the one text, where a heading would end the gates.
const IN_GATES: &str = " <!-- gates -->";
/// The title of the gates' file.
const GATES_TITLE: &str = "# Gates";

/// The gates, and who works the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnParts {
    /// Each line's name and its words.
    pub team: Vec<(String, String)>,
    /// The gates as they are written; empty for none.
    pub gates: String,
}

/// The name of the second-level heading `line` is, however far its words stand from the sign.
fn heading(line: &str) -> Option<&str> {
    let name = line.strip_prefix("##")?;
    (!name.starts_with('#')).then(|| name.trim())
}

/// Whether Nightshift reads what stands under the heading `name`.
#[must_use]
pub fn is_own(name: &str) -> bool {
    [ITEMS, GATES, HEADING, EARLIER_HEADING]
        .iter()
        .any(|own| name.trim().eq_ignore_ascii_case(own))
}

/// The heading `name` of the contract as the one text has it.
#[must_use]
pub fn marked(name: &str) -> String {
    if is_own(name) {
        format!("{}{MARK}", name.trim())
    } else {
        name.trim().to_owned()
    }
}

/// `line` or `name` without the mark of the contract.
#[must_use]
pub fn unmarked(line: &str) -> &str {
    line.trim_end().strip_suffix(MARK).unwrap_or(line)
}

/// Whether `line` is the contract's own words, whatever it reads as.
pub(crate) fn is_words(line: &str) -> bool {
    line.trim_end().ends_with(MARK)
}

/// The lines of `text` with `change` made on each, its last line ended as it was.
fn each_line(text: &str, change: impl Fn(&str) -> String) -> String {
    text.split('\n').map(change).collect::<Vec<_>>().join("\n")
}

/// The words of the contract as the one text has them.
#[must_use]
pub fn guarded(words: &str) -> String {
    each_line(words, |line| {
        let is_read = heading(line).is_some_and(is_own) || PLAN_FIELD.is_match(line);
        if is_read && !is_words(line) {
            format!("{}{MARK}", line.trim_end())
        } else {
            line.to_owned()
        }
    })
}

/// The words of the contract as its file has them.
#[must_use]
pub fn unguarded(text: &str) -> String {
    each_line(text, |line| unmarked(line).to_owned())
}

/// The name a line about who works goes by, when `line` is one, and its words.
fn team_line(line: &str) -> Option<(&'static str, String)> {
    if is_words(line) {
        return None;
    }
    if let Some(found) = PLAN_FIELD.captures(line) {
        let role = Role::named(&found[1])?;
        return Some((role.label(), found[2].trim().to_owned()));
    }
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let names = team::LINES.iter().chain(&shift_choices::LINES);
    names
        .chain(&[EARLIER_BUILDERS])
        .find_map(|name| Some((*name, shift_choices::said(line, name)?.to_owned())))
        .map(|(name, words)| {
            let is_earlier = name == EARLIER_BUILDERS;
            (if is_earlier { team::BUILDERS } else { name }, words)
        })
}

/// Which part of the one text a line above the items stands in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Contract,
    Team,
    Gates,
}

impl Part {
    /// The part the section `name` opens.
    fn under(name: &str) -> Self {
        let is = |heading: &str| name.eq_ignore_ascii_case(heading);
        if is(GATES) {
            Self::Gates
        } else if is(HEADING) || is(EARLIER_HEADING) {
            Self::Team
        } else {
            Self::Contract
        }
    }
}

/// The one text above the items while it is taken apart, line by line.
#[derive(Default)]
struct Apart<'a> {
    own: OwnParts,
    words: Vec<String>,
    /// The lines of each section of gates.
    gates: Vec<Vec<&'a str>>,
    /// The heading of the section about the shift, until words follow it.
    waits: Option<&'a str>,
}

impl<'a> Apart<'a> {
    /// Takes what `line` says of who works; `false` when it says nothing of it.
    fn take_team(&mut self, line: &str) -> bool {
        let Some((name, said)) = team_line(line) else {
            return false;
        };
        if said.is_empty() {
            return true;
        }
        match self.own.team.iter_mut().find(|(n, _)| n == name) {
            // Of two lines about a role the last one counts, and of two others the first.
            Some(there) if PLAN_FIELD.is_match(line) => there.1 = said,
            Some(_) => {}
            None => self.own.team.push((name.to_owned(), said)),
        }
        true
    }

    /// Opens the section `part` with its heading `line`.
    fn open(&mut self, part: Part, line: &'a str) {
        self.waits = (part == Part::Team).then_some(line);
        match part {
            Part::Gates => self.gates.push(Vec::new()),
            Part::Team => {}
            Part::Contract => self.words.push(line.to_owned()),
        }
    }

    /// Takes `line`, which stands in `part`.
    fn take(&mut self, part: Part, line: &'a str) {
        match part {
            Part::Gates => {
                if let Some(block) = self.gates.last_mut() {
                    block.push(line);
                }
            }
            Part::Team => self.take_of_shift(line),
            Part::Contract => {
                // A list written earlier can name the roles of every item in any section.
                if PLAN_FIELD.is_match(line) {
                    self.take_team(line);
                }
                self.words.push(line.to_owned());
            }
        }
    }

    /// Takes `line` of the section about the shift: what says nothing of who works stays with the
    /// contract, under that section's heading.
    fn take_of_shift(&mut self, line: &str) {
        if self.take_team(line) || (self.waits.is_some() && line.trim().is_empty()) {
            return;
        }
        if let Some(heading) = self.waits.take() {
            self.words.extend([heading.to_owned(), String::new()]);
        }
        self.words.push(line.to_owned());
    }

    fn done(mut self) -> (String, OwnParts) {
        let mut gates: Vec<String> = self
            .gates
            .iter()
            .map(|block| gates_read(&block.join("\n")))
            .collect();
        if gates.iter().any(|block| !says_none(block)) {
            gates.retain(|block| !says_none(block));
        }
        self.own.gates = gates.join("\n\n");
        let words = unguarded(self.words.join("\n").trim_end());
        (words + "\n", self.own)
    }
}

/// What stands above the items in the one text, taken apart: the contract as its file has it, the
/// gates, and who works the list. A line under `## Shift` that says nothing of who works stays with the
/// contract, under that heading.
#[must_use]
pub fn taken_apart(above: &str) -> (String, OwnParts) {
    let mut apart = Apart::default();
    let mut part = Part::Contract;
    for line in above.lines() {
        if let Some(name) = heading(line).filter(|_| !is_words(line)) {
            part = Part::under(name);
            apart.open(part, line);
        } else {
            apart.take(part, line);
        }
    }
    apart.done()
}

/// Whether the gates `block` name nothing, whatever comments stand in it.
fn says_none(block: &str) -> bool {
    let said = crate::gates::uncommented(block);
    said.trim().is_empty() || said.trim() == NO_GATES
}

/// The gates `text` says, from their file or the one text; empty when it says that there are none.
#[must_use]
pub fn gates_read(text: &str) -> String {
    let text = nav::without(line_ends::without_mark(text)).replace("\r\n", "\n");
    let text = text.trim_start_matches('\n');
    let text = text
        .strip_prefix(GATES_TITLE)
        .filter(|rest| rest.is_empty() || rest.starts_with('\n'))
        .unwrap_or(text);
    let said = each_line(text.trim_matches('\n').trim_end(), |line| {
        line.strip_suffix(IN_GATES)
            .and_then(|l| l.strip_prefix('#'))
            .unwrap_or(line)
            .to_owned()
    });
    if says_none(&said) {
        String::new()
    } else {
        said
    }
}

/// The text of the gates' file for `gates`.
#[must_use]
pub fn gates_file(gates: &str) -> String {
    let says = if gates.trim().is_empty() {
        NO_GATES
    } else {
        gates
    };
    format!("{GATES_TITLE}\n\n{says}\n")
}

/// What stands above the items in the one text: the contract `words`, then who works and the gates,
/// each only when there is something to say.
#[must_use]
pub fn put_together(words: &str, own: &OwnParts) -> String {
    let mut out = guarded(words).trim_end().to_owned();
    out.push('\n');
    if !own.team.is_empty() {
        put!(out, "\n## {HEADING}\n\n");
        // The rules keep no order of their lines, so they are always written in this one.
        let mut team: Vec<_> = own.team.iter().collect();
        team.sort_by_key(|(name, _)| {
            let mut names = team::LINES.iter().chain(&shift_choices::LINES);
            (
                names.position(|known| known == name).unwrap_or(usize::MAX),
                name,
            )
        });
        for (name, words) in team {
            put!(out, "- {name}: {words}\n");
        }
    }
    if !says_none(&own.gates) {
        put!(out, "\n## {GATES}\n\n{}\n", gates_written(&own.gates));
    }
    out
}

/// `gates` as they stand under `## Gates` in the one text.
#[must_use]
pub fn gates_written(gates: &str) -> String {
    if says_none(gates) {
        return NO_GATES.to_owned();
    }
    each_line(gates.trim(), |line| {
        if line.starts_with("## ") {
            format!("#{line}{IN_GATES}")
        } else {
            line.to_owned()
        }
    })
}

/// The gates of the list `text`, as a person wrote them; empty for none.
#[must_use]
pub fn gates_of(text: &str) -> String {
    gates_read(&section_text(text, GATES).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::Team;

    const WORDS: &str = "# Punch List — Night\n\nRules.\n\n## Gates\n\nThe harbour has two.\n\n## Shift\n\n- Main: the pier\n\n## Items\n\nOf value.\n\n- Review: none of it.\n";

    #[test]
    fn a_heading_of_the_contract_is_only_text() {
        let own = OwnParts {
            team: vec![
                ("Main".into(), "claude".into()),
                ("Review".into(), "codex".into()),
            ],
            gates: "- `make`\n\n## Later\n\n- `make all`".into(),
        };
        let text = put_together(WORDS, &own) + "\n## Items\n\n- [ ] **One** <!-- id: ab12 -->\n";
        assert_eq!(
            crate::morning_read::gate_commands(&text),
            ["make", "make all"]
        );
        assert_eq!(
            Team::of(&text).main.map(|s| s.host).as_deref(),
            Some("claude")
        );
        assert_eq!(crate::punch::items(&text).len(), 1);
        assert_eq!(crate::plan_records::contract_lines(&text)[1], "codex");
        let above = text.split("\n## Items\n\n- [ ]").next().unwrap();
        assert_eq!(taken_apart(above), (WORDS.to_owned(), own));
    }

    #[test]
    fn words_under_shift_that_name_nobody_stay_with_the_contract() {
        let above = "# A\n\n## Shift\n\n- Helpers: at most 2 at once\n- Give each one full context.\n\n## Gates\n\n_None configured._\n";
        let (words, own) = taken_apart(above);
        assert_eq!(words, "# A\n\n## Shift\n\n- Give each one full context.\n");
        assert_eq!(
            own.team,
            [("Builders".to_owned(), "at most 2 at once".to_owned())]
        );
        assert_eq!(own.gates, "");
    }
}
