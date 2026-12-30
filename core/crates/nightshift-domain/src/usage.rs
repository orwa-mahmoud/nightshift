//! What a shift spent, as cumulative counters. A reading is `dim=value` pairs joined by commas; a
//! segment is one continuous counter, and a mark is the running total at one moment. Nothing here
//! reads a file: callers hand in the segment table's text and get the new text back.

use std::fmt::Write as _;

/// The dimensions a reading may carry, in the order every sum writes them.
pub const DIMENSIONS: [&str; 5] = ["input", "cache_write", "cache_read", "output", "reasoning"];

/// One dimension of a reading, as written; `None` when the reading does not carry it.
#[must_use]
pub fn field<'a>(fields: &'a str, key: &str) -> Option<&'a str> {
    fields
        .split(',')
        .filter(|pair| !pair.is_empty())
        .find_map(|pair| {
            pair.strip_prefix(key)
                .and_then(|rest| rest.strip_prefix('='))
        })
}

fn number(value: &str) -> i64 {
    value.parse().unwrap_or(0)
}

/// `a` minus `b`, dimension by dimension, over the dimensions `a` carries; never below zero.
#[must_use]
pub fn sub(a: &str, b: &str) -> String {
    DIMENSIONS
        .iter()
        .filter_map(|dim| {
            let left = field(a, dim).filter(|v| !v.is_empty())?;
            let right = field(b, dim).filter(|v| !v.is_empty()).map_or(0, number);
            Some(format!("{dim}={}", (number(left) - right).max(0)))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `a` plus `b`, dimension by dimension, over the dimensions either carries.
#[must_use]
pub fn add(a: &str, b: &str) -> String {
    DIMENSIONS
        .iter()
        .filter_map(|dim| {
            let left = field(a, dim).filter(|v| !v.is_empty());
            let right = field(b, dim).filter(|v| !v.is_empty());
            if left.is_none() && right.is_none() {
                return None;
            }
            Some(format!(
                "{dim}={}",
                left.map_or(0, number) + right.map_or(0, number)
            ))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Whether `later` moved past `earlier` in any dimension `later` carries.
#[must_use]
pub fn moved(later: &str, earlier: &str) -> bool {
    sub(later, earlier) != sub(later, later)
}

/// The complete lines of a table file: a last line without its newline is not read.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let complete = text.rfind('\n').map_or("", |at| &text[..=at]);
    complete.split_terminator('\n')
}

fn column(line: &str, n: usize) -> &str {
    if !line.contains('\t') {
        return line;
    }
    line.split('\t').nth(n - 1).unwrap_or("")
}

fn row_of<'a>(table: &'a str, id: &str) -> Option<&'a str> {
    lines(table).find(|line| {
        line.strip_prefix(id)
            .is_some_and(|rest| rest.starts_with('\t'))
    })
}

/// The segment an identity reads into now: the last one opened under its name.
#[must_use]
pub fn live_id(table: &str, id: &str) -> String {
    let opened = format!("{id}#");
    table
        .split_terminator('\n')
        .rev()
        .find(|line| {
            let first = line.split('\t').next().unwrap_or("");
            first == id || first.starts_with(&opened)
        })
        .map_or_else(
            || id.to_owned(),
            |line| line.split('\t').next().unwrap_or("").to_owned(),
        )
}

/// One reading for one segment.
#[derive(Debug, Clone, Copy)]
pub struct Reading<'a> {
    pub host: &'a str,
    pub model: &'a str,
    pub source: &'a str,
    pub id: &'a str,
    pub offset: &'a str,
    pub fields: &'a str,
    pub carry: &'a str,
}

/// The segment table after `reading`, taken at `now`. The first reading of an identity is its
/// start; a reading lower than the segment's current opens a fresh segment instead. So does another
/// model: the fresh segment starts where the last one stands, so each model keeps what it spent.
#[must_use]
pub fn record(table: &str, reading: &Reading<'_>, now: i64) -> String {
    let live = live_id(table, reading.id);
    let mut new_id = live.clone();
    let seg = |id: &str, n: usize| row_of(table, id).map(|row| column(row, n).to_owned());
    let model = if reading.model.is_empty() {
        seg(&live, 3).unwrap_or_default()
    } else {
        reading.model.to_owned()
    };
    let mut fields = reading.fields.to_owned();
    if reading.source == "transcript-incremental" {
        fields = add(&seg(&live, 7).unwrap_or_default(), &fields);
    }
    let mut start = seg(&live, 6).unwrap_or_default();
    let current = seg(&live, 7).unwrap_or_default();
    if !current.is_empty() && moved(&current, &fields) {
        new_id = fresh_id(table, reading.id, now);
        start.clear();
    } else if moved(&current, &start) && seg(&live, 3).is_some_and(|was| was != model) {
        new_id = fresh_id(table, reading.id, now);
        start = current;
    }
    if start.is_empty() {
        start = if reading.source == "transcript-incremental" || reading.source == "stop-payload" {
            sub(&fields, &fields)
        } else {
            fields.clone()
        };
    }
    let row = format!(
        "{new_id}\t{}\t{model}\t{}\t{}\t{start}\t{fields}\t{}",
        reading.host, reading.source, reading.offset, reading.carry
    );
    with_row(table, &new_id, &row)
}

/// A segment id for a fresh segment of `id` opened at `now`, unused in the table.
fn fresh_id(table: &str, id: &str, now: i64) -> String {
    let mut new_id = format!("{id}#{now}");
    while row_of(table, &new_id).is_some() {
        new_id.push('+');
    }
    new_id
}

/// The table with segment `id`'s row replaced by `row`, or `row` added at the end; blank lines
/// dropped.
fn with_row(table: &str, id: &str, row: &str) -> String {
    let mut out = String::new();
    let mut found = false;
    for line in lines(table).filter(|line| !line.is_empty()) {
        if line
            .strip_prefix(id)
            .is_some_and(|rest| rest.starts_with('\t'))
        {
            found = true;
            out.push_str(row);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        out.push_str(row);
        out.push('\n');
    }
    out
}

/// The table with segment `id` counted from where it had spent `before`, from nothing without it.
#[must_use]
pub fn count_from(table: &str, id: &str, before: Option<&str>) -> String {
    let live = live_id(table, id);
    let Some(row) = row_of(table, &live) else {
        return table.to_owned();
    };
    let start = before.map_or_else(|| sub(column(row, 7), column(row, 7)), str::to_owned);
    with_row(table, &live, &started_at(row, &start))
}

/// The segment row `row` with `start` as what it had spent when it began to be watched.
fn started_at(row: &str, start: &str) -> String {
    let mut cells: Vec<&str> = row.split('\t').collect();
    if let Some(cell) = cells.get_mut(5) {
        *cell = start;
    }
    cells.join("\t")
}

/// The table with everything its segments spent since the table `before` left out of the total: each
/// counts from as much later, and one that is new since then from where it stands.
#[must_use]
pub fn leave_out_since(table: &str, before: &str) -> String {
    let mut out = String::new();
    for row in lines(table).filter(|line| !line.is_empty()) {
        let known = row_of(before, column(row, 1)).map_or("", |old| column(old, 7));
        let (start, now) = (column(row, 6), column(row, 7));
        // A segment of another model begins where the one before it stood.
        let known = if known.is_empty() { start } else { known };
        if moved(now, known) {
            let row = started_at(row, &add(start, &sub(now, known)));
            crate::put!(out, "{row}\n");
        } else {
            crate::put!(out, "{row}\n");
        }
    }
    out
}

/// The running total across every segment: what each one spent after it began to be watched.
#[must_use]
pub fn total(table: &str) -> Option<String> {
    let sum = lines(table)
        .filter(|line| !line.is_empty() && !column(line, 7).is_empty())
        .fold(String::new(), |sum, line| {
            add(&sum, &sub(column(line, 7), column(line, 6)))
        });
    (!sum.is_empty()).then_some(sum)
}

/// The source of a segment another run counts: the transcript is never read into this table again.
pub const HANDED_OVER: &str = "handed-over";

/// The table once another run counts the transcript `id`. What it spent leaves the total, unless
/// `counted`, the total a mark already holds, could then no longer be reached.
#[must_use]
pub fn hand_over(table: &str, id: &str, counted: &str) -> String {
    let opened = format!("{id}#");
    let (mine, others): (Vec<&str>, Vec<&str>) = lines(table)
        .filter(|line| !line.is_empty())
        .partition(|line| {
            let first = column(line, 1);
            first == id || first.starts_with(&opened)
        });
    let mut kept = String::new();
    for line in others {
        crate::put!(kept, "{line}\n");
    }
    let left = total(&kept).unwrap_or_default();
    let covered = DIMENSIONS.iter().all(|dim| {
        let of = |fields: &str| field(fields, dim).map_or(0, number);
        of(&left) >= of(counted)
    });
    if covered || mine.is_empty() {
        crate::put!(kept, "{id}\tclaude\t\t{HANDED_OVER}\t0\t\t\t\n");
        return kept;
    }
    for line in mine {
        let mut cells: Vec<&str> = line.split('\t').collect();
        if let Some(source) = cells.get_mut(3) {
            *source = HANDED_OVER;
        }
        crate::put!(kept, "{}\n", cells.join("\t"));
    }
    kept
}

/// The transcripts other runs count.
pub fn handed_over(table: &str) -> impl Iterator<Item = &str> {
    lines(table)
        .filter(|line| column(line, 4) == HANDED_OVER)
        .map(|line| {
            let id = column(line, 1);
            id.rsplit_once('#')
                .filter(|(_, opened)| opened.starts_with(|c: char| c.is_ascii_digit()))
                .map_or(id, |(transcript, _)| transcript)
        })
}

/// How many segments the table holds.
#[must_use]
pub fn segments(table: &str) -> usize {
    table.split('\n').filter(|line| !line.is_empty()).count()
}

/// The hosts and models behind the readings, `host model` joined by `; `, in byte order.
#[must_use]
pub fn hosts(table: &str) -> String {
    let mut pairs: Vec<String> = table
        .split_terminator('\n')
        .map(|line| {
            let mut cells = line.split('\t').skip(1);
            let host = cells.next().unwrap_or("");
            let model = cells.next().unwrap_or("");
            if line.contains('\t') {
                format!("{host} {model}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    pairs.sort();
    pairs.dedup();
    pairs
        .into_iter()
        .filter(|pair| !pair.trim().is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// The running total per host and model: `host/model:fields` joined by `;`, in byte order.
#[must_use]
pub fn host_totals(table: &str) -> Option<String> {
    let mut sums: Vec<(String, String)> = Vec::new();
    for line in lines(table).filter(|line| !line.is_empty()) {
        let (host, model, cur) = (column(line, 2), column(line, 3), column(line, 7));
        if cur.is_empty() || host.is_empty() {
            continue;
        }
        let key = format!("{host}/{}", if model.is_empty() { "-" } else { model });
        let spent = sub(cur, column(line, 6));
        match sums.iter_mut().find(|(k, _)| *k == key) {
            Some((_, sum)) => *sum = add(sum, &spent),
            None => sums.push((key.clone(), add("", &spent))),
        }
    }
    if sums.is_empty() {
        return None;
    }
    let mut rows: Vec<String> = sums.iter().map(|(k, s)| format!("{k}\t{s}")).collect();
    rows.sort();
    Some(
        rows.iter()
            .map(|row| row.replacen('\t', ":", 1))
            .collect::<Vec<_>>()
            .join(";"),
    )
}

/// The hosts and models whose total moved between two marks, joined by `+`.
#[must_use]
pub fn span_hosts(earlier: &str, later: &str) -> String {
    later
        .split(';')
        .filter(|entry| !entry.is_empty())
        .filter(|entry| {
            let (key, now) = entry.split_once(':').unwrap_or((entry, entry));
            let prefix = format!("{key}:");
            let was = earlier
                .split(';')
                .find_map(|e| e.strip_prefix(prefix.as_str()))
                .unwrap_or("");
            moved(now, was)
        })
        .map(|entry| entry.split_once(':').map_or(entry, |(key, _)| key))
        .collect::<Vec<_>>()
        .join("+")
}

/// Host totals with `fields` added to the one `key`, in byte order, joined by `;`.
#[must_use]
pub fn hosts_add(hosts: &str, key: &str, fields: &str) -> String {
    if key.is_empty() || fields.is_empty() {
        return hosts.to_owned();
    }
    let mut found = false;
    let mut rows: Vec<String> = hosts
        .split(';')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (k, rest) = part.split_once(':').unwrap_or((part, part));
            if k == key {
                found = true;
                format!("{k}:{}", add(rest, fields))
            } else {
                format!("{k}:{rest}")
            }
        })
        .collect();
    if !found {
        rows.push(format!("{key}:{fields}"));
    }
    rows.sort();
    rows.join(";")
}

/// Host totals with every `host/model:fields` of `extra` added.
#[must_use]
pub fn merge_hosts(base: &str, extra: &str) -> String {
    extra
        .split(';')
        .filter(|part| !part.is_empty())
        .fold(base.to_owned(), |sum, part| {
            let (key, fields) = part.split_once(':').unwrap_or((part, part));
            hosts_add(&sum, key, fields)
        })
}

/// The box a punch list writes for an item, as a transcript quotes it: the label up to its first
/// quote or backslash, at most forty characters, behind `[x] **` and `[ ] **`.
#[must_use]
pub fn boxes(label: &str) -> (String, String) {
    let cut = label.find(['"', '\\']).map_or(label, |at| &label[..at]);
    let title: String = cut.chars().take(40).collect();
    (format!("[x] **{title}"), format!("[ ] **{title}"))
}

/// Whether a hook wrote a mark other than the arm mark inside `(start, end]`.
#[must_use]
pub fn span_marked(marks: &str, start: i64, end: i64) -> bool {
    marks.split_terminator('\n').any(|line| {
        let mut cells = line.split('\t');
        let at = cells.next().unwrap_or("");
        let label = cells.next().unwrap_or("");
        !at.is_empty()
            && at.bytes().all(|b| b.is_ascii_digit())
            && label != "arm"
            && at.parse::<i64>().is_ok_and(|a| a > start && a <= end)
    })
}

#[cfg(test)]
mod tests {
    use super::{hand_over, handed_over, host_totals, record, span_hosts, total, Reading};
    use crate::usage_turns::span_fields;

    const TABLE: &str = "/s1\tclaude\topus\ttranscript-incremental\t90\tinput=0,output=0\tinput=5,output=50\tr1\n/a1\tclaude\topus\ttranscript-incremental\t80\tinput=0,output=0\tinput=7,output=70\tr2\n";

    #[test]
    fn a_transcript_another_run_counts_leaves_the_total() {
        let next = hand_over(TABLE, "/a1", "input=5,output=20");
        assert_eq!(total(&next).as_deref(), Some("input=5,output=50"));
        assert_eq!(handed_over(&next).collect::<Vec<_>>(), ["/a1"]);
    }

    #[test]
    fn what_a_mark_already_holds_stays_in_the_total() {
        let next = hand_over(TABLE, "/a1", "input=6,output=20");
        assert_eq!(total(&next).as_deref(), Some("input=12,output=120"));
        assert_eq!(handed_over(&next).collect::<Vec<_>>(), ["/a1"]);
    }

    /// The table after the conversation `/s1` gained `spent` on `model`.
    fn after(table: &str, model: &str, spent: &str, now: i64) -> String {
        let reading = Reading {
            host: "claude",
            model,
            source: "transcript-incremental",
            id: "/s1",
            offset: "1",
            fields: spent,
            carry: "",
        };
        record(table, &reading, now)
    }

    #[test]
    fn a_change_of_model_counts_only_what_the_next_model_spent() {
        let first = after("", "opus", "input=5,output=900", 1);
        let changed = after(&first, "fable", "input=1,output=30", 2);
        let back = after(&changed, "opus", "input=2,output=4", 3);
        let more = after(&back, "opus", "input=2,output=6", 4);
        let totals = |table: &str| host_totals(table).expect("something was spent");
        for (earlier, later, model, spent) in [
            (&first, &changed, "claude/fable", "input=1,output=30"),
            (&changed, &back, "claude/opus", "input=2,output=4"),
            (&back, &more, "claude/opus", "input=2,output=6"),
        ] {
            let (was, is) = (totals(earlier), totals(later));
            assert_eq!(span_hosts(&was, &is), model);
            assert_eq!(span_fields(&was, &is, "", model), spent);
        }
        assert_eq!(total(&more).as_deref(), Some("input=10,output=940"));
        assert_eq!(
            totals(&more),
            "claude/fable:input=1,output=30;claude/opus:input=9,output=910"
        );
    }
}
