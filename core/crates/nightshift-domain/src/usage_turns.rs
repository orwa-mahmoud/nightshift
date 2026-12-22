//! Cursor reports usage once per agent turn, and a turn may span several items, so its readings
//! are attributed by turn: a ledger line per turn, `identity\tmarks-at-arrival\tfields\tcovered`,
//! `covered` being `label@mark` entries joined by `;`, with `label@open` for the item a turn ended
//! inside until that item's session closes.

use crate::shared_text::labels;

/// A label or identity made safe to ride inside a covered list or a session-data field.
#[must_use]
pub fn enc(text: &str) -> String {
    text.replace('%', "%25")
        .replace(' ', "%20")
        .replace('\t', "%09")
        .replace('/', "%2F")
        .replace(';', "%3B")
        .replace('@', "%40")
}

/// The text `enc` encoded.
#[must_use]
pub fn dec(text: &str) -> String {
    text.replace("%40", "@")
        .replace("%3B", ";")
        .replace("%2F", "/")
        .replace("%09", "\t")
        .replace("%20", " ")
        .replace("%25", "%")
}

fn records(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\n')
}

/// How many records a file holds, a last line without its newline included.
#[must_use]
pub fn count(text: &str) -> usize {
    records(text).count()
}

fn cells(line: &str, at_least: usize) -> Vec<String> {
    let mut out: Vec<String> = line.split('\t').map(str::to_owned).collect();
    while out.len() < at_least {
        out.push(String::new());
    }
    out
}

fn below(a: &str, b: &str) -> bool {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => x < y,
        _ => a < b,
    }
}

/// Whether two identities, `host:conversation[:turn]`, name the same turn: written alike, or one
/// with the conversation's label where the other has its whole id.
#[must_use]
pub fn same_turn(a: &str, b: &str) -> bool {
    let parts = |identity: &str| {
        let mut parts = identity.splitn(3, ':').map(str::to_owned);
        [(); 3].map(|()| parts.next().unwrap_or_default())
    };
    if a == b {
        return true;
    }
    let ([host_a, one, turn_a], [host_b, other, turn_b]) = (parts(a), parts(b));
    host_a == host_b && turn_a == turn_b && (labels(&one, &other) || labels(&other, &one))
}

/// Whether the ledger already holds a turn.
#[must_use]
pub fn has_turn(ledger: &str, id: &str) -> bool {
    records(ledger).any(|line| line.split('\t').next() == Some(id))
}

/// The ledger with a known turn's reading replaced by `fields`.
#[must_use]
pub fn reread(ledger: &str, id: &str, fields: &str) -> String {
    records(ledger)
        .map(|line| {
            if line.split('\t').next() != Some(id) {
                return line.to_owned();
            }
            let mut c = cells(line, 3);
            fields.clone_into(&mut c[2]);
            c.join("\t")
        })
        .fold(String::new(), |out, line| out + &line + "\n")
}

/// The covered list recorded for one turn, as the shell prints it.
#[must_use]
pub fn covered(ledger: &str, id: &str) -> String {
    records(ledger)
        .find(|line| line.split('\t').next() == Some(id))
        .map_or_default(|line| format!("{}\n", line.split('\t').nth(3).unwrap_or("")))
}

/// The ledger once the session of `label` closed at mark `mark`: it takes the turns that ended
/// while it was worked and the turns that arrived inside its span covering nothing known.
#[must_use]
pub fn resolve(ledger: &str, label: &str, mark: &str) -> String {
    let open = format!("{}@open", enc(label));
    let entry = format!("{}@{mark}", enc(label));
    records(ledger)
        .map(|line| {
            let mut c = cells(line, 4);
            if c[3].is_empty() && below(&c[1], mark) {
                c[3].clone_from(&entry);
            } else {
                c[3] = c[3]
                    .split(';')
                    .filter(|s| !c[3].is_empty() || !s.is_empty())
                    .map(|s| if s == open { entry.as_str() } else { s })
                    .collect::<Vec<_>>()
                    .join(";");
            }
            c.join("\t")
        })
        .fold(String::new(), |out, line| out + &line + "\n")
}

/// The turns covering the session of `label` that closed at `mark`, one session-data value per
/// line: `identity/fields/items`, the identity encoded and the items in the order covered.
#[must_use]
pub fn turns_for(ledger: &str, label: &str, mark: &str) -> String {
    let entry = format!("{}@{mark}", enc(label));
    let mut out = String::new();
    for line in records(ledger) {
        let c = cells(line, 4);
        let parts: Vec<&str> = if c[3].is_empty() {
            Vec::new()
        } else {
            c[3].split(';').collect()
        };
        if !parts.contains(&entry.as_str()) {
            continue;
        }
        let mut items: Vec<&str> = Vec::new();
        for part in parts {
            let item = part.rfind('@').map_or(part, |at| &part[..at]);
            if !items.contains(&item) {
                items.push(item);
            }
        }
        out.push_str(&[enc(&c[0]), c[2].clone(), items.join(";")].join("/"));
        out.push('\n');
    }
    out
}

/// The cursor-turn record after a reading for turn `id` arrives with `now` marks standing, given
/// the record before it: `id\tfrom\tnow`. `from` is where the turn began.
#[must_use]
pub fn turn_start(previous: &str, id: &str, now: usize) -> (usize, String) {
    let first = previous.split('\n').next().unwrap_or("");
    let mut c = first.split('\t');
    let (last, was, at) = (
        c.next().unwrap_or(""),
        c.next().unwrap_or(""),
        c.next().unwrap_or(""),
    );
    let from = if last == id { was } else { at };
    let from = if !from.is_empty() && from.bytes().all(|b| b.is_ascii_digit()) {
        from.parse().unwrap_or(0)
    } else {
        0
    };
    let from = if from > now { 0 } else { from };
    (from, format!("{id}\t{from}\t{now}\n"))
}

/// The items ticked after mark `from`, one `label\tmark-number` per line.
#[must_use]
pub fn ticked_since(marks: &str, from: usize) -> String {
    records(marks)
        .enumerate()
        .filter(|(n, line)| *n + 1 > from && line.split('\t').nth(3) == Some("tick"))
        .fold(String::new(), |out, (n, line)| {
            out + line.split('\t').nth(1).unwrap_or("") + "\t" + &(n + 1).to_string() + "\n"
        })
}

/// What moved between two host-total sets, summed; `skip` leaves out one host, and `sources`, when
/// given, limits the readings to those `host/model` keys joined by `+`.
#[must_use]
pub fn span_fields(earlier: &str, later: &str, skip: &str, sources: &str) -> String {
    let wanted: Vec<&str> = sources.split('+').collect();
    later
        .split(';')
        .filter(|e| !e.is_empty())
        .fold(String::new(), |out, entry| {
            let (key, now) = entry.split_once(':').unwrap_or((entry, entry));
            let host = key.split('/').next().unwrap_or(key);
            if (!skip.is_empty() && host == skip) || (!sources.is_empty() && !wanted.contains(&key))
            {
                return out;
            }
            let prefix = format!("{key}:");
            let was = earlier
                .split(';')
                .find_map(|e| e.strip_prefix(prefix.as_str()))
                .unwrap_or("");
            crate::usage::add(&out, &crate::usage::sub(now, was))
        })
}

/// The `host/model` that measured the bound conversation `id`, from the segment table.
#[must_use]
pub fn bound_source(table: &str, host: &str, source_kind: &str, id: &str) -> String {
    let (opened, keyed) = (format!("{id}#"), format!("{id}:"));
    records(table)
        .filter_map(|line| {
            let c = cells(line, 7);
            let matches = c[0] == id
                || c[0].starts_with(&opened)
                || (source_kind == "payload" && c[0].starts_with(&keyed));
            (c[1] == host && matches && !c[6].is_empty())
                .then(|| format!("{host}/{}", if c[2].is_empty() { "-" } else { &c[2] }))
        })
        .last()
        .unwrap_or_default()
}
