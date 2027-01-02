//! What was read from a folder of records or from one file, kept while it stands as it stood then. A filed
//! shift changes no more and a paused one seldom, and the pages ask for them again and again.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use crate::system::{clock, fs};
use crate::told_changes;

/// How long after a file was written a later writing of it can still carry the same time, on a disk
/// that keeps the time in steps this long.
const SAME_TIME: Duration = Duration::from_secs(2);

/// How long nothing in a folder was written before it counts as at rest: nobody works in it.
const AT_REST: Duration = Duration::from_secs(60);

/// The state each folder at rest was in, and when it was looked at.
static LOOKED: Mutex<BTreeMap<PathBuf, (Instant, u64)>> = Mutex::new(BTreeMap::new());

/// How long an answer that does not last answers again while its folder stands as it stood and no change
/// was told: several pages ask at once when a record changes.
const JUST_READ: Duration = Duration::from_secs(1);

/// What was read.
struct Read<T> {
    /// The state its folder was in then; `None` when it could not be told.
    stamp: Option<Stamp>,
    /// Whether it answers for as long as its folder stands so.
    lasts: bool,
    /// When the folder was last looked at for it.
    at: Instant,
    answer: Arc<T>,
}

/// The state of every file and folder in a folder.
#[derive(Clone, Copy)]
struct Stamp {
    hash: u64,
    /// Whether the last change is old enough that a later one shows in `hash`.
    is_settled: bool,
}

impl<T> Read<T> {
    /// Whether it answers for its folder `dir`, which is in the state `now`.
    fn answers(&self, dir: &Path, now: Option<Stamp>) -> bool {
        let (Some(then), Some(now)) = (self.stamp, now) else {
            return false;
        };
        then.hash == now.hash && (self.lasts && then.is_settled || self.is_just_read(dir))
    }

    fn is_just_read(&self, dir: &Path) -> bool {
        clock::since(self.at) < JUST_READ && told_changes::stands(dir, self.at)
    }
}

/// The place of one reading. Who reads it holds it, so others who ask meanwhile get that answer.
type Place<T> = Arc<Mutex<Option<Read<T>>>>;

/// The readings of one kind, by the key each is asked for.
pub(crate) struct Kept<K, T>(Mutex<BTreeMap<K, Place<T>>>);

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<K: Ord, T: Clone> Kept<K, T> {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    /// What `key` names: as it was last read from `dir` while that folder, or file, stands as it did,
    /// else as `read` reads it. An answer that `lasts` refuses, since more than the folder says it,
    /// answers only those who ask at about the same time.
    pub(crate) fn or_read<E>(
        &self,
        key: K,
        dir: &Path,
        lasts: impl FnOnce(&T) -> bool,
        read: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let asked = clock::instant();
        let place = Arc::clone(held(&self.0).entry(key).or_default());
        let mut place = held(&place);
        // Somebody else began to read after this was asked, so that answer holds all there was then.
        if let Some(just) = place.as_ref().filter(|was| was.at > asked) {
            return Ok(just.answer.as_ref().clone());
        }
        let at = clock::instant();
        // What does not last is read again whatever its folder says, and that of a shift at work is
        // long to look through.
        let passes = place.as_ref().is_some_and(|was| !was.lasts);
        let stamp = if passes { None } else { stamp_of(dir) };
        let answers = |was: &&mut Read<T>| {
            if passes {
                was.is_just_read(dir)
            } else {
                was.answers(dir, stamp)
            }
        };
        if let Some(was) = place.as_mut().filter(answers) {
            if was.lasts {
                was.at = at;
            }
            return Ok(was.answer.as_ref().clone());
        }
        *place = None;
        let answer = read()?;
        let lasts = lasts(&answer);
        if told_changes::listens() || lasts && stamp.is_some_and(|stamp| stamp.is_settled) {
            *place = Some(Read {
                stamp,
                lasts,
                at,
                answer: Arc::new(answer.clone()),
            });
        }
        Ok(answer)
    }

    /// As [`Self::or_read`], for what costs less to read than to look whether its folder changed: kept
    /// only by a program that hears of the changes.
    pub(crate) fn or_read_if_told<E>(
        &self,
        key: K,
        dir: &Path,
        read: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        if told_changes::listens() {
            self.or_read(key, dir, |_| true, read)
        } else {
            read()
        }
    }

    /// What `key` names, for an answer made from whole folders, which cost more to look through than to
    /// read: as it was last read for as long as `stands` says, else as `read` reads it. `stands` names
    /// none for an answer that is not to answer again. Kept only by a program that hears of the changes.
    pub(crate) fn while_untold<E>(
        &self,
        key: K,
        stands: impl FnOnce(&T) -> Option<Holding<'_>>,
        read: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        if !told_changes::listens() {
            return read();
        }
        let asked = clock::instant();
        let place = Arc::clone(held(&self.0).entry(key).or_default());
        let mut place = held(&place);
        let answers = |was: &&Read<T>| {
            was.at > asked || stands(&was.answer).is_some_and(|holding| holding.holds(was.at))
        };
        if let Some(was) = place.as_ref().filter(answers) {
            return Ok(was.answer.as_ref().clone());
        }
        *place = None;
        let at = clock::instant();
        let answer = read()?;
        *place = Some(Read {
            stamp: None,
            lasts: false,
            at,
            answer: Arc::new(answer.clone()),
        });
        Ok(answer)
    }
}

/// How long an answer made from whole folders holds.
pub(crate) struct Holding<'a> {
    /// The folders it was made from: a change told in one of them ends it.
    pub folders: &'a [PathBuf],
    /// The longest it holds with no change told, when the moment says some of it too.
    pub at_most: Option<Duration>,
}

impl Holding<'_> {
    /// Whether an answer read at `at` holds still.
    fn holds(&self, at: Instant) -> bool {
        self.at_most.is_none_or(|most| clock::since(at) < most)
            && self.folders.iter().all(|dir| told_changes::stands(dir, at))
    }
}

/// The folder `dir` is looked through by the next who asks for what was read from it, also when no
/// change in it was told: a shift's folder holds evidence in folders of its own, and nobody tells of those.
pub(crate) fn look_again(dir: &Path) {
    held(&LOOKED).remove(dir);
}

/// The state of every file and folder in `dir`, or `None` when it cannot be told. One at rest is not
/// looked through again while it stands.
fn stamp_of(dir: &Path) -> Option<Stamp> {
    let looked = held(&LOOKED).get(dir).copied();
    if let Some((_, hash)) = looked.filter(|(at, _)| told_changes::stands(dir, *at)) {
        return Some(Stamp {
            hash,
            is_settled: true,
        });
    }
    let began = clock::instant();
    let mut hash = DefaultHasher::new();
    let mut last = SystemTime::UNIX_EPOCH;
    fs::walk(dir, |path, facts| {
        path.hash(&mut hash);
        (facts.len, facts.modified, facts.created).hash(&mut hash);
        last = facts.modified.map_or(last, |at| last.max(at));
    })
    .ok()?;
    let since = clock::now().duration_since(last).unwrap_or_default();
    let hash = hash.finish();
    if told_changes::listens() {
        if since > AT_REST {
            held(&LOOKED).insert(dir.to_path_buf(), (began, hash));
        } else {
            held(&LOOKED).remove(dir);
        }
    }
    Some(Stamp {
        hash,
        is_settled: since > SAME_TIME,
    })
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
