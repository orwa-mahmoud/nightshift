//! The app's own look at the records of the shifts at work. The system tells of a change in a moment,
//! or much later while the whole computer is busy with files, or never. So while a screen is open, what
//! a shift at work writes is looked for too, and whatever the system did not tell is told from here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use nightshift_application::system::clock;
use nightshift_application::system::fs::{self, Metadata};

/// How often it looks. With [`TOLD_IN`], a screen shows a change within five seconds.
const EVERY: Duration = Duration::from_secs(3);

/// A change younger than this is left to the system until the next look.
const TOLD_IN: Duration = Duration::from_secs(1);

/// The length of a file and when it was written; nothing for a folder, whose files tell for it.
type State = Option<(u64, Option<SystemTime>)>;

fn state_of(found: &Metadata) -> State {
    (!found.is_dir()).then_some((found.len, found.modified))
}

/// How long ago what is in `state` was written; `None` for a folder and for a time still to come.
fn age(state: State, now: SystemTime) -> Option<Duration> {
    now.duration_since(state?.1?).ok()
}

/// What the folders of the shifts at work held when they were last looked at.
pub struct OwnLook {
    due: Instant,
    /// The folders, each looked at once more after its shift ended.
    folders: BTreeSet<PathBuf>,
    files: BTreeMap<PathBuf, State>,
    /// What the last look left to the system.
    left: BTreeSet<PathBuf>,
}

impl OwnLook {
    pub fn new() -> Self {
        Self {
            due: clock::instant() + EVERY,
            folders: BTreeSet::new(),
            files: BTreeMap::new(),
            left: BTreeSet::new(),
        }
    }

    /// How long until the next look.
    pub fn wait(&self) -> Duration {
        self.due.saturating_duration_since(clock::instant())
    }

    /// The system told of these.
    pub fn told(&mut self, changed: &[PathBuf]) {
        for path in changed {
            if !self.folders.iter().any(|folder| path.starts_with(folder)) {
                continue;
            }
            self.left.remove(path);
            match fs::symlink_metadata(path) {
                Ok(found) => self.files.insert(path.clone(), state_of(&found)),
                Err(_) => self.files.remove(path),
            };
        }
    }

    /// What changed in the folders `at_work` and the system did not tell, when a look is due. With no
    /// screen open, `at_work` is not asked and nothing is looked at.
    pub fn changed(
        &mut self,
        is_screen_open: bool,
        at_work: impl FnOnce() -> BTreeSet<PathBuf>,
    ) -> Vec<PathBuf> {
        if !self.wait().is_zero() {
            return Vec::new();
        }
        self.due = clock::instant() + EVERY;
        if !is_screen_open {
            self.folders.clear();
            self.files.clear();
            return Vec::new();
        }
        let at_work = at_work();
        let before = std::mem::replace(&mut self.folders, at_work.clone());
        let left = std::mem::take(&mut self.left);
        let mut changed = Vec::new();
        for folder in before.union(&at_work) {
            self.look(folder, before.contains(folder), &left, &mut changed);
            if !at_work.contains(folder) {
                self.files.retain(|path, _| !path.starts_with(folder));
            }
        }
        changed
    }

    fn look(
        &mut self,
        folder: &Path,
        was_looked_at: bool,
        left: &BTreeSet<PathBuf>,
        changed: &mut Vec<PathBuf>,
    ) {
        let now = clock::now();
        let mut there = BTreeSet::new();
        let walked = fs::walk(folder, |path, found| {
            there.insert(path.to_path_buf());
            let state = state_of(found);
            let known = self.files.get(path);
            if known == Some(&state) {
                return;
            }
            let age = age(state, now);
            if age.is_some_and(|age| age < TOLD_IN) && !left.contains(path) {
                self.left.insert(path.to_path_buf());
                return;
            }
            // Of a folder that is new here, the screens have read all but what came since the last look.
            let is_news = was_looked_at || age.is_some_and(|age| age < EVERY + TOLD_IN);
            if is_news {
                changed.push(path.to_path_buf());
            }
            self.files.insert(path.to_path_buf(), state);
        });
        // A file that went while the folder was looked through is found gone by the next look.
        if walked.is_err() {
            return;
        }
        let gone: Vec<PathBuf> = self
            .files
            .keys()
            .filter(|path| path.starts_with(folder) && !there.contains(*path))
            .cloned()
            .collect();
        for path in gone {
            self.files.remove(&path);
            changed.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{create_dir_all, remove_dir_all, remove_file, write, File};

    use super::*;

    /// Nothing tells of these changes, as when the system is silent.
    #[test]
    fn what_the_system_did_not_tell_of_a_shift_at_work_is_found_once() {
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-own-look-{}", std::process::id()));
        let (night, receipt) = (root.join("night"), root.join("night/receipts/01.md"));
        let put = |path: &Path, text: &str, ago: u64| {
            create_dir_all(path.parent().expect("a folder")).expect("it is made");
            write(path, text).expect("it is written");
            let at = SystemTime::now() - Duration::from_secs(ago);
            let file = File::options().write(true).open(path);
            file.and_then(|file| file.set_modified(at))
                .expect("its time is set");
        };
        let mut own = OwnLook::new();
        let look = |own: &mut OwnLook, is_open: bool| {
            own.due = clock::instant();
            own.changed(is_open, || BTreeSet::from([night.clone()]))
        };
        put(&night.join("contract.md"), "old", 600);
        put(&receipt, "begun", 600);
        assert!(look(&mut own, false).is_empty(), "no screen is open");
        assert!(look(&mut own, true).is_empty(), "the screens read these");

        put(&receipt, "further", 2);
        assert_eq!(look(&mut own, true), std::slice::from_ref(&receipt));
        assert!(look(&mut own, true).is_empty(), "it was told");
        put(&receipt, "further on", 2);
        own.told(std::slice::from_ref(&receipt));
        assert!(look(&mut own, true).is_empty(), "the system told it");
        put(&receipt, "written again and again", 0);
        assert!(look(&mut own, true).is_empty(), "the system may still tell");
        put(&receipt, "written again and again and again", 0);
        assert_eq!(look(&mut own, true), std::slice::from_ref(&receipt));
        remove_file(&receipt).expect("it is removed");
        assert_eq!(look(&mut own, true), std::slice::from_ref(&receipt));

        own.due = clock::instant() + EVERY;
        put(&receipt, "back", 2);
        own.changed(true, || unreachable!("it is not due"));
        own.due = clock::instant();
        let ended = own.changed(true, BTreeSet::new);
        assert!(ended.contains(&receipt), "one more look once it ended");
        remove_dir_all(&root).expect("the folder is removed");
    }
}
