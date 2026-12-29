//! A bug report for the repository's public issue form: private names, paths, addresses and
//! keys taken out, every required field filled, and the form's address kept within GitHub's
//! length.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::url_text::percent_encoded;

/// GitHub refuses a new-issue address longer than this.
pub const URL_MAX: usize = 8_000;

/// The issue form this report fills.
pub const TEMPLATE: &str = "bug_report.yml";

/// What the form starts every title with.
const TITLE_START: &str = "[bug]: ";

/// The longest a title's sentence is.
const TITLE_MAX: usize = 90;

/// The agents, in the form's own words.
pub const HARNESS_CLAUDE: &str = "Claude Code";
pub const HARNESS_CODEX: &str = "OpenAI Codex";
pub const HARNESS_CURSOR: &str = "Cursor";
pub const HARNESS_ANTIGRAVITY: &str = "Google Antigravity";
pub const HARNESS_OTHER: &str = "Several agents or another (named below)";

/// What the form is filled from. The first four are the computer's own facts; the rest is text
/// somebody wrote, and is cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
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
    pub title: String,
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
    pub fn pairs(&self) -> [(&'static str, &str); 7] {
        [
            ("title", self.title.as_str()),
            ("harness", self.harness.as_str()),
            ("version", self.version.as_str()),
            ("host-version", self.host_version.as_str()),
            ("environment", self.environment.as_str()),
            ("what-happened", self.what_happened.as_str()),
            ("repro", self.repro.as_str()),
        ]
    }
}

/// What the form's harness field says for the agents a report is about.
#[must_use]
pub fn harness_of(hosts: &[&str]) -> &'static str {
    match hosts {
        ["claude"] => HARNESS_CLAUDE,
        ["codex"] => HARNESS_CODEX,
        ["cursor"] => HARNESS_CURSOR,
        ["antigravity"] => HARNESS_ANTIGRAVITY,
        _ => HARNESS_OTHER,
    }
}

/// The filled report: private details taken out of every free-text field, the closing line
/// that names the kinds, and an address that fits GitHub.
#[must_use]
pub fn write(facts: &Facts, private: &Private, repository: &str) -> Report {
    let mut kinds = BTreeSet::new();
    let masks = Masks::new(private, repository);
    let what_happened = clean(&facts.happened, &masks, &mut kinds);
    let mut fields = Fields {
        title: title(&what_happened),
        harness: facts.harness.clone(),
        version: facts.version.clone(),
        host_version: facts.host_version.clone(),
        environment: facts.environment.clone(),
        what_happened,
        repro: clean(
            &format!("Steps:\n{}\n\nError:\n{}", facts.steps, facts.error),
            &masks,
            &mut kinds,
        ),
    };
    let removed: Vec<String> = kinds.into_iter().map(str::to_owned).collect();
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

/// The form's title for what happened: its first sentence, cut at a length a list shows whole.
fn title(happened: &str) -> String {
    let line = happened.lines().next().unwrap_or("");
    let sentence = line.split_once(". ").map_or(line, |(first, _)| first);
    let shown = sentence.trim_end_matches('.');
    let mut cut: String = shown.chars().take(TITLE_MAX).collect();
    if shown.chars().count() > TITLE_MAX {
        cut.push('…');
    }
    format!("{TITLE_START}{cut}")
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
                .map(|kind| token(kind))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

/// The product's own name is public, also when a project carries it.
const PUBLIC_NAME: &str = "nightshift";

/// A word of a person's name shorter than this is left alone.
const NAME_WORD_MIN: usize = 3;

/// One private name, ready to look for.
struct Named {
    finder: Regex,
    length: usize,
    kind: &'static str,
}

/// What a report is cleaned with: the names and folders to look for, longest first.
struct Masks {
    names: Vec<Named>,
    folders: Vec<Regex>,
    repository: String,
}

impl Masks {
    fn new(private: &Private, repository: &str) -> Self {
        let mut names = Vec::new();
        for (values, kind) in [
            (&private.projects, PROJECT),
            (&private.shifts, SHIFT),
            (&private.people, PERSON),
        ] {
            for value in values {
                names.extend(named(value, kind, "(?i)"));
            }
        }
        // A person is also named by one word of their name, written as a name is.
        for person in private
            .people
            .iter()
            .filter(|p| p.trim().contains(char::is_whitespace))
        {
            for word in person
                .split_whitespace()
                .filter(|w| w.chars().count() >= NAME_WORD_MIN)
            {
                names.extend(named(word, PERSON, ""));
            }
        }
        names.sort_by_key(|name| std::cmp::Reverse(name.length));
        let mut folders: Vec<&str> = private
            .folders
            .iter()
            .chain(std::iter::once(&private.home))
            .map(|folder| folder.trim().trim_end_matches(['/', '\\']))
            .filter(|folder| !folder.is_empty())
            .collect();
        folders.sort_by_key(|folder| std::cmp::Reverse(folder.len()));
        folders.dedup();
        Self {
            names,
            folders: folders.into_iter().map(folder_finder).collect(),
            repository: repository.trim_end_matches('/').to_lowercase(),
        }
    }
}

/// Finds `name` however its words are joined: a title and the folder named after it are one name.
fn named(name: &str, kind: &'static str, flags: &str) -> Option<Named> {
    let words: Vec<String> = name
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .filter(|word| !word.is_empty())
        .map(regex::escape)
        .collect();
    if words.is_empty() || name.trim().eq_ignore_ascii_case(PUBLIC_NAME) {
        return None;
    }
    let pattern = format!("{flags}{}", words.join(r"[\s_\-]+"));
    Some(Named {
        finder: Regex::new(&pattern).expect("an escaped name compiles"),
        length: name.trim().len(),
        kind,
    })
}

/// Finds `folder`, written with either separator, and the rest of the path after it.
fn folder_finder(folder: &str) -> Regex {
    let parts: Vec<String> = folder.split(['/', '\\']).map(regex::escape).collect();
    let pattern = format!(r#"(?i){}[^\s<>"'`]*"#, parts.join(r"[/\\]+"));
    Regex::new(&pattern).expect("an escaped folder compiles")
}

/// `text` without the private details in it, in the order that keeps a whole detail together: an
/// address goes before the path in it, a path before the names in it.
fn clean(text: &str, masks: &Masks, kinds: &mut BTreeSet<&'static str>) -> String {
    let mut out = take_keys(text, kinds, false);
    out = take(&out, &FILE_URL, FOLDER, kinds);
    let mut kept = Vec::new();
    out = take_urls(&out, masks, &mut kept, kinds);
    out = take(&out, &REMOTE, ADDRESS, kinds);
    out = take(&out, &EMAIL, EMAIL_KIND, kinds);
    for folder in &masks.folders {
        out = take_path(&out, folder, 0, kinds);
    }
    out = take(&out, &QUOTED_PATH, FOLDER, kinds);
    out = take_path(&out, &PATH, 1, kinds);
    out = take(&out, &AFTER_PATH, FOLDER, kinds);
    out = take_path(&out, &RELATIVE_PATH, 0, kinds);
    for name in &masks.names {
        out = take_name(&out, name, kinds);
    }
    out = take_keys(&out, kinds, true);
    out = take(&out, &IP, ADDRESS, kinds);
    for (i, address) in kept.iter().enumerate() {
        out = out.replace(&held(i), address);
    }
    out
}

/// What stands in for the repository's own address while the rest is cleaned.
fn held(index: usize) -> String {
    format!("\u{E000}{index}\u{E001}")
}

fn take(
    text: &str,
    pattern: &Regex,
    kind: &'static str,
    kinds: &mut BTreeSet<&'static str>,
) -> String {
    if !pattern.is_match(text) {
        return text.to_owned();
    }
    kinds.insert(kind);
    pattern.replace_all(text, token(kind)).into_owned()
}

/// Takes a path out and leaves what `lead` matched before it and the punctuation after it.
fn take_path(
    text: &str,
    pattern: &Regex,
    lead: usize,
    kinds: &mut BTreeSet<&'static str>,
) -> String {
    pattern
        .replace_all(text, |caps: &Captures| {
            let whole = &caps[0];
            let before = if lead == 0 { "" } else { &caps[lead] };
            let path = &whole[before.len()..];
            let bare = path.trim_end_matches(['.', ',', ';', ':', ')', ']']);
            // A command of the plugin is written like a path, and a date like a relative one.
            if path.starts_with("/nightshift:") || !bare.contains(char::is_alphabetic) {
                return whole.to_owned();
            }
            kinds.insert(FOLDER);
            format!("{before}{}{}", token(FOLDER), &path[bare.len()..])
        })
        .into_owned()
}

fn take_name(text: &str, name: &Named, kinds: &mut BTreeSet<&'static str>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for found in name.finder.find_iter(text) {
        let joins = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let inside = joins(text[..found.start()].chars().next_back())
            || joins(text[found.end()..].chars().next());
        // A token already written holds the kind's own word.
        let in_token = text[..found.start()].ends_with('<') && text[found.end()..].starts_with('>');
        if inside || in_token {
            continue;
        }
        kinds.insert(name.kind);
        out.push_str(&text[from..found.start()]);
        out.push_str(&token(name.kind));
        from = found.end();
    }
    out.push_str(&text[from..]);
    out
}

/// Keys from Nightshift's own list, as `<key>`. Definite keys go first; a long run of letters and
/// digits goes after the paths, so a path is not taken for a key.
fn take_keys(text: &str, kinds: &mut BTreeSet<&'static str>, random: bool) -> String {
    let found =
        crate::secret_text::finds(text, &crate::secret_text::Look::always()).unwrap_or_default();
    let chosen: Vec<_> = found
        .into_iter()
        .filter(|one| {
            if random {
                one.kind == crate::secret_text::RANDOM
            } else {
                one.kind != crate::secret_text::RANDOM && one.kind != crate::secret_text::URL
            }
        })
        .collect();
    if chosen.is_empty() {
        return text.to_owned();
    }
    kinds.insert(KEY);
    crate::secret_text::hidden(text, &chosen, &token(KEY))
}

fn take_urls(
    text: &str,
    masks: &Masks,
    kept: &mut Vec<String>,
    kinds: &mut BTreeSet<&'static str>,
) -> String {
    URL.replace_all(text, |caps: &Captures| {
        let found = &caps[0];
        if own_address(found, &masks.repository) {
            kept.push(found.to_owned());
            return held(kept.len() - 1);
        }
        kinds.insert(ADDRESS);
        token(ADDRESS)
    })
    .into_owned()
}

/// Whether `found` is the repository's own page or one below it.
fn own_address(found: &str, repository: &str) -> bool {
    found
        .to_lowercase()
        .strip_prefix(repository)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || "-_@".contains(c)))
}

fn token(kind: &str) -> String {
    format!("<{kind}>")
}

const PROJECT: &str = "project";
const FOLDER: &str = "folder";
const SHIFT: &str = "shift";
const PERSON: &str = "person";
const EMAIL_KIND: &str = "email";
const ADDRESS: &str = "address";
const KEY: &str = "key";

/// Every kind of private detail a report can say it took out.
pub const KINDS: [&str; 7] = [PROJECT, FOLDER, SHIFT, PERSON, EMAIL_KIND, ADDRESS, KEY];

fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a report's own pattern compiles")
}

static EMAIL: LazyLock<Regex> = LazyLock::new(|| compiled(r"(?i)[\w.%+\-]+@[\w.\-]+\.\w{2,}"));

static URL: LazyLock<Regex> =
    LazyLock::new(|| compiled(r#"(?i)\b(?:[a-z][a-z0-9+.\-]*://|www\.)[^\s<>"'`]+"#));

static FILE_URL: LazyLock<Regex> = LazyLock::new(|| compiled(r#"(?i)file://[^\s<>"'`]+"#));

/// A Git remote over SSH, such as `git@host:owner/name.git`.
static REMOTE: LazyLock<Regex> = LazyLock::new(|| compiled(r#"[\w.\-]+@[\w.\-]+:[^\s<>"'`]+"#));

static IP: LazyLock<Regex> = LazyLock::new(|| compiled(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b"));

/// A path in quotes, which may hold spaces.
static QUOTED_PATH: LazyLock<Regex> = LazyLock::new(|| {
    let start = r"(?:~[\w.\-]*/|\.{1,2}/|/[^\s/]|[A-Za-z]:[\\/]|\\\\)";
    compiled(&format!(
        r#""{start}[^"\n]*/[^"\n]*"|'{start}[^'\n]*/[^'\n]*'|`{start}[^`\n]*/[^`\n]*`|"{start}[^"\n]*\\[^"\n]*"|'{start}[^'\n]*\\[^'\n]*'"#
    ))
});

/// A path from the root, the home folder, a drive, a share or the folder at hand.
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    compiled(
        r#"(^|[^\p{L}\p{N}_./\\~<>\-])(?:(?:~[\w.\-]*|\.{1,2})?/[^\s<>"'`/][^\s<>"'`]*|[A-Za-z]:[\\/][^\s<>"'`]+|\\\\[^\s<>"'`]+)"#,
    )
});

/// What a space in a folder's name left behind after the path was taken out.
static AFTER_PATH: LazyLock<Regex> =
    LazyLock::new(|| compiled(r#"<folder>(?:(?: [^\s/\\<>"'`]+){1,2}[/\\][^\s<>"'`]*)+"#));

/// A path of three parts or more that starts at no root.
static RELATIVE_PATH: LazyLock<Regex> =
    LazyLock::new(|| compiled(r#"[^\s<>"'`/\\:=(]+(?:[/\\][^\s<>"'`/\\]+){2,}[/\\]?"#));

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
        assert_eq!(report.removed, Vec::<String>::new());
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
        assert_eq!(
            report.fields.title,
            "[bug]: The Health page stayed empty after a check"
        );
        assert!(report.url.len() <= URL_MAX);
    }

    #[test]
    fn every_private_kind_is_taken_out_and_named() {
        let happened = "listed-project on listed-shift by listed-person failed.";
        let steps = "Open /work/listed-project and /Users/listed-person/notes, then C:\\listed\\file and \\\\box\\share and file:///Users/listed-person/x.";
        let aws = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let [open, close] =
            ["BEGIN", "END"].map(|end| format!("-----{end} {} KEY-----", "PRIVATE"));
        let error = format!("mail listed@example.invalid at https://example.invalid/secret with ghp_abcdefghijklmnopqrstuvwxyz1234 and Bearer abc.def and password=hunter2 and {aws} and sk-abcdefghijk and {open}\nabc\n{close} and a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6.");
        let report = write(&facts(happened, steps, &error), &private(), REPO);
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
            &aws,
            "sk-abcdefghijk",
            &open,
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

    /// `text` as the report's first field shows it, without the closing line.
    fn cleaned(text: &str, private: &Private) -> String {
        let report = write(&facts(text, "s", "e"), private, REPO);
        let shown = report.fields.what_happened;
        shown
            .rsplit_once("\n\n")
            .map_or(shown.clone(), |(body, _)| body.to_owned())
    }

    #[test]
    fn a_path_goes_whole_wherever_it_starts() {
        let mut private = private();
        private
            .folders
            .push("/Users/listed-person/My Work/client".to_owned());
        for (text, shown) in [
            (
                "at /Users/listed-person/acme/plans/x.md:12.",
                "at <folder>.",
            ),
            (
                "in /Users/listed-person/My Work/client/a/b now",
                "in <folder> now",
            ),
            (
                "in /Users/listed-person/Other Client/a/b now",
                "in <folder> now",
            ),
            (
                "open \"/Volumes/Big Disk/Acme Ltd/a b.txt\" now",
                "open <folder> now",
            ),
            (
                "see `~/acme/plan.md`, then ../acme/x",
                "see <folder>, then <folder>",
            ),
            ("wrote acme/plans/secret.md", "wrote <folder>"),
            ("error:C:\\Acme\\x.txt", "error:<folder>"),
            (
                "see /opt/nightshift/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/notes.md here",
                "see <folder> here",
            ),
            (
                "see C:\\work\\aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\\notes.md here",
                "see <folder> here",
            ),
            (
                "see packages/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/index.ts here",
                "see <folder> here",
            ),
            (
                "run /nightshift:start on 26/12/2026",
                "run /nightshift:start on 26/12/2026",
            ),
        ] {
            assert_eq!(cleaned(text, &private), shown, "{text}");
        }
    }

    #[test]
    fn a_name_goes_however_it_is_joined_and_as_often_as_it_stands() {
        let mut private = private();
        private.projects.push("nightshift".to_owned());
        private.people.push("Sam Rivers".to_owned());
        for (text, shown) in [
            ("listed-project listed-project", "<project> <project>"),
            ("night-listing and Night listing", "<shift> and <shift>"),
            (
                "rejected by Sam, said sam",
                "rejected by <person>, said sam",
            ),
            ("Nightshift did not start", "Nightshift did not start"),
        ] {
            assert_eq!(cleaned(text, &private), shown, "{text}");
        }
    }

    #[test]
    fn an_address_goes_whole_and_only_the_repositorys_own_pages_stay() {
        let own = format!("see {REPO}/issues/123456789012345678901234567890");
        for (text, shown) in [
            (own.as_str(), own.as_str()),
            (&format!("see {REPO}-private/x"), "see <address>"),
            (
                "push git@example.com:acme/secret.git failed",
                "push <address> failed",
            ),
            (
                "ssh://me:pw@acme.example/x and 10.1.2.3:4300",
                "<address> and <address>",
            ),
        ] {
            assert_eq!(cleaned(text, &Private::default()), shown, "{text}");
        }
    }

    #[test]
    fn a_key_goes_with_its_value() {
        for (text, shown) in [
            ("API_TOKEN=\"two words\" left", "<key> left"),
            ("x-nightshift-key: abc123 left", "<key> left"),
            ("gho_abcdefghijklmnopqrstuvwxyz left", "<key> left"),
            (
                "claude --resume 5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f",
                "claude --resume 5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f",
            ),
        ] {
            assert_eq!(cleaned(text, &Private::default()), shown, "{text}");
        }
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
        assert_eq!(harness_of(&["claude"]), "Claude Code");
        assert_eq!(harness_of(&["codex"]), "OpenAI Codex");
        assert_eq!(harness_of(&["cursor"]), "Cursor");
        assert_eq!(harness_of(&["antigravity"]), "Google Antigravity");
        assert_eq!(
            harness_of(&["claude", "cursor"]),
            "Several agents or another (named below)"
        );
    }
}
