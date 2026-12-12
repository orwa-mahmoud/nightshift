//! A cited research report checked against its source manifest: no line carries a secret, every
//! manifest line is a well-formed source record, every citation names a listed source, every
//! source that was read is cited, and every source that could not be read is disclosed.

use std::sync::LazyLock;

use regex::Regex;

static SECRETS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        r"(?i)(password|passwd|secret|token|api[_-]?key|authorization|bearer|credential)[[:space:]]*[=:]",
        r"://[^/@[:space:]]+:[^/@[:space:]]+@",
        r"(?i)[?&](token|key|secret|password|auth|access_token)=",
    ]
    .map(|p| Regex::new(p).expect("the secret patterns compile"))
});

static CITATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[S[0-9]+\]").expect("the citation pattern compiles"));

/// Whether a line looks like it carries a credential: a secret assigned, a password in a URL, or
/// a secret in a query string.
#[must_use]
pub fn secret_line(line: &str) -> bool {
    SECRETS.iter().any(|re| re.is_match(line))
}

/// Whether `word` stands in `text` as a whole word.
fn has_word(text: &str, word: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

/// The first way the report breaks its manifest's contract; `Ok` when it holds.
///
/// # Errors
/// The first failure, as the message names it.
pub fn check(report: &str, manifest: &str) -> Result<(), String> {
    let (mut ids, mut ok, mut unavailable) = (Vec::new(), Vec::new(), Vec::new());
    for line in manifest.split('\n') {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let field = |i: usize| f.get(i).copied().unwrap_or("");
        let (status, sid, locator) = (field(0), field(2), field(3));
        if status.is_empty() || sid.is_empty() || locator.is_empty() {
            return Err("malformed manifest line".to_owned());
        }
        if !sid
            .strip_prefix('S')
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        {
            return Err(format!("manifest id must look like S1: {sid}"));
        }
        match status {
            "ok" => ok.push(sid.to_owned()),
            "unavailable" => unavailable.push(sid.to_owned()),
            other => {
                return Err(format!(
                    "manifest status must be ok or unavailable: {other}"
                ))
            }
        }
        ids.push(sid.to_owned());
    }
    if ids.is_empty() {
        return Err("manifest has no source records".to_owned());
    }
    let mut cited: Vec<&str> = CITATION
        .find_iter(report)
        .map(|m| &m.as_str()[1..m.as_str().len() - 1])
        .collect();
    cited.sort_unstable();
    cited.dedup();
    if let Some(bad) = cited.iter().find(|c| !ids.iter().any(|i| i == *c)) {
        return Err(format!("fabricated citation: [{bad}]"));
    }
    if let Some(missing) = ok.iter().find(|s| !report.contains(&format!("[{s}]"))) {
        return Err(format!("uncited ok source: {missing}"));
    }
    if let Some(hidden) = unavailable.iter().find(|s| !has_word(report, s)) {
        return Err(format!("unavailable source not recorded: {hidden}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_seen_in_assignments_urls_and_queries() {
        assert!(secret_line("API_KEY = abc"));
        assert!(secret_line("see https://me:pw@example.com/x"));
        assert!(secret_line("GET /x?access_token=1"));
        assert!(!secret_line("the token count was high"));
    }

    #[test]
    fn a_report_must_cite_what_it_read_and_disclose_what_it_could_not() {
        let manifest = "ok\tweb\tS1\thttps://a\nunavailable\tweb\tS2\thttps://b\n";
        assert_eq!(check("Fact [S1]. S2 was down.", manifest), Ok(()));
        assert_eq!(
            check("Fact [S1] [S9].", manifest),
            Err("fabricated citation: [S9]".into())
        );
        assert_eq!(
            check("S2 down", manifest),
            Err("uncited ok source: S1".into())
        );
        assert_eq!(
            check("[S1] S21", manifest),
            Err("unavailable source not recorded: S2".into())
        );
    }
}
