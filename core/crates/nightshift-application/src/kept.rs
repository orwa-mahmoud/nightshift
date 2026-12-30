//! What was read from a folder of records or from one file, kept while it stands as it stood then. A filed
//! shift changes no more and a paused one seldom, and the pages ask for them again and again.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::system::{clock, fs};

/// How long after a file was written a later writing of it can still carry the same time, on a disk
/// that keeps the time in steps this long.
const SAME_TIME: Duration = Duration::from_secs(2);

/// What was read, each beside the state its folder was in then.
type Read<K, T> = BTreeMap<K, (u64, Arc<T>)>;

/// The readings of one kind, by the key each is asked for.
pub(crate) struct Kept<K, T>(Mutex<Read<K, T>>);

impl<K: Ord, T: Clone> Kept<K, T> {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    fn all(&self) -> MutexGuard<'_, Read<K, T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `key` names: as it was last read from `dir` while that folder, or file, stands as it did,
    /// else as `read` reads it. An answer that `lasts` refuses, since more than the folder says it, is
    /// read each time.
    pub(crate) fn or_read<E>(
        &self,
        key: K,
        dir: &Path,
        lasts: impl FnOnce(&T) -> bool,
        read: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let stamp = stamp_of(dir);
        let held = self
            .all()
            .get(&key)
            .filter(|(then, _)| stamp == Some(*then))
            .map(|(_, kept)| Arc::clone(kept));
        if let Some(kept) = held {
            return Ok(kept.as_ref().clone());
        }
        let answer = read()?;
        match stamp.filter(|_| lasts(&answer)) {
            Some(stamp) => self.all().insert(key, (stamp, Arc::new(answer.clone()))),
            None => self.all().remove(&key),
        };
        Ok(answer)
    }
}

/// The state of every file and folder in `dir`, or `None` when it cannot be told or one was written
/// just now.
fn stamp_of(dir: &Path) -> Option<u64> {
    let mut hash = DefaultHasher::new();
    let mut last = SystemTime::UNIX_EPOCH;
    fs::walk(dir, |path, facts| {
        path.hash(&mut hash);
        (facts.len, facts.modified, facts.created).hash(&mut hash);
        last = facts.modified.map_or(last, |at| last.max(at));
    })
    .ok()?;
    let is_settled = clock::now()
        .duration_since(last)
        .is_ok_and(|since| since > SAME_TIME);
    is_settled.then(|| hash.finish())
}

/// Windows lets no program set a folder's time as these do.
#[cfg(all(test, unix))]
mod tests {
    use std::convert::Infallible;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use super::Kept;

    fn written(file: &Path, text: &str, ago: u64) {
        std::fs::write(file, text).expect("the record is written");
        let at = SystemTime::now() - Duration::from_secs(ago);
        for path in [file, file.parent().expect("its folder")] {
            std::fs::File::open(path)
                .and_then(|open| open.set_modified(at))
                .expect("its time is set");
        }
    }

    #[test]
    fn a_record_is_read_again_once_it_changed_and_while_it_may_still_change_unseen() {
        let dir = std::env::temp_dir().join(format!("ns-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the folder is made");
        let file = dir.join("record.md");
        let kept: Kept<&str, String> = Kept::new();
        let mut reads = 0;
        let mut ask = |lasts: bool| {
            let read = || {
                reads += 1;
                Ok::<_, Infallible>(std::fs::read_to_string(&file).expect("it reads"))
            };
            let Ok(said) = kept.or_read("one", &dir, |_| lasts, read);
            (said, reads)
        };

        written(&file, "first", 60);
        assert_eq!(ask(true), ("first".to_owned(), 1));
        assert_eq!(ask(true), ("first".to_owned(), 1));
        written(&file, "other", 50);
        assert_eq!(ask(true), ("other".to_owned(), 2));
        written(&file, "fresh", 0);
        assert_eq!(ask(true).1, 3);
        assert_eq!(ask(true).1, 4, "it was written a moment ago");
        written(&file, "moves", 40);
        assert_eq!(ask(false).1, 5);
        assert_eq!(ask(false).1, 6, "more than its folder says it");
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }
}
