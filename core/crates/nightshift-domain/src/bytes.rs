//! How a number of bytes is written for a person.

/// A size as a person reads it: `133.4 MB`, `512 bytes`.
#[must_use]
pub fn size(bytes: u64) -> String {
    const STEP: u64 = 1_000;
    let units = [
        (STEP * STEP * STEP, "GB"),
        (STEP * STEP, "MB"),
        (STEP, "KB"),
    ];
    units.iter().find(|(unit, _)| bytes >= *unit).map_or_else(
        || format!("{bytes} bytes"),
        |(unit, name)| {
            let tenths = bytes / (unit / 10);
            format!("{}.{} {name}", tenths / 10, tenths % 10)
        },
    )
}
