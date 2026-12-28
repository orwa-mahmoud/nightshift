//! under a name nothing else knows, looked at once more there, and only then removed. What was
//! written to it meanwhile is found, and nothing is written to it while it goes. Anything found puts
//! it back.
//!
//! The worktree's record names the place it was moved to until it is gone or back, so a removal that
//! was cut short is finished or undone by the next one.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use nightshift_domain::worktree_keep::Keep;

use crate::checkout::git::exchange;
use crate::checkout::ignored::reads_same;
use crate::checkout::worktree_contents::{end_watcher, vacant, Held, UNWATCHED};
use crate::checkout::worktree_release::same;
use crate::record::records::{field, set};

/// The fields of a worktree's record: where its folder was moved to, and since when its last look
/// was passed and it is being deleted there, in seconds.
const ASIDE: &str = "aside";
const GOING: &str = "going";

/// Why a folder that was free to go is still there.
#[derive(Debug)]
pub enum Refused {
    Keep(Keep),
    Failed(String),
}

/// Where the worktree that `record` names as `path` is now: there, or where a removal that was cut
/// short left it, which is also where Git has it when neither can be reached.
#[must_use]
pub fn place(record: &Path, path: &Path) -> PathBuf {
    if path.is_named() {
        return path.to_path_buf();
    }
    field(record, ASIDE).map_or_else(|| path.to_path_buf(), PathBuf::from)
}

/// Where the worktree that `record` names is now, as [`place`] tells it; `None` when it names none.
#[must_use]
pub fn named_by(record: &Path) -> Option<PathBuf> {
    field(record, "path").map(|path| place(record, Path::new(&path)))
}

/// One worktree's folder: the repository it is of, the record that names it and its own place.
#[derive(Debug, Clone, Copy)]
pub struct Spot<'a> {
    pub repository: &'a Path,
    pub record: &'a Path,
    pub home: &'a Path,
}

/// Delete one entry of `folder`. A link goes as a link, and a path that leads out of the folder is
/// refused.
fn delete(folder: &Path, entry: &str) -> std::io::Result<()> {
    let path = folder.join(entry.trim_end_matches('/'));
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        meta => meta?,
    };
    let parent = path.parent().unwrap_or(folder);
    if !fs::resolved(parent)?.starts_with(fs::resolved(folder)?) {
        return Err(std::io::Error::other("it is outside the worktree"));
    }
    if meta.is_dir() {
        fs::remove_dir_all(&path)
    } else if meta.is_symlink() {
        // Windows removes a link to a folder as a folder.
        fs::remove_file(&path).or_else(|e| fs::remove_dir(&path).map_err(|_| e))
    } else {
        fs::remove_file(&path)
    }
}

/// Whether a file below `dir` was written after `time`, or a folder there cannot be read.
fn written_since(dir: &Path, time: SystemTime) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    entries.into_iter().any(|entry| {
        entry
            .and_then(|e| Ok((e.path(), e.file_type()?, fs::symlink_metadata(e.path())?)))
            .map_or(true, |(path, kind, meta)| {
                if kind.is_dir() {
                    written_since(&path, time)
                } else {
                    meta.modified().map_or(true, |at| at > time)
                }
            })
    })
}

impl Spot<'_> {
    fn git(&self, args: &[&str]) -> Result<(), String> {
        let all = [&UNWATCHED, args].concat();
        exchange(self.repository, &all, b"", |code| code == 0).map(drop)
    }

    fn note(&self, name: &str, value: &str) -> Result<(), String> {
        set(self.record, name, value)
            .map_err(|e| format!("{} was not written: {e}", self.record.display()))
    }

    /// Move the folder aside, Git's record of it with it. The place is written down first.
    fn set_aside(&self) -> Result<PathBuf, String> {
        let name = self
            .home
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let aside = (1..1000)
            .map(|n| self.home.with_file_name(format!(".{name}.leaving-{n}")))
            .find(|p| !p.is_named())
            .ok_or_else(|| format!("no free name beside {}", self.home.display()))?;
        let (from, to) = (self.home.display().to_string(), aside.display().to_string());
        self.note(ASIDE, &to)?;
        if let Err(why) = self.git(&["worktree", "move", &from, &to]) {
            self.note(ASIDE, "")?;
            return Err(why);
        }
        Ok(aside)
    }

    /// Put a folder that was moved aside back in its place.
    ///
    /// # Errors
    /// Its place is taken, or it could not be moved; it stays where it is, on record.
    pub fn put_back(&self) -> Result<(), String> {
        let at = place(self.record, self.home);
        if at != self.home {
            let (from, to) = (at.display().to_string(), self.home.display().to_string());
            self.git(&["worktree", "move", &from, &to])
                .map_err(|why| format!("it is at {from} and could not be put back: {why}"))?;
        }
        if field(self.record, ASIDE).is_some() {
            self.note(ASIDE, "")?;
        }
        Ok(())
    }

    /// Finish a removal that was cut short after its last look was passed. Answers whether there was
    /// one. A folder written to since is not taken as seen, and is left to the next look.
    ///
    /// # Errors
    /// What is left of the folder, or Git's record of it, could not be removed.
    pub fn finish(&self) -> Result<bool, String> {
        let (Some(aside), Some(since)) = (field(self.record, ASIDE), field(self.record, GOING))
        else {
            return Ok(false);
        };
        let since = since.parse().unwrap_or(0);
        let seen = SystemTime::UNIX_EPOCH + Duration::from_secs(since);
        let folder = Path::new(&aside);
        if !self.home.parent().is_some_and(Path::holds_folder) {
            // Its disk is away, so nothing says how much of it is left.
            return Ok(false);
        }
        if self.home.is_named()
            || folder.holds_folder() && written_since(folder, seen + Duration::from_secs(1))
        {
            self.note(GOING, "")?;
            return Ok(false);
        }
        if folder.holds_folder() {
            fs::remove_dir_all(folder).map_err(|e| format!("{aside} was not removed: {e}"))?;
        }
        let listed = exchange(
            self.repository,
            &["worktree", "list", "--porcelain"],
            b"",
            |code| code == 0,
        )?;
        if String::from_utf8_lossy(&listed.1)
            .lines()
            .filter_map(|l| l.strip_prefix("worktree "))
            .any(|at| same(Path::new(at), folder))
        {
            self.git(&["worktree", "remove", &aside])?;
        }
        self.note(GOING, "")?;
        self.note(ASIDE, "")?;
        Ok(true)
    }

    /// Take the folder away, which a first look found free to go. `look` reads everything anew,
    /// wherever the folder is; `cleared` takes the build output that was deleted, whatever comes
    /// after.
    ///
    /// # Errors
    /// Why the folder is still there, in its own place unless the words say otherwise.
    pub fn take_away(
        &self,
        look: &dyn Fn(&Path) -> Result<Held, Keep>,
        cleared: &mut Vec<String>,
    ) -> Result<(), Refused> {
        let mut aside = place(self.record, self.home);
        end_watcher(&aside).map_err(Refused::Keep)?;
        if aside == self.home {
            aside = self.set_aside().map_err(Refused::Failed)?;
        }
        let Err(why) = self.empty(&aside, look, cleared) else {
            return Ok(());
        };
        match (self.put_back(), why) {
            (Ok(()), why) => Err(why),
            (Err(back), Refused::Keep(why)) => Err(Refused::Failed(format!("{why}; {back}"))),
            (Err(back), Refused::Failed(why)) => Err(Refused::Failed(format!("{why}; {back}"))),
        }
    }

    fn empty(
        &self,
        aside: &Path,
        look: &dyn Fn(&Path) -> Result<Held, Keep>,
        cleared: &mut Vec<String>,
    ) -> Result<(), Refused> {
        let held = look(aside)
            .and_then(|held| {
                end_watcher(aside)?;
                vacant(aside).map(|()| held)
            })
            .map_err(Refused::Keep)?;
        let gone = |path: PathBuf, e: std::io::Error| {
            Refused::Failed(format!("{} was not removed: {e}", path.display()))
        };
        // Git deletes ignored files without a word. Once these are gone it finds only its own.
        for entry in held.build.into_iter().chain(held.again) {
            delete(aside, &entry).map_err(|e| gone(aside.join(&entry), e))?;
            cleared.push(entry);
        }
        let mut taken: Vec<String> = Vec::new();
        let done = held
            .copies
            .into_iter()
            .try_for_each(|file| {
                let here = aside.join(&file);
                if !reads_same(&here, &self.repository.join(&file)) {
                    return Err(Refused::Keep(Keep::CopyChanged(vec![file])));
                }
                fs::remove_file(&here).map_err(|e| gone(here, e))?;
                taken.push(file);
                Ok(())
            })
            .and_then(|()| self.remove(aside, look));
        if done.is_err() {
            for file in taken {
                let here = aside.join(&file);
                if here.parent().is_some_and(Path::holds_folder) {
                    if let Err(e) = fs::copy(self.repository.join(&file), &here) {
                        eprintln!("ns: {} was not put back: {e}", here.display());
                    }
                }
            }
        }
        done
    }

    /// Take the whole folder away with everything in it, which a person saw and chose to lose. `look`
    /// says once more, where nothing else reaches the folder, whether it is still what they saw.
    ///
    /// # Errors
    /// Why the folder is still there, in its own place unless the words say otherwise.
    pub fn take_whole(&self, look: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), String> {
        let mut aside = place(self.record, self.home);
        if aside == self.home {
            end_watcher(&aside).map_err(|why| why.to_string())?;
            aside = self.set_aside()?;
        }
        let force = [
            "worktree",
            "remove",
            "--force",
            &aside.display().to_string(),
        ];
        look(&aside)
            .and_then(|()| self.sweep_out(&force))
            .map_err(|why| match self.put_back() {
                Ok(()) => why,
                Err(back) => format!("{why}; {back}"),
            })
    }

    /// Run Git's removal `command`, with the moment it began on record until it is over.
    fn sweep_out(&self, command: &[&str]) -> Result<(), String> {
        self.note(GOING, &crate::system::clock::epoch_now().to_string())?;
        let removed = self.git(command);
        let noted = self.note(GOING, "");
        removed.and(noted).and_then(|()| self.note(ASIDE, ""))
    }

    /// Have Git remove the folder, without force, after a last look at it found only Git's own
    /// files.
    fn remove(
        &self,
        aside: &Path,
        look: &dyn Fn(&Path) -> Result<Held, Keep>,
    ) -> Result<(), Refused> {
        let held = look(aside).map_err(Refused::Keep)?;
        let more = [held.build, held.again, held.copies].concat();
        if !more.is_empty() {
            return Err(Refused::Failed(format!(
                "something is still writing {}",
                more.join(", ")
            )));
        }
        self.sweep_out(&["worktree", "remove", &aside.display().to_string()])
            .map_err(Refused::Failed)
    }
}
