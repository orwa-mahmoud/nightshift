//! The two parts of one list that has a file for each item: the one still in the shift's folder, and
//! the one the archive holds.

use std::path::PathBuf;

use super::merging::merged_list;
use super::{Pair, OLD_RECORDS_GUIDE};
use crate::record::revise::Revised;
use crate::shift::punch_file;

pub(super) struct Lists {
    live: PathBuf,
    filed: PathBuf,
    /// What each of them reads, or why one cannot be read.
    read: Result<Read, String>,
}

struct Read {
    live: String,
    filed: String,
    /// The two as one list, when they are parts of one.
    one: Option<String>,
}

impl Lists {
    /// The lists at `live` and `filed`; `from_archive` gives their texts with every link as it reads
    /// in the archive.
    pub(super) fn read(
        live: PathBuf,
        filed: PathBuf,
        from_archive: impl Fn(&str, &str) -> (String, String),
    ) -> Self {
        let text = |path: &PathBuf| {
            punch_file::read(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))
        };
        let read = text(&live).and_then(|a| {
            let b = text(&filed)?;
            let (from, to) = from_archive(&a, &b);
            Ok(Read {
                // With nothing to add, the archive's stays as it is.
                one: merged_list(&from, &to).map(|one| if one == to { b.clone() } else { one }),
                live: a,
                filed: b,
            })
        });
        Self { live, filed, read }
    }

    /// How the two stand.
    pub(super) fn pair(&self) -> Pair {
        match &self.read {
            Ok(Read {
                filed,
                one: Some(one),
                ..
            }) if one == filed => Pair::Same,
            Ok(Read { one: Some(_), .. }) => Pair::Mergeable,
            _ => Pair::Differs,
        }
    }

    /// Make them one list in the archive, and take the live one away.
    pub(super) fn merge(self) -> Result<(), String> {
        let read = self.read?;
        let one = read.one.ok_or_else(|| {
            format!(
                "a different list is already filed at {}; both are kept; {OLD_RECORDS_GUIDE}",
                self.filed.display()
            )
        })?;
        punch_file::change(&self.filed, &read.filed, &one)
            .map_err(|e| format!("{} was not written: {e}", self.filed.display()))?;
        match punch_file::remove(&self.live, &read.live) {
            Ok(Revised::Done) => Ok(()),
            Ok(Revised::Changed) => {
                Err("it changed while it was filed; file the shift again".to_owned())
            }
            Err(e) => Err(format!(
                "{} holds it, but the live copy could not be removed: {e}",
                self.filed.display()
            )),
        }
    }
}
