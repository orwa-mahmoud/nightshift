//! How a number of bytes is written for a person.

/// A size on the disk as a person reads it: `133.4 MB`, `512 bytes`.
#[must_use]
pub fn size(bytes: u64) -> String {
    in_steps_of(1_000, bytes)
}

/// An amount of memory as a person reads it, so a computer sold with 16 GB reads as `16.0 GB`.
#[must_use]
pub fn memory(bytes: u64) -> String {
    in_steps_of(1_024, bytes)
}

fn in_steps_of(step: u64, bytes: u64) -> String {
    let units = [
        (step * step * step, "GB"),
        (step * step, "MB"),
        (step, "KB"),
    ];
    units.iter().find(|(unit, _)| bytes >= *unit).map_or_else(
        || format!("{bytes} bytes"),
        |(unit, name)| {
            let tenths = bytes.saturating_mul(10) / unit;
            format!("{}.{} {name}", tenths / 10, tenths % 10)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{memory, size};

    #[test]
    fn memory_is_told_as_it_is_sold_and_the_disk_in_thousands() {
        assert_eq!(memory(17_179_869_184), "16.0 GB");
        assert_eq!(size(17_179_869_184), "17.1 GB");
    }
}
