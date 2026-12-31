//! Passwords, keys and tokens in a text: where each one is, of what kind and on which line, and
//! the same text with each replaced by `…`. The owner's patterns add to Nightshift's own list or
//! keep a match that only looks like a secret.

use std::sync::LazyLock;

use regex::Regex;

/// What stands where a secret was.
pub const LEFT_OUT: &str = "…";

/// Take passwords and keys out of shared records.
pub const TAKE_OUT: &str = "takeOutSecrets";
/// Use Nightshift's own list of passwords and keys.
pub const OWN_LIST: &str = "useOwnSecretList";
/// Patterns for other secrets to take out.
pub const ALSO: &str = "alsoTakeOutSecrets";
/// Patterns for text that stays although it looks like a secret.
pub const NEVER: &str = "neverTakeOutSecrets";

/// A password written as a name and a value.
pub const PASSWORD: &str = "password";
/// A key, a private key, or a value that has the shape of one.
pub const KEY: &str = "key";
/// A token, a bearer, or a digest that has the shape of one.
pub const TOKEN: &str = "token";
/// The value of a header that carries credentials.
pub const HEADER: &str = "header";
/// The user and password in a URL.
pub const URL: &str = "url";
/// A match of one of the owner's own patterns.
pub const PATTERN: &str = "pattern";
/// A long run of letters and digits that has the shape of a key.
pub const RANDOM: &str = "random";

/// A conversation's id as its host gives it.
pub const UUID: &str = "[0-9A-Fa-f]{8}-(?:[0-9A-Fa-f]{4}-){3}[0-9A-Fa-f]{12}";

/// How secrets are looked for in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// Whether anything is taken out.
    pub take_out: bool,
    /// Whether Nightshift's own list is used.
    pub own_list: bool,
    /// Patterns for other secrets. Empty adds none.
    pub also: String,
    /// Patterns for text that stays although it looks like a secret. Empty keeps none extra.
    pub never: String,
    /// Whether every long run of letters and digits counts, a file name or a commit number too, and
    /// every value of a name such as `key`. Off, only what has the shape of a key does.
    pub any_run: bool,
}

impl Look {
    /// Nightshift's own list, with no pattern of the owner's, taking out rather too much than too
    /// little: what a recorded command and a problem report use.
    #[must_use]
    pub fn always() -> Self {
        Self {
            take_out: true,
            own_list: true,
            also: String::new(),
            never: String::new(),
            any_run: true,
        }
    }

    /// The look the four sharing settings describe.
    #[must_use]
    pub fn of(take_out: bool, own_list: bool, also: String, never: String) -> Self {
        Self {
            take_out,
            own_list,
            also,
            never,
            any_run: false,
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::always()
    }
}

/// One secret in a text. The value itself is not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What kind of secret it is.
    pub kind: &'static str,
    /// The line it starts on, counting from 1.
    pub line: usize,
    /// Where the secret itself starts, in bytes.
    pub start: usize,
    /// Where the secret itself ends, in bytes.
    pub end: usize,
    /// Where a problem report starts replacing: the name of an assignment, or `start`.
    pub wide_start: usize,
}

/// The line of a find until all of them are known and numbered.
const UNNUMBERED: usize = 0;

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|\z)",
    )
    .expect("the private-key pattern compiles")
});
static HEADER_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)((?:authorization|x-api-key|x-auth-token|cookie|proxy-authorization)\s*:\s*)[^"'\n]+"#,
    )
    .expect("the header pattern compiles")
});
static BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?-u:\b)(?:bearer|basic)\s+([A-Za-z0-9._\-+/=]{6,})")
        .expect("the bearer pattern compiles")
});
static URL_USER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([a-z][a-z0-9+.-]*://)([^/\s@]+)@").expect("the URL user pattern compiles")
});
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)([\w\-]*(?:key|token|password|passwd|secret)["']?(?:\s|%20)*(?:[=:]|%3[ADad])(?:\s|%20)*)("[^"\n]*"|'[^'\n]*'|[^\s'"<]+)"#,
    )
    .expect("the assignment pattern compiles")
});
static SECRET_FLAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:^|[\s"'`(\[])(--?[a-z0-9-]*(?:token|password|passwd|secret|api-?key|apikey|auth|credential|bearer|key)[a-z0-9-]*)(=|[ \t]+)("[^"]*"|'[^']*'|[^\s;&|]+)"#,
    )
    .expect("the secret-flag pattern compiles")
});
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:(?-u:\b)|%[0-9A-Fa-f]{2})(sk-[A-Za-z0-9_\-]{8,}|gh[a-z]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[A-Za-z0-9\-]{10,}|AKIA[A-Z0-9]{16}|AIza[A-Za-z0-9_\-]{20,}|eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9._\-]+)",
    )
    .expect("the key-prefix pattern compiles")
});
static TOKEN_SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:(?-u:\b)|%[0-9A-Fa-f]{2})(sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,})",
    )
    .expect("the token-shape pattern compiles")
});
static TOKEN_RUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(?:[A-Fa-f0-9]{40,}|[A-Za-z0-9+/_-]{48,}={0,2})")
        .expect("the token-run pattern compiles")
});
static RANDOM_SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9+/_\-]{32,}={0,2}").expect("the random pattern compiles")
});
static UUID_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!("^(?:{UUID})$")).expect("the conversation-id pattern compiles")
});

/// Whether `pattern` is one the finder can read. Empty is fine.
///
/// # Errors
/// The pattern cannot be read; the message names it.
pub fn pattern_ok(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() {
        return Ok(());
    }
    Regex::new(pattern)
        .map(|_| ())
        .map_err(|_| format!("cannot be read as a pattern: {pattern}"))
}

/// Every secret in `text` under `look`, each with its kind and line, never its value.
///
/// # Errors
/// A pattern of the owner's cannot be read; the message names it.
pub fn finds(text: &str, look: &Look) -> Result<Vec<Found>, String> {
    if !look.take_out {
        return Ok(Vec::new());
    }
    let also = compiled(ALSO, &look.also)?;
    let never = compiled(NEVER, &look.never)?;
    let mut found = Vec::new();
    if look.own_list {
        own_list(text, look.any_run, &mut found);
    }
    if let Some(pattern) = also {
        for hit in pattern.find_iter(text) {
            push(
                &mut found,
                Found {
                    kind: PATTERN,
                    line: UNNUMBERED,
                    start: hit.start(),
                    end: hit.end(),
                    wide_start: hit.start(),
                },
            );
        }
    }
    if look.own_list {
        random(text, look.any_run, &mut found);
    }
    if let Some(pattern) = never {
        found.retain(|one| {
            !pattern
                .find_iter(text)
                .any(|kept| kept.start() < one.end && one.start < kept.end())
        });
    }
    found.sort_by_key(|one| one.start);
    number_lines(text, &mut found);
    Ok(found)
}

/// `text` with each find's secret replaced by `…`.
#[must_use]
pub fn taken_out(text: &str, found: &[Found]) -> String {
    replace(text, found, LEFT_OUT, false)
}

/// `text` with each find replaced by `mark`, from the name of an assignment when there is one.
#[must_use]
pub fn hidden(text: &str, found: &[Found], mark: &str) -> String {
    replace(text, found, mark, true)
}

fn compiled(name: &str, pattern: &str) -> Result<Option<Regex>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    Regex::new(pattern)
        .map(Some)
        .map_err(|_| format!("{name} cannot be read as a pattern: {pattern}"))
}

fn own_list(text: &str, any_run: bool, found: &mut Vec<Found>) {
    for hit in PRIVATE_KEY.find_iter(text) {
        push_span(found, text, KEY, hit.start(), hit.end(), hit.start());
    }
    for caps in HEADER_VALUE.captures_iter(text) {
        let whole = caps.get(0).expect("a match");
        let prefix = caps.get(1).expect("the header name");
        push_span(found, text, HEADER, prefix.end(), whole.end(), prefix.end());
    }
    for caps in BEARER.captures_iter(text) {
        let whole = caps.get(0).expect("a match");
        let token = caps.get(1).expect("the token");
        push_span(
            found,
            text,
            TOKEN,
            token.start(),
            token.end(),
            whole.start(),
        );
    }
    for caps in URL_USER.captures_iter(text) {
        let user = caps.get(2).expect("the user");
        push_span(found, text, URL, user.start(), user.end(), user.start());
    }
    for caps in ASSIGNED.captures_iter(text) {
        let whole = caps.get(0).expect("a match");
        let value = caps.get(2).expect("the value");
        let name = caps.get(1).expect("the name").as_str();
        push_named(found, text, any_run, (name, whole.start()), &value);
    }
    for caps in SECRET_FLAG.captures_iter(text) {
        let flag = caps.get(1).expect("the flag");
        let value = caps.get(3).expect("the value");
        push_named(found, text, any_run, (flag.as_str(), flag.start()), &value);
    }
    for hit in PREFIX.captures_iter(text).filter_map(|caps| caps.get(1)) {
        push_span(
            found,
            text,
            prefix_kind(hit.as_str()),
            hit.start(),
            hit.end(),
            hit.start(),
        );
    }
    for hit in TOKEN_SHAPE
        .captures_iter(text)
        .filter_map(|caps| caps.get(1))
    {
        push_span(found, text, TOKEN, hit.start(), hit.end(), hit.start());
    }
    for hit in TOKEN_RUN
        .find_iter(text)
        .filter(|hit| any_run || looks_random(hit.as_str()))
    {
        push_span(found, text, RANDOM, hit.start(), hit.end(), hit.start());
    }
}

/// Whether `value`, given to a name such as `password` or `key`, is a secret and not a plain word: a
/// password always is, and anything else when it is as long as a key and holds a digit.
fn is_a_secret(name: &str, value: &str) -> bool {
    let value = value.trim_matches(['"', '\'']);
    assigned_kind(name) == PASSWORD
        || (value.len() >= 8 && value.contains(|c: char| c.is_ascii_digit()))
}

/// Whether `run` has a part that reads as made by chance: long, with small and capital letters and
/// more than one digit. A file name, a commit number and a digest have none.
fn looks_random(run: &str) -> bool {
    run.split(|c: char| !c.is_ascii_alphanumeric()).any(|part| {
        part.len() >= 20
            && part.contains(|c: char| c.is_ascii_lowercase())
            && part.contains(|c: char| c.is_ascii_uppercase())
            && part.chars().filter(char::is_ascii_digit).count() >= 2
    })
}

fn random(text: &str, any_run: bool, found: &mut Vec<Found>) {
    for hit in RANDOM_SHAPE.find_iter(text) {
        let value = hit.as_str();
        if UUID_ID.is_match(value) || (!any_run && !looks_random(value)) {
            continue;
        }
        if value.contains(|c: char| c.is_ascii_digit())
            && value.contains(|c: char| c.is_ascii_alphabetic())
        {
            push_span(found, text, RANDOM, hit.start(), hit.end(), hit.start());
        }
    }
}

fn assigned_kind(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    if name.contains("password") || name.contains("passwd") {
        PASSWORD
    } else if name.contains("token") {
        TOKEN
    } else {
        KEY
    }
}

fn prefix_kind(value: &str) -> &'static str {
    if value.starts_with("gh")
        || value.starts_with("github_pat_")
        || value.starts_with("xox")
        || value.starts_with("eyJ")
    {
        TOKEN
    } else {
        KEY
    }
}

/// Adds `value` when its `name` says that it is a secret; `any_run` takes it without asking.
fn push_named(
    found: &mut Vec<Found>,
    text: &str,
    any_run: bool,
    (name, wide_start): (&str, usize),
    value: &regex::Match<'_>,
) {
    if any_run || is_a_secret(name, value.as_str()) {
        push_span(
            found,
            text,
            assigned_kind(name),
            value.start(),
            value.end(),
            wide_start,
        );
    }
}

fn push_span(
    found: &mut Vec<Found>,
    text: &str,
    kind: &'static str,
    start: usize,
    end: usize,
    wide_start: usize,
) {
    if start >= end || &text[start..end] == LEFT_OUT {
        return;
    }
    push(
        found,
        Found {
            kind,
            line: UNNUMBERED,
            start,
            end,
            wide_start,
        },
    );
}

fn push(found: &mut Vec<Found>, one: Found) {
    if found
        .iter()
        .any(|kept| kept.start < one.end && one.start < kept.end)
    {
        return;
    }
    found.push(one);
}

/// Sets the line of each find, in one pass over the text: `found` is in the order of the text.
fn number_lines(text: &str, found: &mut [Found]) {
    let (mut line, mut from) = (1, 0);
    for one in found {
        line += text[from..one.start]
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        from = one.start;
        one.line = line;
    }
}

fn replace(text: &str, found: &[Found], mark: &str, wide: bool) -> String {
    let mut order: Vec<&Found> = found.iter().collect();
    order.sort_by_key(|one| std::cmp::Reverse(if wide { one.wide_start } else { one.start }));
    let mut out = text.to_owned();
    for one in order {
        let from = if wide { one.wide_start } else { one.start };
        if from <= one.end && one.end <= out.len() {
            out.replace_range(from..one.end, mark);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> String {
        format!("{}{}", "sk-", "abcdefghijklmnopqrstuv")
    }

    fn token() -> String {
        format!("{}{}", "ghp_", "abcdefghijklmnopqrstuvwxyz0123")
    }

    #[test]
    fn a_password_and_a_key_go_and_the_rest_stays() {
        let text = format!(
            "What was delivered\nThe work is done.\npassword=not-a-real-password\nkey {}\nThe rest stays.\n",
            key()
        );
        let found = finds(&text, &Look::always()).expect("the list reads");
        let next = taken_out(&text, &found);
        assert!(!next.contains("not-a-real-password"), "{next}");
        assert!(!next.contains(&key()), "{next}");
        assert!(next.contains("What was delivered"), "{next}");
        assert!(next.contains("The work is done."), "{next}");
        assert!(next.contains("The rest stays."), "{next}");
        assert!(next.contains("password="), "{next}");
    }

    #[test]
    fn a_find_names_its_kind_and_line_and_never_the_value() {
        let text = format!("one\npassword=hunter2\n{}\n", token());
        let found = finds(&text, &Look::always()).expect("the list reads");
        assert!(
            found
                .iter()
                .any(|one| one.kind == PASSWORD && one.line == 2),
            "{found:?}"
        );
        assert!(
            found.iter().any(|one| one.kind == TOKEN && one.line == 3),
            "{found:?}"
        );
        let told = format!("{found:?}");
        assert!(!told.contains("hunter2"), "{told}");
        assert!(!told.contains(&token()), "{told}");
    }

    #[test]
    fn with_the_check_off_nothing_is_found() {
        let text = format!("password=hunter2 {}", key());
        let look = Look {
            take_out: false,
            ..Look::always()
        };
        assert_eq!(finds(&text, &look).expect("off"), []);
        assert_eq!(taken_out(&text, &[]), text);
    }

    #[test]
    fn with_only_the_own_list_off_the_owners_pattern_still_matches() {
        let text = format!("keep {} and ACME-123456789012 here", key());
        let look = Look {
            take_out: true,
            own_list: false,
            also: "ACME-[0-9]{12}".to_owned(),
            never: String::new(),
            any_run: false,
        };
        let found = finds(&text, &look).expect("the pattern reads");
        let next = taken_out(&text, &found);
        assert!(next.contains(&key()), "{next}");
        assert!(!next.contains("ACME-123456789012"), "{next}");
        assert!(next.contains("keep "), "{next}");
    }

    #[test]
    fn a_never_pattern_keeps_the_text_it_matches() {
        let text = "id ACME-123456789012 stays";
        let look = Look {
            take_out: true,
            own_list: false,
            also: "ACME-[0-9]{12}".to_owned(),
            never: "ACME-123456789012".to_owned(),
            any_run: false,
        };
        let found = finds(text, &look).expect("the patterns read");
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(taken_out(text, &found), text);
    }

    #[test]
    fn a_broken_pattern_is_refused_and_named() {
        let why = finds(
            "x",
            &Look {
                also: "ACME-[0-9".to_owned(),
                ..Look::always()
            },
        )
        .expect_err("broken");
        assert!(why.contains("ACME-[0-9"), "{why}");
        assert!(why.contains("alsoTakeOutSecrets"), "{why}");
        let named = pattern_ok("ACME-[0-9").expect_err("broken");
        assert!(named.contains("ACME-[0-9"), "{named}");
        assert!(pattern_ok("").is_ok());
        assert!(pattern_ok("ACME-[0-9]{12}").is_ok());
    }

    #[test]
    fn a_problem_report_mark_takes_the_assignment_with_its_value() {
        let text = "API_TOKEN=\"two words\" left";
        let found = finds(text, &Look::always()).expect("the list reads");
        assert_eq!(hidden(text, &found, "<key>"), "<key> left");
    }

    /// What a receipt is made of stays whole: its links, the commits it names and its own words.
    #[test]
    fn a_shared_record_keeps_its_links_its_commits_and_its_words() {
        let text = "[Item](../items/28-find-out-why-the-app-looked-shut-down-and-fix-it-u1cl.md)\n\
            Commit 6a45d6953c0f4e1b2a3948576abcdef012345678, tree shifts/2026-12-29-cleanup-2026-12-28/receipts\n\
            The primary key: id. The token: budget. Run it with --token-file path.\n";
        let look = Look::of(true, true, String::new(), String::new());
        let found = finds(text, &look).expect("the list reads");
        assert_eq!(taken_out(text, &found), text, "{found:?}");
    }

    #[test]
    fn a_shared_record_loses_a_key_wherever_it_stands() {
        let look = Look::of(true, true, String::new(), String::new());
        let made = format!("{}{}", "Zq7RtB2mXw9LkP4vHs", "6NcYd8GfJ3eUaT5o");
        let coded = format!("note=key%20{}", key());
        for (text, secret) in [
            (coded, key()),
            (format!("value {made} end"), made.clone()),
            (format!("api_key={made}"), made),
            ("password: hunter\n".to_owned(), "hunter".to_owned()),
            ("password%3Dhunter%20it".to_owned(), "hunter".to_owned()),
        ] {
            let found = finds(&text, &look).expect("the list reads");
            let next = taken_out(&text, &found);
            assert!(!next.contains(&secret), "{next}");
        }
    }

    #[test]
    fn a_conversation_id_is_not_taken_for_a_secret() {
        let id = "5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f";
        let text = format!("claude --resume {id}");
        let found = finds(&text, &Look::always()).expect("the list reads");
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(taken_out(&text, &found), text);
    }
}
