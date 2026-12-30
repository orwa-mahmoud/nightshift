//! What removing files gives back. Two names of one file, and copies that share their blocks, hold the
//! same room: it comes back only when the last of them goes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign};

use serde_json::{json, Value};

use crate::bytes::size;

/// The room a removal gives back: at least one figure and at most the other. They are the same where
/// the disk can tell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Freed {
    pub least: u64,
    pub most: u64,
}

impl Freed {
    #[must_use]
    pub const fn exactly(bytes: u64) -> Self {
        Self {
            least: bytes,
            most: bytes,
        }
    }

    #[must_use]
    pub const fn up_to(bytes: u64) -> Self {
        Self {
            least: 0,
            most: bytes,
        }
    }

    /// As the app reads it.
    #[must_use]
    pub fn json(self) -> Value {
        json!({ "least": self.least, "most": self.most })
    }

    #[must_use]
    pub const fn is_exact(self) -> bool {
        self.least == self.most
    }
}

/// As a person reads it: `30.0 MB`, or `up to 30.0 MB` where the disk cannot tell.
impl fmt::Display for Freed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.is_exact() {
            f.write_str("up to ")?;
        }
        f.write_str(&size(self.most))
    }
}

impl Add for Freed {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            least: self.least + other.least,
            most: self.most + other.most,
        }
    }
}

impl AddAssign for Freed {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sum for Freed {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), Add::add)
    }
}

/// One of several that hold the same room: what they hold, by the disk's own number for it, and how
/// many there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OneOf {
    pub which: (u64, u64),
    pub count: u64,
}

/// The room of one file, and who else holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    /// The room it takes.
    pub room: u64,
    /// The part of it that nothing else holds; `None` where the disk cannot tell.
    pub own: Option<u64>,
    /// The names of the file, when it has several.
    pub names: Option<OneOf>,
    /// The copies that share all its blocks, itself among them, when the disk tells of several.
    pub copies: Option<OneOf>,
}

impl Held {
    /// What removing this one alone gives back.
    #[must_use]
    pub fn alone(&self) -> Freed {
        if self.names.is_some() {
            return Freed::default();
        }
        self.own.map_or(Freed::up_to(self.room), Freed::exactly)
    }
}

/// Those of several that a removal takes, and the parts they are in.
#[derive(Debug, Clone)]
struct Taken<P> {
    held: Held,
    seen: u64,
    parts: BTreeSet<P>,
}

impl<P> Taken<P> {
    /// Whether none of them is left, so that what they hold comes back.
    const fn is_all(&self, of: OneOf) -> bool {
        self.seen >= of.count
    }
}

type Shared<P> = BTreeMap<(u64, u64), Taken<P>>;

fn gather<P: Ord>(all: &mut Shared<P>, one: OneOf, held: Held, parts: BTreeSet<P>) {
    let taken = all.entry(one.which).or_insert_with(|| Taken {
        held,
        seen: 0,
        parts: BTreeSet::new(),
    });
    taken.seen += 1;
    taken.parts.extend(parts);
}

/// What a removal takes, each file in the part `P` it belongs to. It tells what comes back when a part
/// goes, and what comes back only when several go together.
#[derive(Debug, Clone)]
pub struct Removal<P> {
    freed: BTreeMap<BTreeSet<P>, Freed>,
    names: Shared<P>,
    copies: Shared<P>,
}

impl<P> Default for Removal<P> {
    fn default() -> Self {
        Self {
            freed: BTreeMap::new(),
            names: BTreeMap::new(),
            copies: BTreeMap::new(),
        }
    }
}

impl<P: Ord> Removal<P> {
    /// Take one file, folder or link, which belongs to `part`. Each name of a file is taken by itself.
    pub fn take(&mut self, part: P, held: Held) {
        let parts = BTreeSet::from([part]);
        match held.names {
            Some(one) => gather(&mut self.names, one, held, parts),
            None => self.take_file(parts, held),
        }
    }

    /// Take a file none of whose names is left.
    fn take_file(&mut self, parts: BTreeSet<P>, held: Held) {
        match held.copies {
            Some(one) => gather(&mut self.copies, one, held, parts),
            None => self.gives(
                parts,
                Freed {
                    least: held.own.unwrap_or(0),
                    most: held.room,
                },
            ),
        }
    }

    fn gives(&mut self, parts: BTreeSet<P>, freed: Freed) {
        if freed.most > 0 {
            *self.freed.entry(parts).or_default() += freed;
        }
    }

    /// What comes back once every part of a set has gone, beside what its smaller sets give back.
    #[must_use]
    pub fn by_parts(mut self) -> BTreeMap<BTreeSet<P>, Freed> {
        for taken in std::mem::take(&mut self.names).into_values() {
            if taken.held.names.is_some_and(|one| taken.is_all(one)) {
                self.take_file(taken.parts, taken.held);
            }
        }
        for taken in std::mem::take(&mut self.copies).into_values() {
            // Another file may still hold a part of what they shared, which the disk does not tell.
            if taken.held.copies.is_some_and(|one| taken.is_all(one)) {
                self.gives(taken.parts, Freed::up_to(taken.held.room));
            }
        }
        self.freed
    }

    /// What comes back when all of it goes.
    #[must_use]
    pub fn total(self) -> Freed {
        self.by_parts().into_values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::{Freed, Held, OneOf, Removal};
    use std::collections::BTreeSet;

    const fn file(room: u64, own: u64) -> Held {
        Held {
            room,
            own: Some(own),
            names: None,
            copies: None,
        }
    }

    const fn copy(which: u64, count: u64) -> Held {
        Held {
            copies: Some(OneOf {
                which: (1, which),
                count,
            }),
            ..file(100, 0)
        }
    }

    const fn name(which: u64, count: u64) -> Held {
        Held {
            names: Some(OneOf {
                which: (1, which),
                count,
            }),
            ..file(100, 100)
        }
    }

    fn taken(all: &[(&'static str, Held)]) -> Removal<&'static str> {
        let mut removal = Removal::default();
        for (part, held) in all {
            removal.take(*part, *held);
        }
        removal
    }

    #[test]
    fn what_something_else_still_holds_does_not_come_back() {
        let some = taken(&[("a", file(50, 50)), ("a", copy(1, 2)), ("a", name(2, 3))]);
        assert_eq!(some.total(), Freed::exactly(50));
        assert_eq!(copy(1, 2).alone(), Freed::exactly(0));
        assert_eq!(name(2, 3).alone(), Freed::exactly(0));
    }

    #[test]
    fn what_two_parts_share_comes_back_once_and_only_when_both_go() {
        let both = taken(&[
            ("a", name(1, 2)),
            ("b", name(1, 2)),
            ("a", copy(2, 2)),
            ("b", copy(2, 2)),
            ("b", file(7, 7)),
        ]);
        let parts = both.clone().by_parts();
        assert_eq!(parts[&BTreeSet::from(["b"])], Freed::exactly(7));
        let shared = parts[&BTreeSet::from(["a", "b"])];
        assert_eq!((shared.least, shared.most), (100, 200));
        assert_eq!(parts.len(), 2);
        assert_eq!(both.total().most, 207);
    }

    #[test]
    fn where_the_disk_cannot_tell_the_figure_is_a_most() {
        let untold = Held {
            own: None,
            ..file(3_000_000, 0)
        };
        assert_eq!(taken(&[("a", untold)]).total().to_string(), "up to 3.0 MB");
        assert_eq!(untold.alone(), Freed::up_to(3_000_000));
        assert_eq!(Freed::exactly(3_000_000).to_string(), "3.0 MB");
    }
}
