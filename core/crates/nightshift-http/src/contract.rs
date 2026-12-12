//! The app's HTTP contract, read from the files the UI reads it from (`app/contracts/*.ts`), so
//! every path, status, auth name and error code has one source. Each `export const NAME = { key:
//! "value", key: 201 } as const` table is read once, at start.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

/// The contract files the server reads, compiled in.
const FILES: [&str; 8] = [
    include_str!("../../../../app/contracts/api.ts"),
    include_str!("../../../../app/contracts/chat.ts"),
    include_str!("../../../../app/contracts/events.ts"),
    include_str!("../../../../app/contracts/projects.ts"),
    include_str!("../../../../app/contracts/runs.ts"),
    include_str!("../../../../app/contracts/plans.ts"),
    include_str!("../../../../app/contracts/settings.ts"),
    include_str!("../../../../app/contracts/schedules.ts"),
];

/// `(table, key)` to the value, a string or a number as the contract writes it.
static TABLES: LazyLock<BTreeMap<(String, String), String>> = LazyLock::new(|| {
    let table = Regex::new(r"(?s)export const ([A-Z_]+) = \{(.*?)\} as const").expect("compiles");
    let entry = Regex::new(r#"(?m)^\s*([A-Za-z]+):\s*(?:"([^"]*)"|([0-9]+)),?\s*(?://.*)?$"#)
        .expect("compiles");
    let mut out = BTreeMap::new();
    for text in FILES {
        for t in table.captures_iter(text) {
            for e in entry.captures_iter(&t[2]) {
                let value = e.get(2).or_else(|| e.get(3)).map_or("", |m| m.as_str());
                out.insert((t[1].to_owned(), e[1].to_owned()), value.to_owned());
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
    TABLES.get(&(table.to_owned(), key.to_owned())).map_or_else(
        || panic!("the app contract has no {table}.{key}"),
        String::as_str,
    )
}

/// The contract's `table.key` as an HTTP status.
///
/// # Panics
/// The contract holds no such status, or not as a number.
#[must_use]
pub fn status(key: &str) -> u16 {
    value("HTTP_STATUS", key)
        .parse()
        .unwrap_or_else(|_| panic!("HTTP_STATUS.{key} is not a number"))
}

/// An error code the server answers with.
#[must_use]
pub fn error(key: &str) -> &'static str {
    value("ERROR_CODES", key)
}

#[cfg(test)]
mod tests {
    use super::{error, status, value};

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
}
