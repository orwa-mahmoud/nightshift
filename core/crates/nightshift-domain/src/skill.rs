//! Skills: packages of instructions a character can be given. A skill is a standard `SKILL.md`
//! package, a folder whose `SKILL.md` opens with a header naming its key and describing it,
//! followed by its instructions, with any files those instructions name beside it. Skills come from
//! sources: the person's own, which the app writes, and local libraries, which it only reads. A key
//! is unique within its source, so two libraries may hold skills of the same name. Here are the
//! rules for reading and writing one package's text; nothing here touches a file.

use serde_json::{json, Value};

/// The file a skill package is read from, at the root of its folder.
pub const SKILL_FILE: &str = "SKILL.md";

/// A skill as a source identifies it: the source's id and the skill's key in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SkillRef {
    pub source: String,
    pub key: String,
}

impl SkillRef {
    /// The skill `words` name as its source and its key, joined by a slash.
    #[must_use]
    pub fn read(words: &str) -> Option<Self> {
        crate::assignment::skill_of(words.trim())
    }

    /// As the contract's `SkillRef` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "source": self.source, "key": self.key })
    }

    /// The skill the contract's `SkillRef` in `v` names; `None` when it is not one.
    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        let field = |k: &str| {
            v.get(k)?
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            source: field("source")?,
            key: field("key")?,
        })
    }
}

/// A `SKILL.md` read: its key, its description, its instructions, and the other header fields it
/// carries, kept as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub key: String,
    pub description: String,
    pub instructions: String,
    /// Header fields other than the key and the description, each as its lines were written.
    pub other: Vec<String>,
}

/// One header field: its key and every line it was written on.
struct Field<'a> {
    key: &'a str,
    lines: Vec<&'a str>,
}

/// The header's lines and the text after it; `None` when the text does not open with a header.
fn split(text: &str) -> Option<(Vec<&str>, &str)> {
    let mut rest = crate::line_ends::without_mark(text);
    let first = rest.split_inclusive('\n').next()?;
    if first.trim_end() != "---" {
        return None;
    }
    rest = &rest[first.len()..];
    let mut lines = Vec::new();
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        let bare = line.trim_end_matches(['\n', '\r']);
        if bare.trim_end() == "---" {
            return Some((lines, &rest[at..]));
        }
        lines.push(bare);
    }
    None
}

/// The header's fields: a line starting with a key and a colon begins one, and every indented or
/// blank line after it belongs to it.
fn fields<'a>(lines: &[&'a str]) -> Vec<Field<'a>> {
    let mut out: Vec<Field<'a>> = Vec::new();
    for line in lines {
        let starts = !line.starts_with([' ', '\t', '#']) && !line.trim().is_empty();
        let key = starts
            .then(|| line.split_once(':'))
            .flatten()
            .map(|(k, _)| k.trim());
        match (key, out.last_mut()) {
            (Some(k), _) if !k.is_empty() => out.push(Field {
                key: k,
                lines: vec![line],
            }),
            (_, Some(f)) => f.lines.push(line),
            _ => {}
        }
    }
    out
}

/// A double-quoted value's text, its escapes read.
fn double_quoted(inner: &str) -> String {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// A field's value as text: plain, quoted, a block (`|` keeps its lines, `>` folds them), or plain
/// text that runs on over indented lines.
fn value_of(f: &Field) -> String {
    let first = f.lines[0].split_once(':').map_or("", |(_, v)| v).trim();
    let more = f.lines[1..].iter().map(|l| l.trim());
    if let Some(style) = first.chars().next().filter(|c| matches!(c, '|' | '>')) {
        let lines: Vec<&str> = more.collect();
        let text = if style == '|' {
            lines.join("\n")
        } else {
            lines
                .split(|l| l.is_empty())
                .map(|para| para.join(" "))
                .collect::<Vec<_>>()
                .join("\n")
        };
        return text.trim().to_owned();
    }
    let joined = std::iter::once(first)
        .chain(more)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(inner) = joined.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return double_quoted(inner);
    }
    if let Some(inner) = joined.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    joined
}

/// What the header `text` opens with says for `key`, as text; `None` when it has no header or no such
/// field.
#[must_use]
pub fn header_field(text: &str, key: &str) -> Option<String> {
    let (lines, _) = split(text)?;
    let all = fields(&lines);
    all.iter().find(|f| f.key == key).map(value_of)
}

impl Package {
    /// Whether the header marks the skill as `internal`: a part of a larger tool, which skill
    /// installers leave out of what they offer.
    #[must_use]
    pub fn is_internal(&self) -> bool {
        self.other.iter().any(|field| {
            let mut lines = field.lines();
            lines.next().is_some_and(|l| l.trim_end() == "metadata:")
                && lines.any(|l| {
                    l.split_once(':')
                        .is_some_and(|(k, v)| k.trim() == "internal" && v.trim() == "true")
                })
        })
    }

    /// The package `text` holds.
    ///
    /// # Errors
    /// No header, or a header without a key or a description, in words a person reads.
    pub fn read(text: &str) -> Result<Self, String> {
        let (lines, body) =
            split(text).ok_or_else(|| format!("{SKILL_FILE} does not open with a --- header"))?;
        let all = fields(&lines);
        let get = |k: &str| all.iter().find(|f| f.key == k).map(value_of);
        let key = get("name")
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| format!("the header of {SKILL_FILE} does not name the skill"))?;
        if key.contains(['\n', '\r']) {
            return Err(format!("the name in {SKILL_FILE} is not one line"));
        }
        let description = get("description")
            .filter(|d| !d.trim().is_empty())
            .ok_or_else(|| format!("the header of {SKILL_FILE} does not describe the skill"))?;
        Ok(Self {
            key: key.trim().to_owned(),
            description: description.trim().to_owned(),
            instructions: body.replace("\r\n", "\n").trim().to_owned(),
            other: all
                .iter()
                .filter(|f| !matches!(f.key, "name" | "description"))
                .map(|f| f.lines.join("\n"))
                .collect(),
        })
    }

    /// The package as its `SKILL.md` text: the key and the description first, then every other
    /// header field as it was written, then the instructions.
    #[must_use]
    pub fn write(&self) -> String {
        let quoted = |s: &str| {
            format!(
                "\"{}\"",
                s.replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
            )
        };
        let mut out = format!(
            "---\nname: {}\ndescription: {}\n",
            self.key,
            quoted(&self.description)
        );
        for field in &self.other {
            out.push_str(field);
            out.push('\n');
        }
        out.push_str("---\n");
        let body = self.instructions.trim();
        if !body.is_empty() {
            out.push('\n');
            out.push_str(body);
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_reads_its_header_in_every_way_a_skill_writes_it() {
        let plain = Package::read("---\nname: pdf\ndescription: Read and fill PDF forms.\n---\n\n# PDF\n\nUse forms.md.\n")
            .expect("it reads");
        assert_eq!(
            (plain.key.as_str(), plain.description.as_str()),
            ("pdf", "Read and fill PDF forms.")
        );
        assert_eq!(plain.instructions, "# PDF\n\nUse forms.md.");
        let folded = Package::read(
            "---\r\nname: 'it''s'\r\ndescription: >\r\n  Two lines\r\n  folded.\r\nlicense: MIT\r\nmetadata:\r\n  version: 2\r\n---\r\nBody\r\n",
        )
        .expect("it reads");
        assert_eq!(
            (folded.key.as_str(), folded.description.as_str()),
            ("it's", "Two lines folded.")
        );
        assert_eq!(folded.other, ["license: MIT", "metadata:\n  version: 2"]);
        let quoted = Package::read("---\nname: q\ndescription: \"Say \\\"hi\\\"\"\n---\n")
            .expect("it reads");
        assert_eq!(quoted.description, "Say \"hi\"");
        assert_eq!(quoted.instructions, "");
        let running =
            Package::read("---\nname: r\ndescription: one\n  two\n---\n").expect("it reads");
        assert_eq!(running.description, "one two");
        for bad in [
            "no header",
            "---\nname: x\n",
            "---\ndescription: d\n---\n",
            "---\nname: x\n---\n",
        ] {
            assert!(Package::read(bad).is_err(), "{bad:?} was read");
        }
    }

    #[test]
    fn a_skill_is_internal_only_when_its_metadata_says_so() {
        let of = |header: &str| {
            Package::read(&format!("---\nname: a\ndescription: b\n{header}---\n"))
                .expect("it reads")
                .is_internal()
        };
        assert!(of(
            "license: MIT\nmetadata:\n  version: 1\n  internal: true\n"
        ));
        assert!(!of("metadata:\n  internal: false\n"));
        assert!(!of("internal: true\n"));
        assert!(!of(""));
    }

    #[test]
    fn a_written_package_reads_back_with_its_other_fields_kept() {
        let read = Package::read("---\nname: pdf\ndescription: Old.\nallowed-tools: Read\nmetadata:\n  a: b\n---\nOld body.\n")
            .expect("it reads");
        let changed = Package {
            key: "my-pdf".into(),
            description: "Fill \"forms\" \\ fast.".into(),
            instructions: "New body.\n\nSee forms.md.".into(),
            ..read
        };
        let text = changed.write();
        assert_eq!(Package::read(&text), Ok(changed));
        assert!(text.contains("allowed-tools: Read\nmetadata:\n  a: b\n"));
    }
}
