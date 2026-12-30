//! The names of a list that come closest to a word that is none of them, for a refusal to offer.

/// The most names one refusal offers.
const OFFERED: usize = 5;

/// How many letters are to be put in, left out or changed to make `said` into `name`.
fn apart(said: &str, name: &str) -> usize {
    let name: Vec<char> = name.chars().collect();
    let mut row: Vec<usize> = (0..=name.len()).collect();
    for (i, letter) in said.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, other) in name.iter().enumerate() {
            let changed = before + usize::from(letter != *other);
            before = row[j + 1];
            row[j + 1] = changed.min(before + 1).min(row[j] + 1);
        }
    }
    row[name.len()]
}

/// The last key of a dotted name.
pub(crate) fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Those of `names`, dotted ones, that come closest to `said`, the closest first: what holds it as a
/// part, what ends in the same key, and what is a slip of a few letters away. Capitals do not count.
#[must_use]
pub fn closest<'a>(said: &str, names: &'a [String]) -> Vec<&'a str> {
    let said = said.trim().to_lowercase();
    if said.is_empty() {
        return Vec::new();
    }
    let slips = said.chars().count() / 3;
    let mut near: Vec<(usize, &str)> = names
        .iter()
        .filter_map(|name| {
            let low = name.to_lowercase();
            if low.contains(&said) {
                return Some((0, name.as_str()));
            }
            let whole = apart(&said, &low);
            let away = if said.contains('.') {
                whole
            } else {
                whole.min(apart(&said, last(&low)))
            };
            (away <= slips || last(&said) == last(&low)).then_some((away, name.as_str()))
        })
        .collect();
    near.sort_by_key(|(away, _)| *away);
    near.truncate(OFFERED);
    near.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::closest;

    #[test]
    fn a_slip_a_part_and_a_key_in_the_wrong_block_all_lead_to_the_name() {
        let names = [
            "elevation.sudo.policy",
            "elevation.daemons.policy",
            "watchMinutes",
            "shift.commit",
            "receiptsAutoCommit",
        ]
        .map(str::to_owned);
        let first = |said: &str| closest(said, &names).first().copied();
        assert_eq!(
            first("elevation.daemon.policy"),
            Some("elevation.daemons.policy")
        );
        assert_eq!(first("watchminuts"), Some("watchMinutes"));
        assert_eq!(first("shift.watchMinutes"), Some("watchMinutes"));
        assert_eq!(
            closest("commit", &names),
            ["shift.commit", "receiptsAutoCommit"]
        );
        assert_eq!(closest("weather", &names), [] as [&str; 0]);
        assert_eq!(closest(" ", &names), [] as [&str; 0]);
    }
}
