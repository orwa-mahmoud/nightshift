//! Usage figures and session fields as a person reads them on a receipt.

use crate::usage::{field, DIMENSIONS};
use crate::usage_turns::dec;
use crate::words::is_digits;

/// How a session that closed its item as done ended.
pub(crate) const TICKED: &str = "ticked";

/// A count below 1000 as is, then one decimal of k, M or B, tenths rounded half up on the exact
/// integer; a value that rounds to 1000.0 of a unit reads as 1.0 of the next. Text that is not a
/// count is returned unchanged.
#[must_use]
pub fn scale(n: &str) -> String {
    if !is_digits(n) {
        return n.to_owned();
    }
    let value: u128 = n.parse().unwrap_or(u128::MAX / 100);
    if value < 1000 {
        return value.to_string();
    }
    let units: [u128; 3] = [1_000, 1_000_000, 1_000_000_000];
    let suffix = ["k", "M", "B"];
    let mut i = 0;
    while i < 2 && value >= units[i + 1] {
        i += 1;
    }
    let mut tenths = (value * 10 + units[i] / 2) / units[i];
    if tenths >= 10_000 && i < 2 {
        i += 1;
        tenths = (value * 10 + units[i] / 2) / units[i];
    }
    format!("{}.{}{}", tenths / 10, tenths % 10, suffix[i])
}

/// Seconds as `45s`, `12m 5s` or `3h 20m`; anything else reads unavailable.
#[must_use]
pub fn duration(s: &str) -> String {
    let s = if s.is_empty() { "0" } else { s };
    if !is_digits(s) {
        return "unavailable".to_owned();
    }
    let n: u64 = s.parse().unwrap_or(u64::MAX);
    match n {
        0..60 => format!("{n}s"),
        60..3600 => format!("{}m {}s", n / 60, n % 60),
        _ => format!("{}h {}m", n / 3600, (n % 3600) / 60),
    }
}

/// A usage dimension's table name.
#[must_use]
pub fn dim_label(dim: &str) -> &str {
    match dim {
        "cache_write" => "cache write",
        "cache_read" => "cache read",
        other => other,
    }
}

/// `3h 20m 5s` and its parts back to seconds; a missing part is zero.
#[must_use]
pub fn parse_seconds(text: &str) -> u64 {
    let part = |unit: char| {
        let mut digits = String::new();
        for c in text.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
            } else if c == unit && !digits.is_empty() {
                return digits.parse().unwrap_or(0);
            } else {
                digits.clear();
            }
        }
        0
    };
    part('h') * 3600 + part('m') * 60 + part('s')
}

/// A Sessions total: the sum, `(partial)` when a session never reported it, `off` when the owner
/// turned the measure off, otherwise unavailable.
#[must_use]
pub fn session_total(measured: bool, off: bool, sum: &str, missing: bool) -> String {
    match (measured, off) {
        (true, _) if missing => format!("{sum} (partial)"),
        (true, _) => sum.to_owned(),
        (false, true) => "off".to_owned(),
        (false, false) => "unavailable".to_owned(),
    }
}

/// A total a shared Cursor turn also covers.
#[must_use]
pub fn session_shared(shared: bool, have: bool, cell: &str, total: i128) -> String {
    match (shared, have && total > 0) {
        (false, _) => cell.to_owned(),
        (true, true) => format!("{cell} + not attributable"),
        (true, false) => "not attributable".to_owned(),
    }
}

/// The usage dimension behind a session row's token column.
#[must_use]
pub fn session_dim(column: usize) -> &'static str {
    match column {
        0 => "input",
        1 => "output",
        2 => "cache_write",
        3 => "cache_read",
        _ => "reasoning",
    }
}

fn piece(entry: &str, effort: &str) -> String {
    let (host, model) = entry.split_once('/').unwrap_or((entry, ""));
    let model = if model.is_empty() || model == "-" {
        "unavailable"
    } else {
        model
    };
    let effort = if effort.is_empty() {
        "unavailable"
    } else {
        effort
    };
    format!("{host} · {model} · {effort}")
}

/// Lines of `host/model+host/model\teffort` as host, model and effort, lines joined by `, `.
#[must_use]
pub fn ran_words(lines: &str) -> String {
    lines
        .split_terminator('\n')
        .filter_map(|line| {
            let line = crate::line_ends::bare(line);
            if line.is_empty() {
                return None;
            }
            let (hosts, effort) = line.split_once('\t').unwrap_or((line, ""));
            let built: Vec<String> = hosts
                .split('+')
                .filter(|p| !p.is_empty())
                .map(|p| piece(p, effort))
                .collect();
            (!built.is_empty()).then(|| built.join(" + "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The hosts a session ran on: `claude · opus + codex · gpt-5.5`.
#[must_use]
pub fn host_words(hosts: &str) -> String {
    hosts
        .split('+')
        .map(|r| r.strip_suffix('\n').unwrap_or(r))
        .filter(|r| !r.is_empty())
        .map(|r| match r.split_once('/') {
            Some((h, m)) if !m.is_empty() && m != "-" => format!("{h} · {m}"),
            Some((h, _)) => h.to_owned(),
            None => r.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// A turn's reading: `input 1.2M · output 30.0k`, or unavailable.
#[must_use]
pub fn turn_words(fields: &str) -> String {
    let words: Vec<String> = DIMENSIONS
        .iter()
        .filter_map(|dim| {
            field(fields, dim)
                .filter(|v| !v.is_empty())
                .map(|v| format!("{} {}", dim_label(dim), scale(v)))
        })
        .collect();
    if words.is_empty() {
        "unavailable".to_owned()
    } else {
        words.join(" · ")
    }
}

/// A value made safe for one session-data field.
#[must_use]
pub fn encode(text: &str) -> String {
    text.replace('%', "%25")
        .replace(' ', "%20")
        .replace('\t', "%09")
}

/// The value `encode` encoded.
#[must_use]
pub fn decode(text: &str) -> String {
    text.replace("%20", " ")
        .replace("%09", "\t")
        .replace("%25", "%")
}

/// The whitespace-separated fields of a session line.
#[must_use]
pub fn fields(line: &str) -> Vec<&str> {
    line.split([' ', '\t']).filter(|f| !f.is_empty()).collect()
}

/// One named field after a session line's seven positional ones.
#[must_use]
pub fn extra<'a>(line: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    fields(line)
        .into_iter()
        .skip(7)
        .find_map(|f| f.strip_prefix(prefix.as_str()))
        .unwrap_or("")
}

/// The field of a session line that names the shift or the agent that worked it.
pub const SHIFT_FIELD: &str = "shift";
/// The field that names the person, with their computer, who worked the session; only where Git
/// shares the records.
pub const BY_FIELD: &str = "by";
/// The field that names the connection of the host the session ran on, such as a second account;
/// only where it is known.
pub const CONNECTION_FIELD: &str = "connection";
/// The field that names the conversation that worked the session.
pub const SESSION_FIELD: &str = "session";
/// What the session line `line` says it ran on, `host/model` joined by `+`, with the connection it
/// names beside the host it is one of: `claude (work)/opus`.
#[must_use]
pub fn ran_on(line: &str) -> String {
    let (hosts, connection) = (extra(line, "host"), extra(line, CONNECTION_FIELD));
    if connection.is_empty() {
        return hosts.to_owned();
    }
    let parts = |entry: &str| {
        let (host, model) = entry.split_once('/').unwrap_or((entry, ""));
        (host.to_owned(), model.to_owned())
    };
    // The session's own host is the one it ended on.
    let own = hosts.rsplit('+').next().map(|entry| parts(entry).0);
    hosts
        .split('+')
        .map(|entry| match parts(entry) {
            (host, model) if Some(&host) == own.as_ref() => {
                format!("{host} ({connection})/{model}")
            }
            _ => entry.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// What lines written before layout 4 call that field.
pub const EARLIER_SHIFT_FIELD: &str = "run";

/// The shift or the agent that worked a session line, whichever layout wrote it.
#[must_use]
pub fn shift_of(line: &str) -> &str {
    Some(extra(line, SHIFT_FIELD))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| extra(line, EARLIER_SHIFT_FIELD))
}

/// Every Cursor turn a session line carries.
#[must_use]
pub fn turns(line: &str) -> Vec<&str> {
    fields(line)
        .into_iter()
        .skip(7)
        .filter_map(|f| f.strip_prefix("turn="))
        .collect()
}

/// A turn's encoded items as a person reads them: `P02, P03`.
#[must_use]
pub fn items_words(items: &str) -> String {
    items
        .split(';')
        .filter(|i| !i.is_empty())
        .map(dec)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether a figure counts as measured: digits only.
#[must_use]
pub fn is_count(value: &str) -> bool {
    is_digits(value)
}

/// How a recorded Codex session id stands for resuming the same thread: `resumable`, `missing`,
/// `malformed` (it holds a character a command line would read), or `unsupported`.
#[must_use]
pub fn codex_identity_kind(id: &str) -> &'static str {
    if id.is_empty() {
        return "missing";
    }
    if id
        .chars()
        .any(|c| c.is_whitespace() || "/\\$`;|&<>*".contains(c))
    {
        return "malformed";
    }
    let prefixed = [
        "thread_", "conv_", "chatgpt-", "rollout-", "task_", "scratch_",
    ]
    .iter()
    .any(|p| id.starts_with(p));
    if prefixed || id == "local" || id == "unknown" {
        return "unsupported";
    }
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    let parts: Vec<&str> = id.split('-').collect();
    let uuid = parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(n, p)| p.len() == *n && hex(p));
    if uuid || (id.len() >= 32 && hex(id)) {
        "resumable"
    } else {
        "unsupported"
    }
}
