//! Time the runtime knows was not work: a pause runs from when it was recorded to when work was
//! next seen (the first mark after it, or the earliest resume at or after it), cut short by the
//! next pause and by the end of the span. A pause nothing followed is still open and not counted.
//! The mark that closes the readings as the shift stops is no work either, however late it is made.
//! The mark Start makes when it resumes a shift is not yet work: it stands only while no tool call
//! after it was recorded.

/// How the records are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Read a last line that has no newline yet.
    pub partial_last: bool,
    /// The reason a pause recorded with none is listed under; `None` keeps it empty.
    pub unnamed: Option<&'static str>,
}

/// What the pause records hold.
#[derive(Debug, Default)]
pub struct Records {
    marks: Vec<i64>,
    /// The marks Start made as it resumed the shift.
    starts: Vec<i64>,
    /// The marks that closed the readings as the shift stopped.
    stops: Vec<i64>,
    resumes: Vec<i64>,
    pauses: Vec<(i64, String)>,
}

fn lines(text: &str, partial_last: bool) -> Vec<&str> {
    if partial_last {
        return text.split_terminator('\n').collect();
    }
    let complete = text.rfind('\n').map_or("", |at| &text[..at]);
    if complete.is_empty() && !text.starts_with('\n') {
        return Vec::new();
    }
    complete.split('\n').collect()
}

fn epoch(line: &str) -> Option<i64> {
    let first = line.split('\t').next().unwrap_or("");
    crate::words::is_digits(first).then(|| first.parse().unwrap_or(i64::MAX))
}

impl Records {
    /// Read the marks, resumes and pauses files' text.
    #[must_use]
    pub fn read(marks: &str, resumes: &str, pauses: &str, how: Reading) -> Self {
        let of_kind = |kind: &str| -> Vec<i64> {
            lines(marks, how.partial_last)
                .into_iter()
                .filter(|l| l.split('\t').nth(3) == Some(kind))
                .filter_map(epoch)
                .collect()
        };
        let mut out = Self {
            marks: lines(marks, how.partial_last)
                .into_iter()
                .filter_map(epoch)
                .collect(),
            starts: of_kind("resume"),
            stops: of_kind("pause"),
            resumes: lines(resumes, how.partial_last)
                .into_iter()
                .filter_map(epoch)
                .collect(),
            pauses: Vec::new(),
        };
        for line in lines(pauses, how.partial_last) {
            let Some(at) = epoch(line) else { continue };
            if out.pauses.iter().any(|(seen, _)| *seen == at) {
                continue;
            }
            let reason = line.split('\t').nth(1).unwrap_or("");
            let reason = match (reason, how.unnamed) {
                ("", Some(name)) => name,
                _ => reason,
            };
            out.pauses.push((at, reason.to_owned()));
        }
        out
    }

    /// The first mark of the shift.
    #[must_use]
    pub fn first_mark(&self) -> Option<i64> {
        self.marks.first().copied()
    }

    /// When the pause at `at` ended; `None` while it has not.
    #[must_use]
    pub fn resumed_at(&self, at: i64) -> Option<i64> {
        let next = self.next_pause(at).unwrap_or(i64::MAX);
        let resume = self.resumes.iter().copied().filter(|r| *r >= at).min();
        let start = self.starts.iter().copied().find(|m| *m > at);
        let work = self
            .marks
            .iter()
            .copied()
            .find(|m| *m > at && !self.starts.contains(m) && !self.stops.contains(m));
        // The first tool call after Start, unless something else was seen at work before it.
        if let Some(first) = resume.filter(|r| *r < next && work.is_none_or(|w| *r <= w)) {
            return Some(first);
        }
        [start, work, resume].into_iter().flatten().min()
    }

    /// Whether a record says when the work went on after the pause at `at`: a resume, or the mark
    /// Start made. Without one the pause ends at the first work recorded after it, which is where
    /// that work was closed and not where it began.
    #[must_use]
    pub fn names_resume(&self, at: i64) -> bool {
        self.resumed_at(at)
            .is_some_and(|to| self.resumes.contains(&to) || self.starts.contains(&to))
    }

    /// When the pause that has not ended began; `None` while work goes on.
    #[must_use]
    pub fn open_since(&self) -> Option<i64> {
        self.pauses
            .iter()
            .map(|(at, _)| *at)
            .filter(|at| self.resumed_at(*at).is_none())
            .min()
    }

    /// When the first pause after `at` began, whatever its reason.
    #[must_use]
    pub fn next_pause(&self, at: i64) -> Option<i64> {
        self.pauses
            .iter()
            .map(|(p, _)| *p)
            .filter(|p| *p > at)
            .min()
    }

    /// Every counted pause inside `[from, to)`: when it began, how long it lasted, and why.
    #[must_use]
    pub fn gaps(&self, from: i64, to: i64) -> Vec<(i64, i64, &str)> {
        self.pauses
            .iter()
            .filter(|(at, _)| *at >= from && *at < to)
            .filter_map(|(at, why)| {
                let mut end = self.resumed_at(*at)?;
                if let Some(next) = self.next_pause(*at) {
                    end = end.min(next);
                }
                Some((*at, end.min(to) - at, why.as_str()))
            })
            .collect()
    }

    /// The not-work inside a span and the reason of the last pause counted: `seconds\treason`.
    #[must_use]
    pub fn between(&self, from: i64, to: i64) -> Option<String> {
        let gaps = self.gaps(from, to);
        let total: i64 = gaps.iter().map(|(_, s, _)| s).sum();
        let reason = gaps.last().map_or("", |(_, _, why)| why);
        (total > 0).then(|| format!("{total}\t{reason}"))
    }

    /// The not-work inside a span, one `reason\tseconds` line per reason in the order each was
    /// first counted, leaving out a reason whose total is zero.
    #[must_use]
    pub fn by_reason(&self, from: i64, to: i64) -> String {
        let mut totals: Vec<(&str, i64)> = Vec::new();
        for (_, seconds, why) in self.gaps(from, to) {
            match totals.iter_mut().find(|(w, _)| *w == why) {
                Some((_, sum)) => *sum += seconds,
                None => totals.push((why, seconds)),
            }
        }
        totals
            .iter()
            .filter(|(_, sum)| *sum > 0)
            .fold(String::new(), |out, (why, sum)| {
                out + why + "\t" + &sum.to_string() + "\n"
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Reading, Records};

    #[test]
    fn the_mark_that_closes_a_stopped_shift_is_no_work() {
        let marks = "100\t1. One.\t\tswitch\t\n208\t1. One.\t\tpause\t\n900\t1. One.\t\ttick\t\n";
        let how = Reading {
            partial_last: false,
            unnamed: None,
        };
        let records = Records::read(marks, "", "200\tstopped by owner\n", how);
        assert_eq!(records.gaps(100, 1000), [(200, 700, "stopped by owner")]);
    }
}
