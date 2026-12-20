//! The lifecycle of every file the layout names: what kind of file it is, who writes it, what
//! proves it is safely kept or when it may go, and what it is made from. Every producer and
//! Cleaner read it from `file-lifecycle.tsv`, the one table that says so.

use std::collections::BTreeMap;

use crate::layout::LayoutTable;

/// What kind of file a key is, as cleanup must treat it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lifecycle {
    /// Scratch a step makes and needs no more once that step ends.
    Temporary,
    /// What a running or interrupted shift needs to go on, restart or recover.
    Operational,
    /// The record of what happened, kept and filed with its shift.
    Historical,
    /// Rebuilt from other files at any time.
    Derived,
    /// The owner's own settings and writing; nothing but the owner removes it.
    Personal,
}

impl Lifecycle {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "temporary" => Self::Temporary,
            "operational" => Self::Operational,
            "historical" => Self::Historical,
            "derived" => Self::Derived,
            "personal" => Self::Personal,
            _ => return None,
        })
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Temporary => "temporary",
            Self::Operational => "operational",
            Self::Historical => "historical",
            Self::Derived => "derived",
            Self::Personal => "personal",
        }
    }
}

/// Who produces a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    Owner,
    Model,
    Core,
    /// The agent's host CLI.
    Host,
}

impl Writer {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "owner" => Self::Owner,
            "model" => Self::Model,
            "core" => Self::Core,
            "host" => Self::Host,
            _ => return None,
        })
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Model => "model",
            Self::Core => "core",
            Self::Host => "host",
        }
    }
}

/// When Cleaner may take a leftover of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// Never: only its producer or the owner removes it.
    Kept,
    /// Its shift finished or was filed, and nothing works on it.
    ShiftEnded,
    /// The process that holds it is gone.
    HolderExited,
    /// No provisioning transaction is open.
    ProvisionSettled,
    /// No watchman runs.
    WatchmanGone,
}

impl Release {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "kept" => Self::Kept,
            "shift-ended" => Self::ShiftEnded,
            "holder-exited" => Self::HolderExited,
            "provision-settled" => Self::ProvisionSettled,
            "watchman-gone" => Self::WatchmanGone,
            _ => return None,
        })
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::ShiftEnded => "shift-ended",
            Self::HolderExited => "holder-exited",
            Self::ProvisionSettled => "provision-settled",
            Self::WatchmanGone => "watchman-gone",
        }
    }
}

/// One key's lifecycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClass {
    pub key: String,
    pub lifecycle: Lifecycle,
    pub writer: Writer,
    /// What proves the file is safely kept, or when it may go.
    pub persisted: String,
    /// The keys it is made from.
    pub depends: Vec<String>,
    /// When Cleaner may take a leftover of it; only a temporary key is ever released.
    pub release: Release,
}

/// Why the table cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    /// A row that does not read: its line and text.
    Row(usize, String),
    /// A key the layout names that has no lifecycle, or one the layout does not name.
    Unmatched(String),
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Row(line, text) => {
                write!(f, "file-lifecycle.tsv line {line}: cannot read row {text:?}")
            }
            Self::Unmatched(key) => write!(
                f,
                "file-lifecycle.tsv and state-layout.tsv disagree about {key}: every file and folder key has exactly one lifecycle"
            ),
        }
    }
}

impl std::error::Error for TableError {}

/// Every key's lifecycle, read from the table's text and matched against `layout`: each file or
/// folder key the layout names has exactly one row, and each row names such a key.
///
/// # Errors
/// A row that does not read, or a key on one side only.
pub fn parse(text: &str, layout: &LayoutTable) -> Result<BTreeMap<String, FileClass>, TableError> {
    let mut out = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || TableError::Row(index + 1, line.to_owned());
        let f: Vec<&str> = line.split('\t').collect();
        let [key, lifecycle, writer, persisted, depends, release] = f.as_slice() else {
            return Err(bad());
        };
        let lifecycle = Lifecycle::parse(lifecycle).ok_or_else(bad)?;
        let release = Release::parse(release).ok_or_else(bad)?;
        // Whatever is not scratch is never Cleaner's to take.
        if lifecycle != Lifecycle::Temporary && release != Release::Kept {
            return Err(bad());
        }
        let class = FileClass {
            key: (*key).to_owned(),
            lifecycle,
            release,
            writer: Writer::parse(writer).ok_or_else(bad)?,
            persisted: (*persisted).to_owned(),
            depends: if *depends == "-" {
                Vec::new()
            } else {
                depends.split(' ').map(str::to_owned).collect()
            },
        };
        if key.is_empty() || persisted.is_empty() || out.insert(class.key.clone(), class).is_some()
        {
            return Err(bad());
        }
    }
    let keyed: std::collections::BTreeSet<&str> = layout
        .rows()
        .iter()
        .filter(|r| {
            matches!(
                r.kind,
                crate::layout::RowKind::File | crate::layout::RowKind::Dir
            )
        })
        .map(|r| r.key.as_str())
        .collect();
    if let Some(key) = keyed
        .iter()
        .find(|k| !out.contains_key(**k))
        .map(|k| (*k).to_owned())
        .or_else(|| out.keys().find(|k| !keyed.contains(k.as_str())).cloned())
    {
        return Err(TableError::Unmatched(key));
    }
    if let Some(dep) = out
        .values()
        .flat_map(|c| c.depends.iter())
        .find(|d| !out.contains_key(*d))
    {
        return Err(TableError::Unmatched(dep.clone()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{parse, Lifecycle, TableError};
    use crate::layout::LayoutTable;

    fn layout() -> LayoutTable {
        LayoutTable::parse("a\t0\ta.md\tfile\nb\t0\tb\tdir\nf\t0\ta#x\tfield\n").expect("reads")
    }

    #[test]
    fn every_file_key_has_one_lifecycle() {
        let table = parse(
            "# c\na\ttemporary\tcore\tthe step ends\t-\tshift-ended\nb\tderived\tcore\trebuilt\ta\tkept\n",
            &layout(),
        )
        .expect("reads");
        assert_eq!(table["a"].lifecycle, Lifecycle::Temporary);
        assert_eq!(table["b"].depends, ["a"]);
        assert_eq!(
            parse("a\ttemporary\tcore\tx\t-\tkept\n", &layout()),
            Err(TableError::Unmatched("b".into()))
        );
        assert!(matches!(
            parse(
                "a\tsoon\tcore\tx\t-\tkept\nb\tderived\tcore\tx\t-\tkept\n",
                &layout()
            ),
            Err(TableError::Row(1, _))
        ));
        assert_eq!(
            parse(
                "a\ttemporary\tcore\tx\tz\tkept\nb\tderived\tcore\tx\t-\tkept\n",
                &layout()
            ),
            Err(TableError::Unmatched("z".into()))
        );
        // Only scratch is ever released: a derived key released for Cleaner does not read.
        assert!(matches!(
            parse(
                "a\ttemporary\tcore\tx\t-\tshift-ended\nb\tderived\tcore\tx\t-\tshift-ended\n",
                &layout()
            ),
            Err(TableError::Row(2, _))
        ));
    }
}
