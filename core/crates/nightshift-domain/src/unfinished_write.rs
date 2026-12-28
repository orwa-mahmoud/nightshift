//! The files beside a record that a write goes to first, by their names: a write cut off leaves one.

/// What ends the name of a file on its way to its place, after the id of the process that writes it.
const PART: &str = ".part";

/// What stands between the process and the number of its write in the name of such a file.
const NTH: char = '-';

/// The record and the process that the `.<record>.<pid>` of a file on its way names.
fn named(name: &str) -> Option<(&str, &str)> {
    let (record, pid) = name.strip_prefix('.')?.rsplit_once('.')?;
    let ours = !record.is_empty() && crate::words::is_digits(pid);
    ours.then_some((record, pid))
}

/// The record and the process of the file called `name` when it is one on its way to its place.
#[must_use]
pub fn part_of(name: &str) -> Option<(&str, &str)> {
    let name = name.strip_suffix(PART)?;
    // An earlier release gave its writes no number.
    named(name).or_else(|| named(name.rsplit_once(NTH)?.0))
}

/// As [`part_of`], for the name earlier releases gave such a file.
#[must_use]
pub fn earlier_part_of(name: &str) -> Option<(&str, &str)> {
    named(name)
}

/// The name of the file a write of the record `name` goes to first: the `nth` write of the process `pid`.
#[must_use]
pub fn part_for(name: &str, pid: u32, nth: u32) -> String {
    format!(".{name}.{pid}{NTH}{nth}{PART}")
}
