//! A fact about an installed copy that code compares: its version.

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
    use super::version_at_least;

    #[test]
    fn a_version_is_compared_number_by_number() {
        assert!(
            version_at_least("0.55.0", "0.53.0")
                && !version_at_least("0.52.9", "0.53.0")
                && version_at_least("1.0", "1.0.0")
        );
    }
}
