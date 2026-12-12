//! What a shift spent, as cumulative counters. A reading is `dim=value` pairs joined by commas; a
//! segment is one continuous counter, and a mark is the running total at one moment. Nothing here
//! reads a file: callers hand in the segment table's text and get the new text back.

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

/// One field of a reading, or nothing when the host did not report it: a dimension the host does
/// not report is absent, never zero.
#[must_use]
pub fn kv(key: &str, value: &str) -> String {
    if value.is_empty() || value == "null" || !value.bytes().all(|b| b.is_ascii_digit()) {
        return String::new();
    }
    format!("{key}={value}")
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
/// start; a reading lower than the segment's current opens a fresh segment instead.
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
        new_id = format!("{}#{now}", reading.id);
        while row_of(table, &new_id).is_some() {
            new_id.push('+');
        }
        start.clear();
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
    let mut out = String::new();
    let mut found = false;
    for line in lines(table) {
        if line
            .strip_prefix(new_id.as_str())
            .is_some_and(|rest| rest.starts_with('\t'))
        {
            found = true;
            out.push_str(&row);
        } else if line.is_empty() {
            continue;
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        out.push_str(&row);
        out.push('\n');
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
