//! The app's contract: the paths, statuses, auth names, error codes and choices the UI and the
//! server both use. `app/contracts/*.ts` is its one source; the server compiles those files in and
//! reads their constants:
//!
//! - a table, `export const NAME = { key: "value", "a.key": "value", other: 201, ref: OTHER.key } as const`,
//!   on one line or many, typed or `as const`;
//! - a list, `export const NAME = ["a", "b"] as const`;
//! - a number, `export const NAME = 15 * 1024 * 1024`;
//! - a pattern, `export const NAME = /^#[0-9a-f]{6}$/`;
//! - a text, `export const NAME = "/api/…" as const`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

/// The contract files, compiled in, by name in name order.
const FILES: [(&str, &str); 36] = [
    (
        "agent-sessions.ts",
        include_str!("../../../../../app/contracts/agent-sessions.ts"),
    ),
    (
        "agents.ts",
        include_str!("../../../../../app/contracts/agents.ts"),
    ),
    (
        "alerts.ts",
        include_str!("../../../../../app/contracts/alerts.ts"),
    ),
    (
        "api.ts",
        include_str!("../../../../../app/contracts/api.ts"),
    ),
    (
        "argument-problem.ts",
        include_str!("../../../../../app/contracts/argument-problem.ts"),
    ),
    (
        "attestation.ts",
        include_str!("../../../../../app/contracts/attestation.ts"),
    ),
    (
        "board.ts",
        include_str!("../../../../../app/contracts/board.ts"),
    ),
    (
        "catalog.ts",
        include_str!("../../../../../app/contracts/catalog.ts"),
    ),
    (
        "catalogs.ts",
        include_str!("../../../../../app/contracts/catalogs.ts"),
    ),
    (
        "characters.ts",
        include_str!("../../../../../app/contracts/characters.ts"),
    ),
    (
        "chat.ts",
        include_str!("../../../../../app/contracts/chat.ts"),
    ),
    (
        "computer-use.ts",
        include_str!("../../../../../app/contracts/computer-use.ts"),
    ),
    (
        "control-room.ts",
        include_str!("../../../../../app/contracts/control-room.ts"),
    ),
    (
        "council.ts",
        include_str!("../../../../../app/contracts/council.ts"),
    ),
    (
        "delegation.ts",
        include_str!("../../../../../app/contracts/delegation.ts"),
    ),
    (
        "drafts.ts",
        include_str!("../../../../../app/contracts/drafts.ts"),
    ),
    (
        "events.ts",
        include_str!("../../../../../app/contracts/events.ts"),
    ),
    (
        "findings.ts",
        include_str!("../../../../../app/contracts/findings.ts"),
    ),
    (
        "health.ts",
        include_str!("../../../../../app/contracts/health.ts"),
    ),
    (
        "history.ts",
        include_str!("../../../../../app/contracts/history.ts"),
    ),
    (
        "model-windows.ts",
        include_str!("../../../../../app/contracts/model-windows.ts"),
    ),
    (
        "plans.ts",
        include_str!("../../../../../app/contracts/plans.ts"),
    ),
    (
        "plugin.ts",
        include_str!("../../../../../app/contracts/plugin.ts"),
    ),
    (
        "projects.ts",
        include_str!("../../../../../app/contracts/projects.ts"),
    ),
    (
        "punch-list.ts",
        include_str!("../../../../../app/contracts/punch-list.ts"),
    ),
    (
        "removal.ts",
        include_str!("../../../../../app/contracts/removal.ts"),
    ),
    (
        "schedules.ts",
        include_str!("../../../../../app/contracts/schedules.ts"),
    ),
    (
        "settings.ts",
        include_str!("../../../../../app/contracts/settings.ts"),
    ),
    (
        "sharing.ts",
        include_str!("../../../../../app/contracts/sharing.ts"),
    ),
    (
        "shifts.ts",
        include_str!("../../../../../app/contracts/shifts.ts"),
    ),
    (
        "skills.ts",
        include_str!("../../../../../app/contracts/skills.ts"),
    ),
    (
        "start.ts",
        include_str!("../../../../../app/contracts/start.ts"),
    ),
    (
        "templates.ts",
        include_str!("../../../../../app/contracts/templates.ts"),
    ),
    (
        "timeline.ts",
        include_str!("../../../../../app/contracts/timeline.ts"),
    ),
    (
        "told.ts",
        include_str!("../../../../../app/contracts/told.ts"),
    ),
    (
        "updates.ts",
        include_str!("../../../../../app/contracts/updates.ts"),
    ),
];

/// How a path template's hole reads: `/api/chat/sessions/{}/messages`.
const HOLE: &str = "{}";

/// Everything the contract names.
#[derive(Default)]
struct Contract {
    /// Each table's entries, in the order the contract writes them.
    tables: BTreeMap<String, Vec<(String, String)>>,
    lists: BTreeMap<String, Vec<String>>,
    numbers: BTreeMap<String, u64>,
    patterns: BTreeMap<String, Regex>,
    texts: BTreeMap<String, String>,
}

/// The contract file's text with each line ending read as `\n`, whatever line endings the checkout
/// it was compiled from wrote.
fn as_lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The text without its comments: a block comment that opens a line, and a line comment after
/// whitespace or a separator, so `http://` inside a string stays.
fn without_comments(text: &str) -> String {
    let block = Regex::new(r"(?ms)^\s*/\*.*?\*/").expect("compiles");
    let line = Regex::new(r"(?m)(^|[\s,;{])//.*$").expect("compiles");
    line.replace_all(&block.replace_all(text, ""), "$1")
        .into_owned()
}

/// Where the text quoted from `at` ends: just past its closing quote.
fn past_quote(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut i = at + 1;
    while i < bytes.len() && bytes[i] != quote {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}

/// The index of the `}` that closes the `{` at `open`, quoted text skipped.
fn closing_brace(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut i) = (0_usize, open);
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'`' | b'\'' => {
                i = past_quote(bytes, i);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// A table's body as `key: value` pieces, one a top-level entry; a nested object's entries come
/// out as `outer.key: value`.
fn flatten(prefix: &str, body: &str, out: &mut Vec<String>) {
    let bytes = body.as_bytes();
    let (mut start, mut i, mut depth) = (0, 0, 0_usize);
    let mut pieces = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'`' | b'\'' => {
                i = past_quote(bytes, i);
                continue;
            }
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                pieces.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    pieces.push(&body[start.min(body.len())..]);
    for piece in pieces.into_iter().map(str::trim).filter(|p| !p.is_empty()) {
        let Some((key, value)) = piece.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim().trim_matches('"'), value.trim());
        if value.starts_with('{') && value.ends_with('}') {
            flatten(&format!("{prefix}{key}."), &value[1..value.len() - 1], out);
        } else {
            out.push(format!("{prefix}{key}: {value}"));
        }
    }
}

static CONTRACT: LazyLock<Contract> = LazyLock::new(|| {
    let table = Regex::new(r"export const ([A-Z_]+)\s*(?::[^=]*)?=\s*\{").expect("compiles");
    let entry = Regex::new(
        r#"(?s)^([A-Za-z][A-Za-z0-9.-]*):\s*(?:"([^"]*)"|([0-9][0-9_]*)|([A-Z_]+)\.([A-Za-z]+)|\([^)]*\)\s*=>\s*`([^`]*)`)$"#,
    )
    .expect("compiles");
    let list =
        Regex::new(r"(?s)export const ([A-Z_]+)\s*=\s*\[([^\]]*)\]\s*as const;").expect("compiles");
    let item = Regex::new(r#""([^"]*)""#).expect("compiles");
    let number = Regex::new(r"export const ([A-Z_]+)\s*=\s*([0-9_]+(?:\s*\*\s*[0-9_]+)*);")
        .expect("compiles");
    let pattern = Regex::new(r"(?m)export const ([A-Z_]+)\s*=\s*/(.+)/;$").expect("compiles");
    let hole = Regex::new(r"\$\{[^}]*\}").expect("compiles");
    let lone = Regex::new(r#"(?m)export const ([A-Z_]+)\s*=\s*"([^"]*)"(?:\s*as const)?;$"#)
        .expect("compiles");
    let mut out = Contract::default();
    let mut references = Vec::new();
    for text in FILES.map(|(_, text)| without_comments(&as_lf(text))) {
        for t in table.captures_iter(&text) {
            let open = t.get(0).map_or(0, |m| m.end() - 1);
            let Some(close) = closing_brace(&text, open) else {
                continue;
            };
            let mut pieces = Vec::new();
            flatten("", &text[open + 1..close], &mut pieces);
            let entries = out.tables.entry(t[1].to_owned()).or_default();
            for piece in pieces {
                let Some(e) = entry.captures(&piece) else {
                    continue;
                };
                if let (Some(to), Some(key)) = (e.get(4), e.get(5)) {
                    references.push((
                        t[1].to_owned(),
                        e[1].to_owned(),
                        to.as_str().to_owned(),
                        key.as_str().to_owned(),
                    ));
                    entries.push((e[1].to_owned(), String::new()));
                } else if let Some(template) = e.get(6) {
                    entries.push((
                        e[1].to_owned(),
                        hole.replace_all(template.as_str(), HOLE).into_owned(),
                    ));
                } else {
                    let value = e.get(2).map_or_else(
                        || {
                            e.get(3)
                                .map_or_else(String::new, |n| n.as_str().replace('_', ""))
                        },
                        |text| text.as_str().to_owned(),
                    );
                    entries.push((e[1].to_owned(), value));
                }
            }
        }
        for l in list.captures_iter(&text) {
            out.lists.insert(
                l[1].to_owned(),
                item.captures_iter(&l[2]).map(|i| i[1].to_owned()).collect(),
            );
        }
        for t in lone.captures_iter(&text) {
            out.texts.insert(t[1].to_owned(), t[2].to_owned());
        }
        for p in pattern.captures_iter(&text) {
            let compiled = Regex::new(&p[2])
                .unwrap_or_else(|e| panic!("the app contract's {} is not a pattern: {e}", &p[1]));
            out.patterns.insert(p[1].to_owned(), compiled);
        }
        for n in number.captures_iter(&text) {
            let product = n[2]
                .split('*')
                .map(|f| f.trim().replace('_', "").parse::<u64>().expect("digits"))
                .product();
            out.numbers.insert(n[1].to_owned(), product);
        }
    }
    for (table, key, to, to_key) in references {
        let resolved = out
            .tables
            .get(&to)
            .and_then(|t| t.iter().find(|(k, _)| *k == to_key))
            .map(|(_, v)| v.clone());
        if let (Some(v), Some(t)) = (resolved, out.tables.get_mut(&table)) {
            if let Some(slot) = t.iter_mut().find(|(k, _)| *k == key) {
                slot.1 = v;
            }
        }
    }
    out
});

/// The contract's digest: SHA-256 over each file's name, a line break and its text with `\n` line
/// endings, in name order.
/// The app's screens are built with the digest of the contract they were built against.
#[must_use]
pub fn digest() -> String {
    let mut all = Vec::new();
    for (name, text) in FILES {
        all.extend_from_slice(name.as_bytes());
        all.push(b'\n');
        all.extend_from_slice(as_lf(text).as_bytes());
    }
    nightshift_domain::digest::sha256_hex(&all)
}

/// The contract's `table.key`.
///
/// # Panics
/// The contract holds no such key: a defect of the server, which its tests catch for every key it
/// reads.
#[must_use]
pub fn value(table: &str, key: &str) -> &'static str {
    CONTRACT
        .tables
        .get(table)
        .and_then(|t| t.iter().find(|(k, _)| k == key))
        .map_or_else(
            || panic!("the app contract has no {table}.{key}"),
            |(_, v)| v.as_str(),
        )
}

/// The contract's `table.key` as a number.
///
/// # Panics
/// The contract holds no such key, or not as a number.
#[must_use]
pub fn number_in(table: &str, key: &str) -> u64 {
    value(table, key)
        .parse()
        .unwrap_or_else(|_| panic!("{table}.{key} is not a number"))
}

/// Every value of a table, in the contract's order: the choices of a setting, say.
///
/// # Panics
/// The contract holds no such table.
#[must_use]
pub fn values(table: &str) -> Vec<&'static str> {
    CONTRACT
        .tables
        .get(table)
        .unwrap_or_else(|| panic!("the app contract has no table {table}"))
        .iter()
        .map(|(_, v)| v.as_str())
        .collect()
}

/// Every `(key, value)` of a table, in the contract's order.
///
/// # Panics
/// The contract holds no such table.
#[must_use]
pub fn entries(table: &str) -> Vec<(&'static str, &'static str)> {
    CONTRACT
        .tables
        .get(table)
        .unwrap_or_else(|| panic!("the app contract has no table {table}"))
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

/// What `name` is called now, when the contract's `table` of earlier names holds it.
///
/// # Panics
/// The contract holds no such table.
#[must_use]
pub fn replaced(table: &str, name: &str) -> Option<&'static str> {
    entries(table)
        .into_iter()
        .find(|(earlier, _)| *earlier == name)
        .map(|(_, now)| now)
}

/// A list the contract names, in its order.
///
/// # Panics
/// The contract holds no such list.
#[must_use]
pub fn list(name: &str) -> &'static [String] {
    CONTRACT
        .lists
        .get(name)
        .unwrap_or_else(|| panic!("the app contract has no list {name}"))
}

/// A number the contract names.
///
/// # Panics
/// The contract holds no such number.
#[must_use]
pub fn number(name: &str) -> u64 {
    *CONTRACT
        .numbers
        .get(name)
        .unwrap_or_else(|| panic!("the app contract has no number {name}"))
}

/// A text the contract names on its own.
///
/// # Panics
/// The contract holds no such text.
#[must_use]
pub fn text(name: &str) -> &'static str {
    CONTRACT
        .texts
        .get(name)
        .unwrap_or_else(|| panic!("the app contract has no text {name}"))
}

/// The parts of `path` that fill the holes of the path template, each decoded; `None` when the
/// path is not of that template. A hole, `{}` or `:name`, takes one whole segment; a last `*`
/// takes the rest of the path, one or more segments.
#[must_use]
pub fn path_match(template: &str, path: &str) -> Option<Vec<String>> {
    let template: Vec<&str> = template.split('/').collect();
    let given: Vec<&str> = path.split('/').collect();
    let mut holes = Vec::new();
    for (i, part) in template.iter().enumerate() {
        if *part == "*" && i == template.len() - 1 {
            let rest = given
                .get(i..)
                .filter(|r| !r.is_empty() && r.iter().all(|s| !s.is_empty()))?;
            holes.push(nightshift_domain::url_text::percent_decoded(
                &rest.join("/"),
            )?);
            return Some(holes);
        }
        let seg = given.get(i)?;
        if *part == HOLE || part.starts_with(':') {
            if seg.is_empty() {
                return None;
            }
            holes.push(nightshift_domain::url_text::percent_decoded(seg)?);
        } else if part != seg {
            return None;
        }
    }
    (given.len() == template.len()).then_some(holes)
}

/// A pattern the contract names.
///
/// # Panics
/// The contract holds no such pattern.
#[must_use]
pub fn pattern(name: &str) -> &'static Regex {
    CONTRACT
        .patterns
        .get(name)
        .unwrap_or_else(|| panic!("the app contract has no pattern {name}"))
}

/// The contract's `table.key` as an HTTP status.
///
/// # Panics
/// The contract holds no such status, or not as a number.
#[must_use]
pub fn status(key: &str) -> u16 {
    u16::try_from(number_in("HTTP_STATUS", key))
        .unwrap_or_else(|_| panic!("HTTP_STATUS.{key} is not a status"))
}

/// An error code the server answers with.
#[must_use]
pub fn error(key: &str) -> &'static str {
    value("ERROR_CODES", key)
}

#[cfg(test)]
mod tests {
    use super::{error, list, number, number_in, status, value, values};

    #[test]
    fn every_contract_file_is_compiled_in() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../app/contracts");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .expect("the contract folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|n| {
                super::super::records::has_extension(n, "ts")
                    && !n.to_ascii_lowercase().ends_with(".test.ts")
            })
            .collect();
        on_disk.sort();
        let compiled: Vec<&str> = super::FILES.iter().map(|(n, _)| *n).collect();
        assert_eq!(compiled, on_disk);
    }

    #[test]
    fn the_server_reads_its_names_from_the_app_contract() {
        assert_eq!(value("AUTH", "codeParam"), "code");
        assert_eq!(value("AUTH", "headerName"), "x-nightshift-key");
        assert_eq!(value("API_PATHS", "projects"), "/api/projects");
        assert_eq!(
            value("HEALTH_PATHS", "problemReports"),
            "/api/projects/:projectId/problem-reports"
        );
        assert_eq!(
            super::path_match(
                value("HEALTH_PATHS", "problemReports"),
                "/api/projects/p1/problem-reports"
            ),
            Some(vec!["p1".to_owned()])
        );
        assert_eq!(super::number("PROBLEM_REPORT_FIELD_MAX"), 20_000);
        assert_eq!(status("forbidden"), 403);
        assert_eq!(error("forbiddenOrigin"), "forbidden-origin");
        for key in ["add", "remove", "found", "folders"] {
            assert!(value("PROJECT_PATHS", key).starts_with("/api/projects/"));
        }
    }

    #[test]
    fn one_line_tables_lists_numbers_and_references_read_whole() {
        assert_eq!(values("THEME_MODES"), ["light", "dark", "system"]);
        assert_eq!(number_in("TEXT_SCALE", "max"), 150);
        assert_eq!(
            list("BACKGROUND_IMAGE_TYPES"),
            ["image/webp", "image/png", "image/jpeg"]
        );
        assert_eq!(number("BACKGROUND_MAX_BYTES"), 15 * 1024 * 1024);
        assert_eq!(value("DEFAULT_ASSISTANT_PLACE", "inline"), "end");
        assert_eq!(number_in("DEFAULT_ASSISTANT_PLACE", "blockOffset"), 20);
        assert!(list("NAMED_COLORS").iter().any(|c| c == "indigo"));
        assert!(super::pattern("HEX_COLOR").is_match("#a0b1c2"));
        assert_eq!(value("CONNECTION_IDS", "apiKey"), "api-key");
        // A key may hold a digit.
        assert_eq!(value("RECEIPT_CLIP_TYPES", "mp4"), "video/mp4");
        assert_eq!(
            super::text("TIMELINE_PATH"),
            "/api/projects/:projectId/shifts/:shiftId/timeline"
        );
        assert_eq!(
            super::text("COMPUTER_USE_PATH"),
            "/api/projects/:projectId/shifts/:shiftId/computer-use"
        );
        assert_eq!(
            super::text("PROJECT_COMPUTER_USE_PATH"),
            "/api/projects/:projectId/computer-use"
        );
        assert_eq!(value("CHAT_PATHS", "mcpPrefix"), "/api/mcp/");
        assert_eq!(
            value("CHAT_PATHS", "messages"),
            "/api/chat/sessions/{}/messages"
        );
        assert_eq!(
            super::path_match(
                value("CHAT_PATHS", "messages"),
                "/api/chat/sessions/a%20b/messages"
            ),
            Some(vec!["a b".to_owned()])
        );
        assert_eq!(
            super::path_match(
                value("CHAT_PATHS", "session"),
                "/api/chat/sessions/a/messages"
            ),
            None
        );
        assert_eq!(
            super::path_match(value("CHAT_PATHS", "session"), "/api/chat/sessions/"),
            None
        );
        assert_eq!(
            super::without_comments("a: \"http://x\", // note\n"),
            "a: \"http://x\", \n"
        );
        assert!(!super::pattern("HEX_COLOR").is_match("#A0B1C2"));
    }

    #[test]
    fn a_path_fills_a_templates_holes_and_a_star_takes_the_rest() {
        let image = value("SHIFT_PATHS", "image");
        assert_eq!(
            super::path_match(image, "/api/projects/p/shifts/r/images/a/b.svg"),
            Some(vec!["p".to_owned(), "r".to_owned(), "a/b.svg".to_owned()])
        );
        assert_eq!(
            super::path_match(image, "/api/projects/p/shifts/r/images/"),
            None
        );
        assert_eq!(
            super::path_match(
                value("SHIFT_PATHS", "shift"),
                "/api/projects/p/shifts/2026-11-18~x"
            ),
            Some(vec!["p".to_owned(), "2026-11-18~x".to_owned()])
        );
        assert_eq!(
            super::path_match(value("SHIFT_PATHS", "shift"), "/api/projects/p/shifts/r/x"),
            None
        );
    }
}
