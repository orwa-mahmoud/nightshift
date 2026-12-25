//! A bug report for the repository's public issue form: private names, paths, addresses and
//! keys taken out, every required field filled, and the form's address kept within GitHub's
//! length.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::url_text::percent_encoded;

/// GitHub refuses a new-issue address longer than this.
pub const URL_MAX: usize = 8_000;

/// The issue form this report fills.
pub const TEMPLATE: &str = "bug_report.yml";

/// The dropdown options of the form, in the form's own words.
pub const HARNESS_CLAUDE: &str = "Claude Code";
pub const HARNESS_CODEX: &str = "OpenAI Codex";
pub const HARNESS_CURSOR: &str = "Cursor";
pub const HARNESS_ANTIGRAVITY: &str = "Google Antigravity";
pub const HARNESS_OTHER: &str = "Other or multiple hosts (identify below)";

/// What the form is filled from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The form's exact harness option.
    pub harness: String,
    pub version: String,
    pub host_version: String,
    pub environment: String,
    pub happened: String,
    pub steps: String,
    pub error: String,
}

/// Names and folders that must not appear on a public issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Private {
    pub projects: Vec<String>,
    pub folders: Vec<String>,
    pub shifts: Vec<String>,
    pub people: Vec<String>,
    pub home: String,
}

/// The filled form, the kinds that were taken out, and the address that opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub fields: Fields,
    pub removed: Vec<String>,
    pub url: String,
}

/// Every field the form requires, by the form's own ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields {
    pub harness: String,
    pub version: String,
    pub host_version: String,
    pub environment: String,
    pub what_happened: String,
    pub repro: String,
}

impl Fields {
    /// The fields in the order the form lists them.
    #[must_use]
    pub fn pairs(&self) -> [(&'static str, &str); 6] {
        [
            ("harness", self.harness.as_str()),
            ("version", self.version.as_str()),
            ("host-version", self.host_version.as_str()),
            ("environment", self.environment.as_str()),
            ("what-happened", self.what_happened.as_str()),
            ("repro", self.repro.as_str()),
        ]
    }
}

/// The form's harness option for a host name, or the last option when the host is unknown.
#[must_use]
pub fn harness_of(host: &str) -> &'static str {
    match host {
        "claude" => HARNESS_CLAUDE,
        "codex" => HARNESS_CODEX,
        "cursor" => HARNESS_CURSOR,
        "antigravity" => HARNESS_ANTIGRAVITY,
        _ => HARNESS_OTHER,
    }
}

/// The filled report: private details taken out of every free-text field, the closing line
/// that names the kinds, and an address that fits GitHub.
#[must_use]
pub fn write(facts: &Facts, private: &Private, repository: &str) -> Report {
    let mut kinds = BTreeSet::new();
    let names = named(private);
    let mut fields = Fields {
        harness: facts.harness.clone(),
        version: clean(&facts.version, &names, repository, private, &mut kinds),
        host_version: clean(&facts.host_version, &names, repository, private, &mut kinds),
        environment: clean(&facts.environment, &names, repository, private, &mut kinds),
        what_happened: clean(&facts.happened, &names, repository, private, &mut kinds),
        repro: clean(
            &format!("Steps:\n{}\n\nError:\n{}", facts.steps, facts.error),
            &names,
            repository,
            private,
            &mut kinds,
        ),
    };
    let removed: Vec<String> = kinds.into_iter().collect();
    let line = closing(&removed);
    fields.what_happened = with_line(&fields.what_happened, &line);
    fields.repro = with_line(&fields.repro, &line);
    let url = fit_url(repository, &mut fields);
    Report {
        fields,
        removed,
        url,
    }
}

fn with_line(text: &str, line: &str) -> String {
    if text.is_empty() {
        line.to_owned()
    } else {
        format!("{text}\n\n{line}")
    }
}

fn closing(removed: &[String]) -> String {
    if removed.is_empty() {
        "Nothing private was taken out.".to_owned()
    } else {
        format!(
            "Taken out: {}.",
            removed
                .iter()
                .map(|kind| format!("<{}>", token(kind)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

struct Named {
    text: String,
    kind: &'static str,
}

fn named(private: &Private) -> Vec<Named> {
    let mut names = Vec::new();
    push_all(&mut names, &private.projects, "project");
    push_all(&mut names, &private.folders, "folder");
    push_all(&mut names, &private.shifts, "shift");
    push_all(&mut names, &private.people, "person");
    if !private.home.is_empty() {
        names.push(Named {
            text: private.home.clone(),
            kind: "folder",
        });
    }
    names.sort_by(|a, b| b.text.len().cmp(&a.text.len()).then(a.text.cmp(&b.text)));
    names.dedup_by(|a, b| a.text.eq_ignore_ascii_case(&b.text));
    names
}

fn push_all(into: &mut Vec<Named>, values: &[String], kind: &'static str) {
    for value in values {
        let text = value.trim();
        if !text.is_empty() {
            into.push(Named {
                text: text.to_owned(),
                kind,
            });
        }
    }
}

fn clean(
    text: &str,
    names: &[Named],
    repository: &str,
    private: &Private,
    kinds: &mut BTreeSet<String>,
) -> String {
    let mut out = text.to_owned();
    out = take_keys(&out, kinds);
    out = take_emails(&out, kinds);
    out = take_urls(&out, repository, kinds);
    out = take_paths(&out, private, kinds);
    for name in names {
        out = take_name(&out, name, kinds);
    }
    out
}

fn take_name(text: &str, name: &Named, kinds: &mut BTreeSet<String>) -> String {
    if name.text.is_empty() {
        return text.to_owned();
    }
    let escaped = regex::escape(&name.text);
    let pattern = format!(r"(?i)(^|[^\p{{L}}\p{{N}}_])({escaped})([^\p{{L}}\p{{N}}_]|$)");
    let finder = Regex::new(&pattern).expect("an escaped name compiles");
    let replacement = format!("<{}>", token(name.kind));
    if !finder.is_match(text) {
        return text.to_owned();
    }
    kinds.insert(name.kind.to_owned());
    finder
        .replace_all(text, |caps: &regex::Captures| {
            format!(
                "{}{replacement}{}",
                caps.get(1).map_or("", |m| m.as_str()),
                caps.get(3).map_or("", |m| m.as_str())
            )
        })
        .into_owned()
}

fn token(kind: &str) -> &str {
    match kind {
        "project" => "project",
        "shift" => "shift",
        "person" => "person",
        "email" => "email",
        "address" => "address",
        "key" => "key",
        _ => "folder",
    }
}

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[A-Z0-9._%+\-]+@[A-Z0-9.\-]+\.[A-Z]{2,}\b")
        .expect("the email pattern compiles")
});

static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:https?://|www\.)[^\s<>"']+"#).expect("the URL pattern compiles")
});

static FILE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)file://[^\s<>']+").expect("the file URL pattern compiles"));

static UNIX_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(^|[\s=:'"(<])(/(?:[^/\s<>"']+/)*[^/\s<>"']+)"#)
        .expect("the Unix path pattern compiles")
});

static WIN_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(^|[\s=:'"(<])([A-Z]:[\\/][^\s<>"']+)"#)
        .expect("the Windows path pattern compiles")
});

static UNC_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(^|[\s=:'"(<])(\\\\[^\s<>"']+)"#).expect("the UNC path pattern compiles")
});

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----")
        .expect("the private-key pattern compiles")
});

static BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._\-+/=]+").expect("the bearer pattern compiles")
});

static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:api[_-]?key|key|token|password|secret|passwd)\s*[=:]\s*['"]?[^\s'"]+"#)
        .expect("the assigned-secret pattern compiles")
});

static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:sk-[A-Za-z0-9_\-]{8,}|ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[A-Za-z0-9\-]{10,}|AKIA[A-Z0-9]{16})\b",
    )
    .expect("the key-prefix pattern compiles")
});

static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b[A-Za-z0-9+/_\-]{32,}={0,2}\b").expect("the long-token pattern compiles")
});

fn take_keys(text: &str, kinds: &mut BTreeSet<String>) -> String {
    let mut out = PRIVATE_KEY.replace_all(text, "<key>").into_owned();
    if out != text {
        kinds.insert("key".to_owned());
    }
    out = replace_found(&out, &BEARER, "<key>", "key", kinds);
    out = replace_found(&out, &ASSIGNED, "<key>", "key", kinds);
    out = replace_found(&out, &PREFIX, "<key>", "key", kinds);
    replace_random(&out, kinds)
}

fn replace_random(text: &str, kinds: &mut BTreeSet<String>) -> String {
    RANDOM
        .replace_all(text, |caps: &regex::Captures| {
            let found = caps.get(0).map_or("", |m| m.as_str());
            if looks_random(found) {
                kinds.insert("key".to_owned());
                "<key>".to_owned()
            } else {
                found.to_owned()
            }
        })
        .into_owned()
}

fn looks_random(text: &str) -> bool {
    let has_digit = text.chars().any(|c| c.is_ascii_digit());
    let has_lower = text.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = text.chars().any(|c| c.is_ascii_uppercase());
    has_digit && (has_lower || has_upper) && text.len() >= 32
}

fn take_emails(text: &str, kinds: &mut BTreeSet<String>) -> String {
    replace_found(text, &EMAIL, "<email>", "email", kinds)
}

fn take_urls(text: &str, repository: &str, kinds: &mut BTreeSet<String>) -> String {
    let repo = repository.trim_end_matches('/');
    URL.replace_all(text, |caps: &regex::Captures| {
        let found = caps.get(0).map_or("", |m| m.as_str());
        if own_address(found, repo) {
            found.to_owned()
        } else {
            kinds.insert("address".to_owned());
            "<address>".to_owned()
        }
    })
    .into_owned()
}

fn own_address(found: &str, repository: &str) -> bool {
    let lower = found.to_lowercase();
    let repo = repository.to_lowercase();
    lower.starts_with(&repo)
        || lower.starts_with(&repo.replacen("https://", "http://", 1))
        || repo.strip_prefix("https://").is_some_and(|host| {
            lower.starts_with(host) || lower.starts_with(&format!("www.{host}"))
        })
}

fn take_paths(text: &str, private: &Private, kinds: &mut BTreeSet<String>) -> String {
    let mut out = text.to_owned();
    if !private.home.is_empty() {
        let home = &private.home;
        if out.contains(home) {
            out = out.replace(home, "<folder>");
            kinds.insert("folder".to_owned());
        }
        let slashed = home.replace('\\', "/");
        if slashed != *home && out.contains(&slashed) {
            out = out.replace(&slashed, "<folder>");
            kinds.insert("folder".to_owned());
        }
    }
    out = replace_found(&out, &FILE_URL, "<folder>", "folder", kinds);
    out = replace_prefixed(&out, &UNC_PATH, kinds);
    out = replace_prefixed(&out, &WIN_PATH, kinds);
    replace_prefixed(&out, &UNIX_PATH, kinds)
}

fn replace_prefixed(text: &str, pattern: &Regex, kinds: &mut BTreeSet<String>) -> String {
    pattern
        .replace_all(text, |caps: &regex::Captures| {
            kinds.insert("folder".to_owned());
            format!("{}<folder>", caps.get(1).map_or("", |m| m.as_str()))
        })
        .into_owned()
}

fn replace_found(
    text: &str,
    pattern: &Regex,
    replacement: &str,
    kind: &str,
    kinds: &mut BTreeSet<String>,
) -> String {
    if pattern.is_match(text) {
        kinds.insert(kind.to_owned());
        pattern.replace_all(text, replacement).into_owned()
    } else {
        text.to_owned()
    }
}

fn fit_url(repository: &str, fields: &mut Fields) -> String {
    let mut url = address(repository, fields);
    while url.len() > URL_MAX {
        let longest = longest_text(fields);
        if longest.chars().count() <= 24 {
            break;
        }
        shorten(longest);
        url = address(repository, fields);
    }
    url
}

fn longest_text(fields: &mut Fields) -> &mut String {
    if fields.repro.len() >= fields.what_happened.len() {
        &mut fields.repro
    } else {
        &mut fields.what_happened
    }
}

fn shorten(text: &mut String) {
    const MARK: &str = " (shortened)";
    let (body, tail) = text
        .rsplit_once("\n\n")
        .map_or((text.as_str(), ""), |(body, line)| {
            if line.starts_with("Taken out:") || line.starts_with("Nothing private") {
                (body, line)
            } else {
                (text.as_str(), "")
            }
        });
    let body = body.strip_suffix(MARK).unwrap_or(body);
    let keep = body.chars().count().saturating_mul(3) / 4;
    let mut cut: String = body.chars().take(keep.max(1)).collect();
    cut.push_str(MARK);
    if !tail.is_empty() {
        cut.push_str("\n\n");
        cut.push_str(tail);
    }
    *text = cut;
}

fn address(repository: &str, fields: &Fields) -> String {
    let mut url = format!(
        "{}/issues/new?template={}",
        repository.trim_end_matches('/'),
        percent_encoded(TEMPLATE)
    );
    for (id, value) in fields.pairs() {
        url.push('&');
        url.push_str(id);
        url.push('=');
        url.push_str(&percent_encoded(value));
    }
    url
}

#[cfg(test)]
mod tests {
    use super::{harness_of, write, Facts, Private, HARNESS_CURSOR, URL_MAX};

    const REPO: &str = "https://github.com/orwa-mahmoud/nightshift";

    fn facts(happened: &str, steps: &str, error: &str) -> Facts {
        Facts {
            harness: HARNESS_CURSOR.to_owned(),
            version: "1.2.3".to_owned(),
            host_version: "Cursor 0.1, the app".to_owned(),
            environment: "macOS with zsh".to_owned(),
            happened: happened.to_owned(),
            steps: steps.to_owned(),
            error: error.to_owned(),
        }
    }

    fn private() -> Private {
        Private {
            projects: vec!["listed-project".to_owned()],
            folders: vec!["/work/listed-project".to_owned()],
            shifts: vec!["listed-shift".to_owned(), "Night listing".to_owned()],
            people: vec![
                "listed-person".to_owned(),
                "git-person".to_owned(),
                "box-name".to_owned(),
                "account-name".to_owned(),
            ],
            home: "/Users/listed-person".to_owned(),
        }
    }

    #[test]
    fn a_plain_report_keeps_its_words_and_says_nothing_was_taken_out() {
        let report = write(
            &facts(
                "The Health page stayed empty after a check.",
                "Open Health and press Check again.",
                "The findings did not load.",
            ),
            &Private::default(),
            REPO,
        );
        assert!(report.removed.is_empty());
        assert!(report
            .fields
            .what_happened
            .contains("The Health page stayed empty"));
        assert!(report
            .fields
            .what_happened
            .contains("Nothing private was taken out."));
        assert!(report
            .fields
            .repro
            .contains("Open Health and press Check again."));
        assert!(report
            .url
            .starts_with(&format!("{REPO}/issues/new?template=")));
        for (id, value) in report.fields.pairs() {
            assert!(!value.is_empty(), "{id}");
            assert!(report.url.contains(&format!("{id}=")), "{id}");
        }
        assert_eq!(report.fields.harness, HARNESS_CURSOR);
        assert!(report.url.len() <= URL_MAX);
    }

    #[test]
    fn every_private_kind_is_taken_out_and_named() {
        let happened = "listed-project on listed-shift by listed-person failed.";
        let steps = "Open /work/listed-project and /Users/listed-person/notes, then C:\\listed\\file and \\\\box\\share and file:///Users/listed-person/x.";
        let error = "mail listed@example.invalid at https://example.invalid/secret with ghp_abcdefghijklmnopqrstuvwxyz1234 and Bearer abc.def and password=hunter2 and AKIAIOSFODNN7EXAMPLE and sk-abcdefghijk and -----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY----- and a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6.";
        let report = write(&facts(happened, steps, error), &private(), REPO);
        let text = format!("{}\n{}", report.fields.what_happened, report.fields.repro);
        for gone in [
            "listed-project",
            "listed-shift",
            "listed-person",
            "/work/listed-project",
            "/Users/listed-person",
            "C:\\listed\\file",
            "\\\\box\\share",
            "file:///Users/listed-person/x",
            "listed@example.invalid",
            "https://example.invalid/secret",
            "ghp_abcdefghijklmnopqrstuvwxyz1234",
            "Bearer abc.def",
            "password=hunter2",
            "AKIAIOSFODNN7EXAMPLE",
            "sk-abcdefghijk",
            "BEGIN PRIVATE KEY",
            "a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6",
        ] {
            assert!(!text.contains(gone), "{gone} stayed in {text}");
        }
        for kind in [
            "project", "shift", "person", "folder", "email", "address", "key",
        ] {
            assert!(
                report.removed.iter().any(|k| k == kind),
                "{kind} missing from {:?}",
                report.removed
            );
        }
        assert!(report.fields.what_happened.contains("Taken out:"));
        assert!(report.fields.what_happened.contains("<project>"));
        assert!(report.url.contains("github.com"));
        assert!(report.url.len() <= URL_MAX);
    }

    #[test]
    fn the_repository_address_stays_and_a_short_name_is_a_whole_word() {
        let mut private = Private::default();
        private.people.push("Al".to_owned());
        let report = write(
            &facts(
                &format!("See {REPO}/issues and also Alpine, not Al."),
                "Retry.",
                "none",
            ),
            &private,
            REPO,
        );
        assert!(report.fields.what_happened.contains(REPO));
        assert!(report.fields.what_happened.contains("Alpine"));
        assert!(report.fields.what_happened.contains("<person>"));
        assert!(!report.fields.what_happened.contains(" Al."));
    }

    #[test]
    fn a_long_text_is_shortened_so_the_address_fits() {
        let long = "word ".repeat(4_000);
        let report = write(&facts(&long, &long, &long), &Private::default(), REPO);
        assert!(report.url.len() <= URL_MAX, "{}", report.url.len());
        assert!(
            report.fields.what_happened.contains("(shortened)")
                || report.fields.repro.contains("(shortened)")
        );
    }

    #[test]
    fn each_host_maps_to_the_form_option() {
        assert_eq!(harness_of("claude"), "Claude Code");
        assert_eq!(harness_of("codex"), "OpenAI Codex");
        assert_eq!(harness_of("cursor"), "Cursor");
        assert_eq!(harness_of("antigravity"), "Google Antigravity");
        assert_eq!(
            harness_of("other"),
            "Other or multiple hosts (identify below)"
        );
    }
}
