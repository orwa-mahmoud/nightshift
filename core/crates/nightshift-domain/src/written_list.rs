//! A list written in one line, such as the Judges of a competition or what takes over from a
//! Builder. One entry is set, added or taken out, and every other one stays as it is written, the
//! ones nobody can read included.

use std::ops::Range;

use crate::assignment::{self, Assignment};

/// How a line joins an entry that is added to the ones it has.
const JOIN: &str = "; ";

/// The entries of `value` between any of `marks` and `words`, without the spaces around them.
pub(crate) fn entries(value: &str, marks: &[char], words: &[&str]) -> Vec<Range<usize>> {
    assignment::split(value, marks, words)
        .into_iter()
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| within(value, entry))
        .collect()
}

/// Where `part`, a piece cut out of `line`, stands in it.
pub(crate) fn within(line: &str, part: &str) -> Range<usize> {
    let at = part.as_ptr() as usize - line.as_ptr() as usize;
    at..at + part.len()
}

fn any(_: &str) -> bool {
    true
}

/// Whether two entries say the same, however they are written.
fn same(a: &str, b: &str) -> bool {
    let read = |words: &str| Assignment::read(words, &any, &any).ok();
    a.trim() == b.trim() || read(a).is_some_and(|said| Some(said) == read(b))
}

/// A list in a line, and which of its entries are the ones asked about.
pub(crate) struct List<'a> {
    pub value: String,
    /// Where the line's entries are.
    pub split: &'a dyn Fn(&str) -> Vec<Range<usize>>,
    /// Whether an entry is one of the ones asked about.
    pub own: &'a dyn Fn(&str) -> bool,
}

impl List<'_> {
    fn all(&self) -> Vec<Range<usize>> {
        (self.split)(&self.value)
    }

    /// The places of the entries asked about, among all of them.
    fn own_at(&self) -> Vec<usize> {
        self.all()
            .into_iter()
            .enumerate()
            .filter(|(_, at)| (self.own)(&self.value[at.clone()]))
            .map(|(n, _)| n)
            .collect()
    }

    /// The entries asked about, as written.
    pub fn said(&self) -> Vec<String> {
        let all = self.all();
        self.own_at()
            .into_iter()
            .map(|n| self.value[all[n].clone()].to_owned())
            .collect()
    }

    /// Writes `words` over the entry `entry`, counted from 0.
    pub fn set(&mut self, entry: usize, words: &str) {
        if let Some(n) = self.own_at().get(entry) {
            let at = self.all()[*n].clone();
            self.value.replace_range(at, words);
        }
    }

    /// Adds an entry at the place `entry`, counted from 0; past the last one, at the end.
    pub fn add(&mut self, entry: usize, words: &str, after_others: &str) {
        let (all, own) = (self.all(), self.own_at());
        if let Some(n) = own.get(entry) {
            self.value
                .insert_str(all[*n].start, &format!("{words}{JOIN}"));
            return;
        }
        let (at, join) = match (own.last(), all.last()) {
            (Some(n), _) => (all[*n].end, JOIN),
            (None, Some(last)) => (last.end, after_others),
            (None, None) => {
                words.clone_into(&mut self.value);
                return;
            }
        };
        self.value.insert_str(at, &format!("{join}{words}"));
    }

    /// Takes the entry `entry` out, with what joined it to the others.
    pub fn remove(&mut self, entry: usize) {
        let (all, own) = (self.all(), self.own_at());
        let Some(n) = own.get(entry).copied() else {
            return;
        };
        let gone = match (all.get(n + 1), n.checked_sub(1)) {
            (Some(next), _) => all[n].start..next.start,
            (None, Some(before)) => all[before].end..all[n].end,
            (None, None) => all[n].clone(),
        };
        self.value.replace_range(gone, "");
    }

    /// Writes the whole list `to`, over the entries that say something else.
    pub fn write(&mut self, to: &[String], after_others: &str) {
        let now = self.said();
        let least = now.len().min(to.len());
        let head = (0..least).take_while(|n| same(&now[*n], &to[*n])).count();
        let tail = (0..least - head)
            .take_while(|n| same(&now[now.len() - 1 - n], &to[to.len() - 1 - n]))
            .count();
        let (ends, wanted) = (now.len() - tail, to.len() - tail);
        for (n, words) in to.iter().enumerate().take(wanted).skip(head) {
            if n >= ends {
                self.add(n, words, after_others);
            } else if !same(&now[n], words) {
                self.set(n, words);
            }
        }
        for _ in wanted.max(head)..ends {
            self.remove(wanted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(value: &str) -> List<'_> {
        List {
            value: value.to_owned(),
            split: &|v| entries(v, &[';', ','], &[" after "]),
            own: &|e| e != "person",
        }
    }

    #[test]
    fn one_entry_changes_and_the_others_stay_as_written() {
        let line = "person after claude  model opus; a fast one,codex ;claude";
        let mut l = list(line);
        assert_eq!(
            l.said(),
            ["claude  model opus", "a fast one", "codex", "claude"]
        );
        l.set(0, "cursor");
        assert_eq!(l.value, "person after cursor; a fast one,codex ;claude");
        l.remove(2);
        assert_eq!(l.value, "person after cursor; a fast one,claude");
        l.remove(2);
        assert_eq!(l.value, "person after cursor; a fast one");
        l.add(9, "codex", " after ");
        assert_eq!(l.value, "person after cursor; a fast one; codex");
        l.add(0, "claude", " after ");
        assert_eq!(l.value, "person after claude; cursor; a fast one; codex");
        for _ in 0..4 {
            l.remove(0);
        }
        assert_eq!(l.value, "person");
        l.add(0, "codex", " after ");
        assert_eq!(l.value, "person after codex");
    }

    #[test]
    fn an_entry_is_found_where_it_stands_and_not_in_the_words_between() {
        assert_eq!(entries("x after aft", &[';'], &[" after "]), [0..1, 8..11]);
    }

    #[test]
    fn a_whole_list_touches_only_what_differs() {
        let to = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        for (asked, left) in [
            (to(&["claude", "x y", "codex"]), "claude ; x y,codex"),
            (to(&["claude", "codex"]), "claude ; codex"),
            (to(&["claude", "cursor", "codex"]), "claude ; cursor,codex"),
            (
                to(&["claude", "x y", "cursor", "codex"]),
                "claude ; x y,cursor; codex",
            ),
            (to(&["codex"]), "codex"),
            (to(&[]), ""),
        ] {
            let mut l = list("claude ; x y,codex");
            l.write(&asked, "; ");
            assert_eq!(l.value, left);
        }
    }
}
