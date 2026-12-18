//! The app's screens as a core chooses among them. The screens carry their own version and the
//! digest of the contract they were built against; a core serves the newest set whose contract is
//! its own, so screens released alone reach every core they fit and no other.

use std::cmp::Ordering;

/// A screens version in order: dot-separated numbers, compared number by number, and an optional
/// pre-release tag after a hyphen, which sorts before the release it leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: Vec<u64>,
    pre: Option<String>,
}

impl Version {
    /// `text` as a version; `None` for anything else, so a version is always safe as a folder
    /// name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (numbers, pre) = match text.split_once('-') {
            Some((numbers, pre)) => (numbers, Some(pre)),
            None => (text, None),
        };
        let pre_ok = |p: &str| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        };
        if pre.is_some_and(|p| !pre_ok(p)) {
            return None;
        }
        let numbers = numbers
            .split('.')
            .map(|n| {
                (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| n.parse::<u64>().ok())
                    .flatten()
            })
            .collect::<Option<Vec<u64>>>()?;
        Some(Self {
            numbers,
            pre: pre.map(str::to_owned),
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers
            .cmp(&other.numbers)
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Where a set of screens is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The per-user store `ns install-ui` fills.
    Store,
    /// Beside the core, in the plugin copy that runs it.
    Shipped,
}

/// One installed set of screens, as its manifest describes it. A set whose manifest cannot be read
/// has an empty version and contract, and so fits no core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screens {
    pub version: String,
    pub contract: String,
    pub origin: Origin,
}

/// What became of the version a person pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// No version is pinned.
    Unset,
    /// The pinned version is installed and served, whatever its contract.
    Served,
    /// The pinned version is not installed, so the choice was made as if none were pinned.
    Missing,
}

/// Which screens a core serves, by position in the candidates it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The set to serve; `None` when no set can be served.
    pub served: Option<usize>,
    /// Whether the served set was built for the core's contract.
    pub fits: bool,
    /// The sets passed over for their contract, newest first: every set newer than the served one
    /// that fits another core, or every other set when none fits.
    pub skipped: Vec<usize>,
    pub pin: Pin,
}

/// Choose among `candidates` for a core whose contract is `contract`. A pinned version that is
/// installed is served as it is. Otherwise the newest version built for `contract` is served, the
/// earlier candidate when two carry the same version; when none fits, the shipped set is the one
/// left to serve, and it does not fit.
#[must_use]
pub fn choose(candidates: &[Screens], contract: &str, pinned: Option<&str>) -> Choice {
    let mut pin = Pin::Unset;
    if let Some(version) = pinned {
        if let Some(i) = candidates.iter().position(|c| c.version == version) {
            return Choice {
                served: Some(i),
                fits: candidates[i].contract == contract,
                skipped: Vec::new(),
                pin: Pin::Served,
            };
        }
        pin = Pin::Missing;
    }
    let versions: Vec<Option<Version>> = candidates
        .iter()
        .map(|c| Version::parse(&c.version))
        .collect();
    let mut best: Option<usize> = None;
    for (i, candidate) in candidates.iter().enumerate() {
        if candidate.contract != contract || versions[i].is_none() {
            continue;
        }
        if best.is_none_or(|b| versions[i] > versions[b]) {
            best = Some(i);
        }
    }
    // With nothing built for this core, the shipped screens are the ones left to serve.
    let served = best.or_else(|| candidates.iter().position(|c| c.origin == Origin::Shipped));
    let mut skipped: Vec<usize> = (0..candidates.len())
        .filter(|&i| match best {
            Some(b) => candidates[i].contract != contract && versions[i] > versions[b],
            None => Some(i) != served,
        })
        .collect();
    skipped.sort_by(|&a, &b| versions[b].cmp(&versions[a]));
    Choice {
        served,
        fits: best.is_some(),
        skipped,
        pin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = "ours";

    fn set(version: &str, contract: &str, origin: Origin) -> Screens {
        Screens {
            version: version.to_owned(),
            contract: contract.to_owned(),
            origin,
        }
    }

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_order_number_by_number_not_as_text() {
        assert!(version("0.10.0") > version("0.9.0"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version("1.2.10") > version("1.2.9"));
        assert!(version("1.2.0") > version("1.2"));
        assert_eq!(version("1.2.3"), version("1.2.3"));
    }

    #[test]
    fn a_pre_release_sorts_before_its_release() {
        assert!(version("1.0.0") > version("1.0.0-rc.1"));
        assert!(version("1.0.0-rc.1") > version("0.9.0"));
        assert!(version("1.0.0-rc.2") > version("1.0.0-rc.1"));
    }

    #[test]
    fn only_a_version_parses() {
        for bad in [
            "",
            ".",
            "1.",
            ".1",
            "1..2",
            "v1.0.0",
            "1.0.0-",
            "../1",
            "1/2",
            "1.0 ",
            "latest",
            "1.0.0-a/b",
            "+1",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_newest_compatible_version_wins_wherever_it_is() {
        let sets = [
            set("0.9.0", OURS, Origin::Store),
            set("0.10.0", OURS, Origin::Store),
            set("0.2.0", OURS, Origin::Shipped),
        ];
        let choice = choose(&sets, OURS, None);
        assert_eq!(choice.served, Some(1));
        assert!(choice.fits);
        assert_eq!(choice.skipped, Vec::<usize>::new());
        assert_eq!(choice.pin, Pin::Unset);

        let shipped_newest = [
            set("0.9.0", OURS, Origin::Store),
            set("1.0.0", OURS, Origin::Shipped),
        ];
        assert_eq!(choose(&shipped_newest, OURS, None).served, Some(1));
    }

    #[test]
    fn a_newer_incompatible_version_is_skipped_for_the_previous_compatible_one() {
        let sets = [
            set("0.8.0", "older", Origin::Store),
            set("0.9.0", OURS, Origin::Store),
            set("0.11.0", "newer", Origin::Store),
            set("0.10.0", "newer", Origin::Store),
            set("0.7.0", OURS, Origin::Shipped),
        ];
        let choice = choose(&sets, OURS, None);
        assert_eq!(choice.served, Some(1));
        assert!(choice.fits);
        assert_eq!(choice.skipped, [2, 3]);
    }

    #[test]
    fn the_shipped_screens_are_the_fallback_after_the_store() {
        let sets = [
            set("0.10.0", "newer", Origin::Store),
            set("0.7.0", OURS, Origin::Shipped),
        ];
        let choice = choose(&sets, OURS, None);
        assert_eq!(choice.served, Some(1));
        assert_eq!(choice.skipped, [0]);
    }

    #[test]
    fn the_same_version_in_two_places_is_served_from_the_first() {
        let sets = [
            set("1.0.0", OURS, Origin::Store),
            set("1.0.0", OURS, Origin::Shipped),
        ];
        assert_eq!(choose(&sets, OURS, None).served, Some(0));
    }

    #[test]
    fn when_nothing_fits_the_shipped_screens_are_served_as_a_mismatch() {
        let sets = [
            set("0.9.0", "other", Origin::Store),
            set("0.10.0", "other", Origin::Store),
            set("0.7.0", "another", Origin::Shipped),
        ];
        let choice = choose(&sets, OURS, None);
        assert_eq!(choice.served, Some(2));
        assert!(!choice.fits);
        assert_eq!(choice.skipped, [1, 0]);

        let store_only = choose(&sets[..2], OURS, None);
        assert_eq!(store_only.served, None);
        assert!(!store_only.fits);
        assert_eq!(store_only.skipped, [1, 0]);

        assert_eq!(choose(&[], OURS, None).served, None);
    }

    #[test]
    fn screens_with_no_readable_manifest_fit_no_core() {
        let sets = [
            set("", "", Origin::Shipped),
            set("0.9.0", OURS, Origin::Store),
        ];
        assert_eq!(choose(&sets, OURS, None).served, Some(1));
        let alone = choose(&sets[..1], "", None);
        assert_eq!(alone.served, Some(0));
        assert!(!alone.fits);
    }

    #[test]
    fn a_pinned_version_is_served_even_when_newer_ones_fit_or_it_does_not() {
        let sets = [
            set("0.9.0", OURS, Origin::Store),
            set("0.10.0", OURS, Origin::Store),
            set("0.8.0", "other", Origin::Store),
        ];
        let earlier = choose(&sets, OURS, Some("0.9.0"));
        assert_eq!((earlier.served, earlier.fits), (Some(0), true));
        assert_eq!(earlier.pin, Pin::Served);

        let unfit = choose(&sets, OURS, Some("0.8.0"));
        assert_eq!((unfit.served, unfit.fits), (Some(2), false));
        assert_eq!(unfit.skipped, Vec::<usize>::new());
    }

    #[test]
    fn a_pinned_version_that_is_not_installed_leaves_the_usual_choice() {
        let sets = [
            set("0.9.0", OURS, Origin::Store),
            set("0.10.0", OURS, Origin::Store),
        ];
        let choice = choose(&sets, OURS, Some("0.5.0"));
        assert_eq!(choice.served, Some(1));
        assert_eq!(choice.pin, Pin::Missing);
    }
}
