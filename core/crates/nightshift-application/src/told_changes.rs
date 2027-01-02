//! What changed among the records, for a program that hears of every change: the app, which watches the
//! record folders. A folder that none was told of stands as it was last looked at, so nothing looks
//! through it again. The system can tell late, so that holds only for a while, and every other program
//! looks each time.

use std::collections::BTreeMap;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::system::clock;

/// How long a folder stands when no change in it was told.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

/// The most changes remembered one by one.
const MOST: usize = 1000;

static LISTENS: AtomicBool = AtomicBool::new(false);

/// What changed lately, and when it was told last.
static LATELY: Mutex<Lately> = Mutex::new(Lately {
    all: None,
    paths: BTreeMap::new(),
});

struct Lately {
    /// When any folder at all may have changed.
    all: Option<Instant>,
    paths: BTreeMap<PathBuf, Instant>,
}

impl Lately {
    fn note(&mut self, path: &Path, now: Instant) {
        if self.paths.len() >= MOST {
            self.paths
                .retain(|_, at| now.duration_since(*at) < LOOK_AGAIN);
        }
        if self.paths.len() >= MOST {
            self.paths.clear();
            self.all = Some(now);
        } else {
            self.paths.insert(path.to_path_buf(), now);
        }
    }

    /// Whether nothing of `folder` was told to have changed since it was looked at, at `looked`.
    fn stands(&self, folder: &Path, looked: Instant, now: Instant) -> bool {
        now.duration_since(looked) < LOOK_AGAIN
            && self.all.is_none_or(|at| at < looked)
            && !self.told_of(folder).any(|at| at >= looked)
    }

    /// When each change in `folder`, to it or to a folder above it was told. Paths sort by their parts,
    /// so those in a folder follow it.
    fn told_of<'a>(&'a self, folder: &'a Path) -> impl Iterator<Item = Instant> + 'a {
        let above = folder
            .ancestors()
            .skip(1)
            .filter_map(|path| self.paths.get(path));
        let within = self
            .paths
            .range::<Path, _>((Bound::Included(folder), Bound::Unbounded))
            .take_while(move |(path, _)| path.starts_with(folder))
            .map(|(_, at)| at);
        above.chain(within).copied()
    }
}

fn lately() -> MutexGuard<'static, Lately> {
    LATELY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From now on this program tells every change it hears of.
pub fn listen() {
    all_changed();
    LISTENS.store(true, Ordering::Release);
}

/// Whether this program hears of the changes.
pub(crate) fn listens() -> bool {
    LISTENS.load(Ordering::Acquire)
}

/// Something changed at `path`.
pub fn changed(path: &Path) {
    if listens() {
        lately().note(path, clock::instant());
    }
}

/// Anything may have changed.
pub fn all_changed() {
    lately().all = Some(clock::instant());
}

/// Whether `folder` stands as it was when it was looked at, at `looked`.
pub(crate) fn stands(folder: &Path, looked: Instant) -> bool {
    listens() && lately().stands(folder, looked, clock::instant())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stands_until_a_change_in_it_or_above_it_is_told_or_it_was_looked_at_long_ago() {
        let looked = Instant::now();
        let later = looked + Duration::from_secs(1);
        let night = Path::new("/p/shifts/night");
        let mut lately = Lately {
            all: None,
            paths: BTreeMap::new(),
        };
        let mut after = |path: &str| {
            lately.paths.clear();
            lately.note(Path::new(path), later);
            lately.stands(night, looked, later)
        };
        assert!(after("/p/shifts/dawn/contract.md"));
        assert!(after("/p/shifts/nightly/contract.md"));
        assert!(!after("/p/shifts/night/items/01.md"));
        assert!(!after("/p/shifts"), "the folder above it was moved");

        lately.paths.clear();
        assert!(lately.stands(night, looked, later));
        assert!(!lately.stands(night, looked, looked + LOOK_AGAIN));
        for n in 0..=MOST {
            lately.note(&PathBuf::from(format!("/p/archive/{n}")), later);
        }
        assert!(!lately.stands(night, looked, later), "too many to remember");
    }
}
