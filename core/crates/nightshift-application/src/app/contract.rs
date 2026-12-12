//! The app's contract: the paths, statuses, auth names, error codes and choices the UI and the
//! server both use. `app/contracts/*.ts` is its one source; the server compiles those files in and
//! reads their constants:
//!
//! - a table, `export const NAME = { key: "value", other: 201, ref: OTHER.key } as const`, on one
//!   line or many, typed or `as const`;
//! - a list, `export const NAME = ["a", "b"] as const`;
//! - a number, `export const NAME = 15 * 1024 * 1024`;
//! - a pattern, `export const NAME = /^#[0-9a-f]{6}$/`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

/// The contract files, compiled in.
const FILES: [&str; 8] = [
    include_str!("../../../../../app/contracts/api.ts"),
    include_str!("../../../../../app/contracts/chat.ts"),
    include_str!("../../../../../app/contracts/events.ts"),
    include_str!("../../../../../app/contracts/projects.ts"),
    include_str!("../../../../../app/contracts/runs.ts"),
    include_str!("../../../../../app/contracts/plans.ts"),
    include_str!("../../../../../app/contracts/settings.ts"),
    include_str!("../../../../../app/contracts/schedules.ts"),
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
}

/// The text without its comments: a block comment that opens a line, and a line comment after
/// whitespace or a separator, so `http://` inside a string stays.
fn without_comments(text: &str) -> String {
    let block = Regex::new(r"(?ms)^\s*/\*.*?\*/").expect("compiles");
    let line = Regex::new(r"(?m)(^|[\s,;{])//.*$").expect("compiles");
    line.replace_all(&block.replace_all(text, ""), "$1")
        .into_owned()
}

static CONTRACT: LazyLock<Contract> = LazyLock::new(|| {
    let table = Regex::new(
        r"(?s)export const ([A-Z_]+)(?::\s*[A-Za-z]+)?\s*=\s*\{(.*?)\}(?:\s*as const)?;",
    )
    .expect("compiles");
    let entry = Regex::new(
        r#"([A-Za-z]+):\s*(?:"([^"]*)"|([0-9][0-9_]*)|([A-Z_]+)\.([A-Za-z]+)|\([^)]*\)\s*=>\s*`([^`]*)`)\s*(?:,|$)"#,
    )
    .expect("compiles");
    let list =
        Regex::new(r"(?s)export const ([A-Z_]+)\s*=\s*\[([^\]]*)\]\s*as const;").expect("compiles");
    let item = Regex::new(r#""([^"]*)""#).expect("compiles");
    let number = Regex::new(r"export const ([A-Z_]+)\s*=\s*([0-9_]+(?:\s*\*\s*[0-9_]+)*);")
        .expect("compiles");
    let pattern = Regex::new(r"(?m)export const ([A-Z_]+)\s*=\s*/(.+)/;$").expect("compiles");
    let hole = Regex::new(r"\$\{[^}]*\}").expect("compiles");
    let mut out = Contract::default();
    let mut references = Vec::new();
    for text in FILES.map(without_comments) {
        for t in table.captures_iter(&text) {
            let entries = out.tables.entry(t[1].to_owned()).or_default();
            for e in entry.captures_iter(&t[2]) {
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

/// The parts of `path` that fill the holes of the contract's path template `table.key`, decoded;
/// `None` when the path is not of that template. A hole takes one path segment, never a `/`.
///
/// # Panics
/// The contract holds no such template.
#[must_use]
pub fn path_match(table: &str, key: &str, path: &str) -> Option<Vec<String>> {
    let template = value(table, key);
    let parts: Vec<&str> = template.split(HOLE).collect();
    let mut rest = path.strip_prefix(parts[0])?;
    let mut holes = Vec::new();
    for literal in &parts[1..] {
        let end = if literal.is_empty() {
            rest.len()
        } else {
            rest.find(literal)?
        };
        let raw = &rest[..end];
        if raw.is_empty() || raw.contains('/') {
            return None;
        }
        holes.push(nightshift_domain::url_text::percent_decoded(raw)?);
        rest = &rest[end + literal.len()..];
    }
    rest.is_empty().then_some(holes)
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
    fn the_server_reads_its_names_from_the_app_contract() {
        assert_eq!(value("AUTH", "queryParam"), "key");
        assert_eq!(value("AUTH", "cookieName"), "nightshift_key");
        assert_eq!(value("AUTH", "headerName"), "x-nightshift-key");
        assert_eq!(value("API_PATHS", "projects"), "/api/projects");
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
        assert_eq!(value("CHAT_PATHS", "mcpPrefix"), "/api/mcp/");
        assert_eq!(
            value("CHAT_PATHS", "messages"),
            "/api/chat/sessions/{}/messages"
        );
        assert_eq!(
            super::path_match(
                "CHAT_PATHS",
                "messages",
                "/api/chat/sessions/a%20b/messages"
            ),
            Some(vec!["a b".to_owned()])
        );
        assert_eq!(
            super::path_match("CHAT_PATHS", "session", "/api/chat/sessions/a/messages"),
            None
        );
        assert_eq!(
            super::path_match("CHAT_PATHS", "session", "/api/chat/sessions/"),
            None
        );
        assert_eq!(
            super::without_comments("a: \"http://x\", // note\n"),
            "a: \"http://x\", \n"
        );
        assert!(!super::pattern("HEX_COLOR").is_match("#A0B1C2"));
    }
}
