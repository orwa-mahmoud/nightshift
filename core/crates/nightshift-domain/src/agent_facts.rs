//! What `ns hosts` says about each agent CLI on the computer: blocks of `key value` lines, one a
//! host, `model <id>` once a model.

use std::sync::LazyLock;

use regex::Regex;

/// A model line that leaves the CLI on its own default names no model.
const DEFAULT_MODEL: &str = "default";
/// A line with nothing but white space between two blocks.
static BLANK_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").expect("compiles"));

/// One agent CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub host: String,
    pub cli: String,
    pub installed: bool,
    pub version: Option<String>,
    /// `yes`, `no` or `unknown`.
    pub signed_in: String,
    pub models: Vec<String>,
}

/// Every host block `ns hosts` printed.
#[must_use]
pub fn parse(text: &str) -> Vec<Facts> {
    let mut out = Vec::new();
    let text = text.replace("\r\n", "\n");
    for block in BLANK_LINE.split(&text) {
        let mut fields: Vec<(&str, &str)> = Vec::new();
        let mut models: Vec<String> = Vec::new();
        for line in block.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (key, value) = line
                .split_once(' ')
                .map_or((line, ""), |(k, v)| (k, v.trim()));
            if key == "model" {
                let id = value.split_whitespace().next().unwrap_or("");
                if !id.is_empty() && id != DEFAULT_MODEL && !models.iter().any(|m| m == id) {
                    models.push(id.to_owned());
                }
            } else if !fields.iter().any(|(k, _)| *k == key) {
                fields.push((key, value));
            }
        }
        let field = |k: &str| fields.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
        let Some(host) = field("host").filter(|h| !h.is_empty()) else {
            continue;
        };
        let signed = field("signed-in")
            .filter(|s| *s == "yes" || *s == "no")
            .unwrap_or("unknown");
        out.push(Facts {
            host: host.to_owned(),
            cli: field("cli").unwrap_or(host).to_owned(),
            installed: field("installed") == Some("yes"),
            version: field("version")
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            signed_in: signed.to_owned(),
            models,
        });
    }
    out
}

/// Whether `version` is at least `minimum`, comparing dotted numbers.
#[must_use]
pub fn version_at_least(version: &str, minimum: &str) -> bool {
    let parts = |v: &str| {
        v.split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (a, b) = (parts(version), parts(minimum));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{parse, version_at_least};

    #[test]
    fn the_recorded_hosts_read_each_cli_and_its_models() {
        let all = parse(include_str!("../../../../app/fixtures/agents/ns-hosts.txt"));
        let names: Vec<&str> = all.iter().map(|f| f.host.as_str()).collect();
        assert_eq!(names, ["antigravity", "claude", "codex", "cursor"]);
        assert_eq!(
            all[0].models,
            [
                "gemini-4-hydrogen-high",
                "gemini-4-hydrogen-xhigh",
                "gemini-4-hydrogen-medium"
            ]
        );
        assert_eq!(all[1].models, [] as [std::string::String; 0]);
        assert_eq!(
            (all[3].cli.as_str(), all[3].signed_in.as_str()),
            ("agent", "yes")
        );
        assert_eq!(all[3].models.first().map(String::as_str), Some("auto"));
        assert!(
            version_at_least("0.55.0", "0.53.0")
                && !version_at_least("0.52.9", "0.53.0")
                && version_at_least("1.0", "1.0.0")
        );
    }
}
