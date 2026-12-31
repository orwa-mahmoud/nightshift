//! The history of a shift's contract and of its gates: each text as the shift began with it, and after
//! every change since, with who made the change and when.

use serde_json::{json, Value};

/// What has a history of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Contract,
    Gates,
}

impl Part {
    pub const ALL: [Self; 2] = [Self::Contract, Self::Gates];

    /// Its name in the record, and in the shift log.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Contract => "contract",
            Self::Gates => "gates",
        }
    }
}

/// One text the record keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub part: Part,
    pub text: String,
    /// Who changed it to this and when, in UTC; `None` for the text a history begins with, and for one
    /// Nightshift wrote another way without a change of what it asks.
    pub change: Option<(String, String)>,
}

/// One change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub by: String,
    pub at: String,
    pub before: String,
    pub after: String,
}

/// The changes of a shift's contract and of its gates, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    pub contract: Vec<Change>,
    pub gates: Vec<Change>,
}

impl History {
    #[must_use]
    pub fn of(kept: &[Kept]) -> Self {
        Self {
            contract: changes(kept, Part::Contract),
            gates: changes(kept, Part::Gates),
        }
    }
}

/// The line of the record for `kept`.
#[must_use]
pub fn line(kept: &Kept) -> String {
    let mut said = json!({ "part": kept.part.key(), "text": kept.text });
    if let Some((by, at)) = &kept.change {
        said["by"] = json!(by);
        said["at"] = json!(at);
    }
    format!("{said}\n")
}

/// The texts a record holds, in order. A line that was cut short is passed over.
#[must_use]
pub fn read(record: &str) -> Vec<Kept> {
    record
        .lines()
        .filter_map(|line| {
            let said: Value = serde_json::from_str(line).ok()?;
            let words = |key: &str| said.get(key).and_then(Value::as_str).map(str::to_owned);
            let part = words("part")?;
            Some(Kept {
                part: Part::ALL.into_iter().find(|p| p.key() == part)?,
                text: words("text")?,
                change: words("by").zip(words("at")),
            })
        })
        .collect()
}

/// The text of `part` as last kept.
#[must_use]
pub fn last(kept: &[Kept], part: Part) -> Option<&Kept> {
    kept.iter().rev().find(|k| k.part == part)
}

/// The changes of `part`, oldest first.
fn changes(kept: &[Kept], part: Part) -> Vec<Change> {
    let mut before = "";
    let mut out = Vec::new();
    for one in kept.iter().filter(|k| k.part == part) {
        if let Some((by, at)) = &one.change {
            out.push(Change {
                by: by.clone(),
                at: at.clone(),
                before: before.to_owned(),
                after: one.text.clone(),
            });
        }
        before = &one.text;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_has_its_own_changes_with_the_text_before_and_after() {
        let kept = |part, text: &str, change: Option<(&str, &str)>| {
            line(&Kept {
                part,
                text: text.to_owned(),
                change: change.map(|(by, at)| (by.to_owned(), at.to_owned())),
            })
        };
        let record = [
            kept(Part::Contract, "Ask Mina.", None),
            kept(Part::Gates, "- `make`", None),
            kept(Part::Gates, "", Some(("hand", "2026-12-31T10:00:00Z"))),
            kept(Part::Contract, "Ask Mina\nfirst.", None),
            kept(
                Part::Contract,
                "Ask Omar.",
                Some(("Ada", "2026-12-31T11:00:00Z")),
            ),
            "{\"part\":\"gates\",\"te".to_owned(),
        ]
        .concat();
        let kept = read(&record);
        let contract = changes(&kept, Part::Contract);
        assert_eq!(contract.len(), 1);
        assert_eq!(contract[0].before, "Ask Mina\nfirst.");
        assert_eq!(contract[0].after, "Ask Omar.");
        assert_eq!(contract[0].by, "Ada");
        let gates = changes(&kept, Part::Gates);
        assert_eq!((gates.len(), gates[0].after.as_str()), (1, ""));
        assert_eq!(gates[0].before, "- `make`");
    }
}
