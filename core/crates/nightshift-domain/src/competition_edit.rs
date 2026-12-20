//! Changes to the competition an item asks for. Each writes the line it is about, in the words
//! around what changes: notes, other entries and lines nobody can read stay as they are. A change
//! that cannot be made without touching another line is refused, in words that say so.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::competition::{
    beside, block, in_body, indent, is_coordinator, is_person, judge_entries, judge_of, number_in,
    value_of, Block, Candidates, Judge, Pace, CANDIDATES, JUDGE, OWN_BUILDER, SEAT,
};
use crate::judging::{Strategy, JUDGING};
use crate::written_list::{within, List};

/// What joins the Judges to the person who has the final say.
const AFTER: &str = " after ";
const PERSON: &str = "person";
const COORDINATOR: &str = "coordinator";
/// How far a line stands in from the one it belongs to.
pub(crate) const INDENT: &str = "  ";

static IN_GROUPS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:in\s+)?(?:groups? of\s+[0-9]+|[0-9]+\s+at a time)").expect("compiles")
});
static IN_TURN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)one after (?:the other|another)|one at a time|in turn|sequential(?:ly)?|one after",
    )
    .expect("compiles")
});
static TOGETHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)all at once|all together|together|at the same time|at once").expect("compiles")
});

/// What changes of an item's competition; a part left out stays as it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub count: Option<usize>,
    pub pace: Option<Pace>,
    /// Who builds each candidate, in order, an empty one for the item's own Builder.
    pub seats: Option<Vec<String>>,
    /// Whether the person has the final say.
    pub person: Option<bool>,
    /// Whether the Coordinator is among those who judge.
    pub coordinator: Option<bool>,
    /// The agents that judge, in order.
    pub judges: Option<Vec<String>>,
    pub strategy: Option<Strategy>,
}

impl Change {
    /// The change that leaves `to` as the item's candidates.
    #[must_use]
    pub fn candidates(mut self, to: Candidates) -> Self {
        self.count = Some(to.count);
        self.pace = Some(to.pace);
        self.seats = Some(to.seats);
        self
    }

    /// The change that leaves `to` as the item's judge.
    #[must_use]
    pub fn judge(mut self, to: Judge) -> Self {
        self.person = Some(to.person);
        self.coordinator = Some(to.coordinator);
        self.judges = Some(to.models);
        self
    }
}

/// The lines under an item while they are changed.
struct Body {
    lines: Vec<String>,
}

const NO_COMPETITION: &str = "the item holds no competition; give it a Candidates line";

/// `line` with `value`, the piece of it at `at`, said as `to`.
pub(crate) fn said_as(line: &str, at: Range<usize>, to: &str) -> String {
    let lead = &line[..at.start];
    // A name whose line said nothing ends at its colon.
    let gap = if at.is_empty() && lead.ends_with([':', '*']) && !to.is_empty() {
        " "
    } else {
        ""
    };
    format!("{lead}{gap}{to}{}", &line[at.end..])
}

impl Body {
    fn all(&self) -> Vec<&str> {
        self.lines.iter().map(String::as_str).collect()
    }

    fn block(&self) -> Result<Block, String> {
        block(&self.all()).ok_or_else(|| NO_COMPETITION.to_owned())
    }

    /// Where the words after the name `names` matches stand in the line `at`.
    fn value(&self, names: &Regex, at: usize) -> Range<usize> {
        let line = &self.lines[at];
        let found = value_of(names, line);
        if found.is_empty() {
            let end = line.trim_end().len();
            return end..end;
        }
        within(line, found)
    }

    fn say(&mut self, names: &Regex, at: usize, to: &str) {
        let value = self.value(names, at);
        self.lines[at] = said_as(&self.lines[at], value, to);
    }

    /// The spaces the competition's own lines open with.
    fn lead(&self, block: &Block) -> String {
        let opens = &self.lines[block.opens];
        opens[..indent(opens)].to_owned()
    }

    fn count(&mut self, to: usize) -> Result<(), String> {
        let block = self.block()?;
        let at = self.value(&CANDIDATES, block.opens);
        let value = self.lines[block.opens][at].to_owned();
        let said = number_in(&value);
        if said.as_ref().map_or(0, |(n, _)| *n).max(block.seats.len()) == to {
            return Ok(());
        }
        let next = match said {
            Some((_, at)) => said_as(&value, at, &to.to_string()),
            None if value.is_empty() => to.to_string(),
            None => format!("{to}, {value}"),
        };
        self.say(&CANDIDATES, block.opens, &next);
        // The candidates past the last one go with their lines, unless a line holds something else.
        for n in (to..block.seats.len()).rev() {
            let at = block.seats[n];
            let own = value_of(&SEAT, &self.lines[at]);
            let noted = self.under(&block, at).next().is_some();
            let unread = !own.eq_ignore_ascii_case(OWN_BUILDER)
                && crate::assignment_places::words(own).is_none();
            if noted || unread {
                return Err(format!(
                    "candidate {} has {}; take that out of the plan's file first, or keep the candidate",
                    n + 1,
                    if noted { "notes under its line" } else { "a line that cannot be read" },
                ));
            }
            self.lines.remove(at);
        }
        Ok(())
    }

    /// The lines that belong to the candidate whose line is `seat`.
    fn under<'a>(&'a self, block: &Block, seat: usize) -> impl Iterator<Item = usize> + 'a {
        let depth = indent(&self.lines[seat]);
        (seat + 1..=block.last).take_while(move |at| {
            self.lines[*at].trim().is_empty() || indent(&self.lines[*at]) > depth
        })
    }

    fn pace(&mut self, to: Pace) -> Result<(), String> {
        let now = in_body(&self.all()).ok_or(NO_COMPETITION)?.pace;
        if now == to {
            return Ok(());
        }
        let opens = self.block()?.opens;
        let value = self.lines[opens][self.value(&CANDIDATES, opens)].to_owned();
        let phrase = match now {
            Pace::Groups(_) => &IN_GROUPS,
            Pace::Sequential => &IN_TURN,
            Pace::Together => &TOGETHER,
        };
        let next = match (phrase.find(&value), number_in(&value)) {
            (Some(said), _) => said_as(&value, said.range(), &to.words()),
            (None, Some((_, at))) => {
                let end = at.end;
                format!("{}, {}{}", &value[..end], to.words(), &value[end..])
            }
            (None, None) if value.is_empty() => to.words(),
            (None, None) => format!("{value}, {}", to.words()),
        };
        self.say(&CANDIDATES, opens, &next);
        let reads = in_body(&self.all()).map(|plan| plan.pace);
        if reads == Some(to) {
            return Ok(());
        }
        Err(format!(
            "the Candidates line says more than how many and when, so its pace cannot be changed here: {value:?}. Write it in the plan's file"
        ))
    }

    /// Says who builds the candidate `n`, counted from 1; empty words for the item's own Builder.
    fn seat(&mut self, n: usize, words: &str) -> Result<(), String> {
        let words = if words.trim().is_empty() {
            OWN_BUILDER
        } else {
            words.trim()
        };
        let block = self.block()?;
        if let Some(at) = block.seats.get(n - 1) {
            self.say(&SEAT, *at, words);
            return Ok(());
        }
        if words == OWN_BUILDER {
            return Ok(());
        }
        let (after, lead) = match block.seats.last() {
            Some(last) => {
                let line = &self.lines[*last];
                let end = self.under(&block, *last).last().unwrap_or(*last);
                (end, line[..indent(line)].to_owned())
            }
            None => (block.last, format!("{}{INDENT}", self.lead(&block))),
        };
        let open = std::iter::repeat_n(OWN_BUILDER, n - 1 - block.seats.len());
        let lines: Vec<String> = open
            .chain([words])
            .map(|said| format!("{lead}- {said}"))
            .collect();
        self.lines.splice(after + 1..=after, lines);
        Ok(())
    }

    fn seats(&mut self, to: &[String]) -> Result<(), String> {
        let now = in_body(&self.all()).ok_or(NO_COMPETITION)?.seats;
        for (n, words) in to.iter().enumerate() {
            let had = now.get(n).map_or("", String::as_str);
            let read = |said: &str| crate::assignment_places::words(said);
            let is_same =
                had.trim() == words.trim() || read(had).is_some_and(|h| Some(h) == read(words));
            if !is_same {
                self.seat(n + 1, words)?;
            }
        }
        Ok(())
    }

    /// Changes the words of the `Judge:` line, which is added after the candidates when there is
    /// none.
    fn judge(&mut self, change: impl FnOnce(&mut List)) -> Result<(), String> {
        let block = self.block()?;
        let at = beside(&self.all(), &block, &JUDGE);
        let now = at.map_or_default(|at| self.lines[at][self.value(&JUDGE, at)].to_owned());
        let mut list = List {
            value: now.clone(),
            split: &judge_entries,
            own: &|entry| !is_person(entry) && !is_coordinator(entry),
        };
        change(&mut list);
        let mut next = list.value;
        if next.trim().is_empty() {
            COORDINATOR.clone_into(&mut next);
        }
        if judge_of(&next) == judge_of(&now) {
            return Ok(());
        }
        if let Some(at) = at {
            self.say(&JUDGE, at, &next);
        } else {
            let line = format!("{}- Judge: {next}", self.lead(&block));
            self.lines.insert(block.last + 1, line);
        }
        Ok(())
    }

    fn strategy(&mut self, to: Strategy) -> Result<(), String> {
        let now = in_body(&self.all()).ok_or(NO_COMPETITION)?.judging;
        if now == Ok(to) {
            return Ok(());
        }
        let block = self.block()?;
        if let Some(at) = beside(&self.all(), &block, &JUDGING) {
            self.say(&JUDGING, at, to.words());
            return Ok(());
        }
        let after = beside(&self.all(), &block, &JUDGE).unwrap_or(block.last);
        let line = format!("{}{}", self.lead(&block), to.line());
        self.lines.insert(after + 1, line);
        Ok(())
    }
}

/// Takes the Coordinator in or out of the words of a `Judge:` line.
fn coordinator(list: &mut List, is_in: bool) {
    let mut named = List {
        value: std::mem::take(&mut list.value),
        split: &judge_entries,
        own: &is_coordinator,
    };
    if !is_in {
        named.remove(0);
    } else if named.said().is_empty() {
        let mut others = List {
            value: named.value,
            split: &judge_entries,
            own: &|entry| !is_person(entry),
        };
        others.add(0, COORDINATOR, AFTER);
        list.value = others.value;
        return;
    }
    list.value = named.value;
}

/// Gives the person the final say in the words of a `Judge:` line, or takes it back.
fn person(list: &mut List, is_last: bool) {
    let mut named = List {
        value: std::mem::take(&mut list.value),
        split: &judge_entries,
        own: &is_person,
    };
    if !is_last {
        named.remove(0);
    } else if named.said().is_empty() {
        let others = named.value.trim().to_owned();
        named.value = if others.is_empty() {
            PERSON.to_owned()
        } else {
            format!("{PERSON}{AFTER}{others}")
        };
    }
    list.value = named.value;
}

/// The first competition of an item that has none: after what the item says.
fn opened(body: &mut Body, to: &Change) {
    let all = body.all();
    let lead = all
        .iter()
        .find(|l| !l.trim().is_empty())
        .map_or_else(|| INDENT.to_owned(), |l| l[..indent(l)].to_owned());
    let end = all.iter().rposition(|l| !l.trim().is_empty());
    let pace = to.pace.unwrap_or(Pace::Together);
    let line = format!(
        "{lead}- Candidates: {}, {}",
        to.count.unwrap_or(2),
        pace.words()
    );
    body.lines.insert(end.map_or(0, |n| n + 1), line);
}

/// The Judge line as `to` asks: the person, the Coordinator, and the named Judges.
fn judged(out: &mut Body, to: &Change) -> Result<(), String> {
    if to.person.is_none() && to.coordinator.is_none() && to.judges.is_none() {
        return Ok(());
    }
    out.judge(|list| {
        if let Some(is_last) = to.person {
            person(list, is_last);
        }
        if let Some(is_in) = to.coordinator {
            coordinator(list, is_in);
        }
        if let Some(judges) = &to.judges {
            list.write(judges, AFTER);
        }
    })
}

/// The lines under an item with its competition changed as `to` asks.
///
/// # Errors
/// The item holds none and `to` opens none, or a line cannot be changed without touching another.
pub fn changed(body: &[String], to: &Change) -> Result<Vec<String>, String> {
    let mut out = Body {
        lines: body.to_vec(),
    };
    if to.count.is_some() && out.block().is_err() {
        opened(&mut out, to);
    }
    if let Some(count) = to.count {
        out.count(count)?;
    }
    if in_body(&out.all()).is_none() {
        return Err(NO_COMPETITION.to_owned());
    }
    if let Some(pace) = to.pace {
        out.pace(pace)?;
    }
    if let Some(seats) = &to.seats {
        out.seats(seats)?;
    }
    judged(&mut out, to)?;
    if let Some(strategy) = to.strategy {
        out.strategy(strategy)?;
    }
    Ok(out.lines)
}

/// The lines under an item with who builds the candidate `n`, counted from 1; empty words for the
/// item's own Builder.
///
/// # Errors
/// The item asks for no such candidate.
pub fn with_candidate(body: &[String], n: usize, words: &str) -> Result<Vec<String>, String> {
    let mut out = Body {
        lines: body.to_vec(),
    };
    let count = in_body(&out.all()).ok_or(NO_COMPETITION)?.count;
    if n == 0 || n > count {
        return Err(format!("the item asks for no candidate {n}"));
    }
    out.seat(n, words)?;
    Ok(out.lines)
}

/// The lines under an item with one Judge written: the one at `entry`, counted from 1, or a new one
/// with none; empty words take it out. The Coordinator, who judges while nobody is named, leaves
/// for the first.
///
/// # Errors
/// The item holds no competition, or has no such Judge.
pub fn with_judge(
    body: &[String],
    entry: Option<usize>,
    words: &str,
) -> Result<Vec<String>, String> {
    let mut out = Body {
        lines: body.to_vec(),
    };
    let now = in_body(&out.all()).ok_or(NO_COMPETITION)?.judge;
    if let Some(n) = entry.filter(|n| *n == 0 || *n > now.models.len()) {
        return Err(format!("the item has no Judge {n}"));
    }
    out.judge(|list| match entry {
        Some(n) if words.trim().is_empty() => list.remove(n - 1),
        Some(n) => list.set(n - 1, words),
        None => {
            if now.models.is_empty() {
                coordinator(list, false);
            }
            list.add(now.models.len(), words, AFTER);
        }
    })?;
    Ok(out.lines)
}

/// The lines under an item built once, without the lines of its competition.
///
/// # Errors
/// Notes stand under its candidates, which would go with them.
pub fn without(body: &[String]) -> Result<Vec<String>, String> {
    let mut out = Body {
        lines: body.to_vec(),
    };
    let Ok(block) = out.block() else {
        return Ok(out.lines);
    };
    let is_noted = (block.opens + 1..=block.last)
        .any(|at| !out.lines[at].trim().is_empty() && !block.seats.contains(&at));
    if is_noted {
        return Err("notes stand under the item's Candidates line and would go with it; move them in the plan's file first".to_owned());
    }
    let mut gone: Vec<usize> = (block.opens..=block.last).collect();
    for names in [&*JUDGE, &*JUDGING] {
        gone.extend(beside(&out.all(), &block, names));
    }
    gone.sort_unstable();
    for at in gone.into_iter().rev() {
        out.lines.remove(at);
    }
    Ok(out.lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTED: &str = "  - Make it fast.\n  - Candidates: 3 (the fast way wins), all at once\n    <!-- candidate 2 tries the simple way -->\n    - claude model opus\n      - hint: use the cache\n    - claude, the fast one\n  - Judge: person after claude model opus; claude opus; claude model sonnet\n  - Judging: majority vote\n  - Verify: x";

    fn body(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    /// The lines of `now` that `was` does not have, and how many lines went.
    fn moved(was: &str, now: &[String]) -> (Vec<String>, usize) {
        let was = body(was);
        let fresh = now.iter().filter(|l| !was.contains(l)).cloned().collect();
        (fresh, was.iter().filter(|l| !now.contains(l)).count())
    }

    fn change(of: &Change) -> Vec<String> {
        changed(&body(NOTED), of).expect("changed")
    }

    #[test]
    fn a_hint_under_a_candidate_is_no_candidate_and_one_nobody_can_read_is() {
        let lines = body(NOTED);
        let all: Vec<&str> = lines.iter().map(String::as_str).collect();
        let plan = in_body(&all).expect("a competition");
        assert_eq!(
            plan.seats,
            ["claude model opus", "claude, the fast one", ""]
        );
        assert_eq!(plan.judge.models.len(), 3);
    }

    #[test]
    fn each_change_writes_its_one_line_and_leaves_the_notes() {
        for (asked, line) in [
            (
                Change {
                    pace: Some(Pace::Sequential),
                    ..Change::default()
                },
                "  - Candidates: 3 (the fast way wins), one after the other",
            ),
            (
                Change {
                    count: Some(4),
                    ..Change::default()
                },
                "  - Candidates: 4 (the fast way wins), all at once",
            ),
            (
                Change {
                    person: Some(false),
                    ..Change::default()
                },
                "  - Judge: claude model opus; claude opus; claude model sonnet",
            ),
            (
                Change {
                    strategy: Some(Strategy::Ranked),
                    ..Change::default()
                },
                "  - Judging: ranked voting",
            ),
        ] {
            assert_eq!(moved(NOTED, &change(&asked)), (vec![line.to_owned()], 1));
        }
        // What is asked for already changes nothing.
        let same = Change {
            count: Some(3),
            pace: Some(Pace::Together),
            seats: Some(vec![
                "claude model opus".into(),
                "claude, the fast one".into(),
                String::new(),
            ]),
            person: Some(true),
            coordinator: Some(false),
            judges: Some(vec![
                "claude model opus".into(),
                "claude opus".into(),
                "claude model sonnet".into(),
            ]),
            strategy: Some(Strategy::Majority),
        };
        assert_eq!(change(&same), body(NOTED));
    }

    #[test]
    fn one_candidate_or_judge_changes_and_the_unreadable_one_beside_it_stays() {
        let seat = |n, words| with_candidate(&body(NOTED), n, words).expect("written");
        assert_eq!(
            moved(NOTED, &seat(1, "codex")),
            (vec!["    - codex".to_owned()], 1)
        );
        assert_eq!(
            moved(NOTED, &seat(3, "codex")),
            (vec!["    - codex".to_owned()], 0)
        );
        assert_eq!(seat(3, "codex")[6], "    - codex");
        assert!(with_candidate(&body(NOTED), 4, "codex").is_err());
        let judge = |entry, words| {
            moved(
                NOTED,
                &with_judge(&body(NOTED), entry, words).expect("written"),
            )
            .0
        };
        for (entry, words, line) in [
            (
                Some(1),
                "codex",
                "person after codex; claude opus; claude model sonnet",
            ),
            (Some(3), "", "person after claude model opus; claude opus"),
            (
                None,
                "codex",
                "person after claude model opus; claude opus; claude model sonnet; codex",
            ),
        ] {
            assert_eq!(judge(entry, words), [format!("  - Judge: {line}")]);
        }
    }

    #[test]
    fn a_line_that_holds_more_is_not_changed_and_says_why() {
        let count = |count| {
            changed(
                &body(NOTED),
                &Change {
                    count: Some(count),
                    ..Change::default()
                },
            )
        };
        assert!(count(2).is_ok(), "candidate 3 has no line of its own");
        assert!(count(1).is_err_and(|why| why.contains("candidate 2")));
        assert!(without(&body(NOTED)).is_err_and(|why| why.contains("notes")));
        let odd = body("  - Candidates: 2, one at a time and then in turn");
        let together = Change {
            pace: Some(Pace::Together),
            ..Change::default()
        };
        assert!(changed(&odd, &together).is_err_and(|why| why.contains("in turn")));
    }

    #[test]
    fn who_judges_is_written_in_place_or_after_the_candidates() {
        let plain =
            body("  - Make it fast.\n  - Candidates: 2\n    - codex\n    - claude\n  - Verify: x");
        let asked = Change {
            strategy: Some(Strategy::Ranked),
            ..Change::default()
        }
        .judge(judge_of("claude; codex; claude"));
        let set = changed(&plain, &asked).expect("set");
        assert_eq!(
            set.join("\n"),
            "  - Make it fast.\n  - Candidates: 2\n    - codex\n    - claude\n  - Judge: claude; codex; claude\n  - Judging: ranked voting\n  - Verify: x"
        );
        assert_eq!(
            without(&set).expect("off").join("\n"),
            "  - Make it fast.\n  - Verify: x"
        );
        assert!(changed(&body("  - Verify: x"), &asked).is_err());

        // The Coordinator judges while nobody else does.
        let says = |lines: &[String]| {
            let all: Vec<&str> = lines.iter().map(String::as_str).collect();
            in_body(&all).expect("a competition").judge.words()
        };
        let last = |lines: &[String], person: bool| {
            let to = Change {
                person: Some(person),
                coordinator: Some(!person),
                ..Change::default()
            };
            changed(lines, &to).expect("changed")
        };
        let mine = last(&plain, true);
        assert_eq!(says(&mine), "person");
        assert_eq!(says(&last(&mine, false)), "coordinator");
        let one = with_judge(&last(&mine, false), None, "codex").expect("added");
        assert_eq!(says(&one), "codex");
        assert_eq!(
            says(&with_judge(&one, Some(1), "").expect("gone")),
            "coordinator"
        );
        assert_eq!(
            says(&with_judge(&mine, None, "codex").expect("added")),
            "person after codex"
        );
    }

    #[test]
    fn an_item_gets_its_first_competition_after_its_own_words() {
        let two = Change {
            count: Some(2),
            seats: Some(vec![String::new(), "codex".into()]),
            ..Change::default()
        };
        let set = changed(&body("    - Make it fast.\n\n    more\n"), &two).expect("set");
        assert_eq!(
            set.join("\n"),
            "    - Make it fast.\n\n    more\n    - Candidates: 2, all at once\n      - the item's Builder\n      - codex"
        );
    }
}
