//! Changing a record that somebody else may be writing to at the same moment: a log an agent or a
//! person adds a line to, a page an editor saves.
//!
//! The record is set aside in one step, so what it held is known for certain. When it is what the
//! change was made from, or that with lines added at its end, the changed text takes its place and
//! the added lines follow it; anything else is put back as it was. What is set aside goes only once
//! its successor stands, so a process that stops part way leaves both texts for [`recover`].

use crate::system::fs::{self, OnDisk as _};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::project::state_dir::is_plain_file;
use crate::system::clock;
use crate::system::open_files::patiently;
use crate::system::process::{pid_alive, Alive};
use crate::system::write;

/// The record as it was before the change.
const WAS: &str = "was";
/// The text that takes its place.
const NEXT: &str = "next";
/// What another writer put at the record's name in between.
const MEANWHILE: &str = "meanwhile";

/// How long a writer that had opened the record before it was set aside has to finish its line, at
/// least and at most.
const LINGER: Duration = Duration::from_millis(25);
const LINGER_AT_MOST: Duration = Duration::from_secs(1);
/// On a busy computer that writer is as slow as this one, so it gets this many times what the change
/// itself took.
const AS_SLOW: u32 = 40;

/// How often another writer may take the record's name before its text is written over, with its lines
/// in the text that takes its place.
const TRIES: u8 = 50;

/// Held by the thread that changes a record: what it sets aside is named by the process, so the
/// threads of one take turns.
static IN_TURN: Mutex<()> = Mutex::new(());

fn in_turn() -> MutexGuard<'static, ()> {
    IN_TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What became of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revised {
    Done,
    /// It no longer read as it did; it is as its other writer left it.
    Changed,
}

/// One try at something that reads a record, works from it and then changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt<T> {
    Done(T),
    /// The record was edited meanwhile, and nothing was changed.
    Again,
}

/// How often a record that is edited while it is worked on is read again.
pub const ATTEMPTS: u8 = 3;

/// `attempt` again while the record is edited under it, up to [`ATTEMPTS`] times.
///
/// # Errors
/// The attempt's own, or `gave_up` when the record was edited each time.
pub fn attempted<T, E>(
    gave_up: E,
    mut attempt: impl FnMut() -> Result<Attempt<T>, E>,
) -> Result<T, E> {
    for _ in 0..ATTEMPTS {
        if let Attempt::Done(done) = attempt()? {
            return Ok(done);
        }
    }
    Err(gave_up)
}

fn beside(path: &Path, role: &str) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file name is required"))?;
    Ok(path.with_file_name(format!(
        ".{}.{}.{role}",
        name.to_string_lossy(),
        crate::system::env::process_id()
    )))
}

/// The lines added to `seen` in `now`; `None` when anything else changed. An indented line
/// belongs to what it was written under, so it is a change to that.
fn added<'a>(now: &'a [u8], seen: &[u8]) -> Option<&'a [u8]> {
    let tail = now.strip_prefix(seen)?;
    let own_lines = seen.is_empty() || seen.ends_with(b"\n");
    (tail.is_empty() || own_lines && !tail.starts_with(b" ") && !tail.starts_with(b"\t"))
        .then_some(tail)
}

/// Add `more`, which begins a line, at the end of `text`.
fn follow(text: &mut Vec<u8>, more: &[u8]) {
    if !text.is_empty() && !text.ends_with(b"\n") && !more.is_empty() {
        text.push(b'\n');
    }
    text.extend(more);
}

/// Add `lines` at the end of the record at `path`.
fn append(path: &Path, lines: &[u8]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(lines)
}

/// Give `from` the name `to`, which must be free; a filesystem without links takes a copy.
fn claim(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
            let text = fs::read(from)?;
            fs::OpenOptions::new()
                .append(true)
                .create_new(true)
                .open(to)?
                .write_all(&text)
        }
        linked => linked,
    }
}

/// A file set aside, and how much of it was read: a writer that had it open may still add to it.
struct Aside {
    file: PathBuf,
    read: usize,
}

/// What a change took from the record's name.
#[derive(Default)]
struct Taken {
    asides: Vec<Aside>,
    /// The file that was written over, open and read as far as its lines are in the new text.
    over: Option<fs::File>,
}

/// Whether `theirs` is a newer version of `before`, the whole record, rather than lines for its end.
fn is_newer(theirs: &[u8], before: &[u8]) -> bool {
    !before.is_empty() && theirs.starts_with(before)
}

/// Put `text` at `path`, whose record was set aside, with what another writer put there meanwhile
/// after it, adding each file that writer's lines were in to `taken`. `Changed` when that is a
/// newer version of `before`, the whole record.
fn place(path: &Path, mut text: Vec<u8>, before: &[u8], taken: &mut Taken) -> io::Result<Revised> {
    let next = beside(path, NEXT)?;
    let mut lines = Vec::new();
    let mut tries = 0;
    loop {
        fs::write(&next, &text)?;
        match claim(&next, path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            placed => return placed.map(|()| Revised::Done),
        }
        if tries == TRIES {
            match place_over(path, &text, &lines, before, taken)? {
                Some(revised) => return Ok(revised),
                None => continue,
            }
        }
        tries += 1;
        // Numbered by what is set aside already, so it takes nothing's place.
        let meanwhile = beside(path, &format!("{MEANWHILE}{}", taken.asides.len()))?;
        match patiently(|| fs::rename(path, &meanwhile)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            moved => moved?,
        }
        let mut theirs = fs::read(&meanwhile)?;
        taken.asides.push(Aside {
            file: meanwhile,
            read: theirs.len(),
        });
        if is_newer(&theirs, before) {
            follow(&mut theirs, &lines);
            // Whatever it is given back over was written later still, and follows it.
            place(path, theirs, b"", taken)?;
            return Ok(Revised::Changed);
        }
        follow(&mut text, &theirs);
        follow(&mut lines, &theirs);
    }
}

/// As [`place`], over what another writer has at `path`, in one step: that writer takes the name
/// again each time it is free. `lines` are those of `text` that others wrote meanwhile. `None` when
/// the name is free after all.
fn place_over(
    path: &Path,
    text: &[u8],
    lines: &[u8],
    before: &[u8],
    taken: &mut Taken,
) -> io::Result<Option<Revised>> {
    let mut there = match fs::File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    let mut theirs = Vec::new();
    there.read_to_end(&mut theirs)?;
    if is_newer(&theirs, before) {
        let end = theirs.len();
        follow(&mut theirs, lines);
        append(path, &theirs[end..])?;
        return Ok(Some(Revised::Changed));
    }
    let mut whole = text.to_vec();
    follow(&mut whole, &theirs);
    // By this text at its beginning, `recover` knows that the record was changed.
    fs::write(beside(path, NEXT)?, &whole)?;
    write::replace_bytes(path, &whole)?;
    taken.over = Some(there);
    Ok(Some(Revised::Done))
}

/// Add what the writers that had one of the files `taken` open wrote since to the record at `path`,
/// and remove what was set aside.
fn settle(path: &Path, taken: Taken) -> io::Result<()> {
    let mut late = Vec::new();
    let mut open = Vec::new();
    for aside in &taken.asides {
        let mut file = fs::File::open(&aside.file)?;
        let mut all = Vec::new();
        file.read_to_end(&mut all)?;
        late.extend(all.split_off(aside.read));
        open.push(file);
    }
    open.extend(taken.over);
    add_rest(path, late, &mut open)?;
    let asides: Vec<PathBuf> = taken.asides.into_iter().map(|aside| aside.file).collect();
    clear(&asides, &beside(path, NEXT)?)?;
    // A line that was written while they were removed is in the open files still.
    add_rest(path, Vec::new(), &mut open)
}

/// Add `late`, and what the files `open` hold past what was read of them, to the record at `path`.
fn add_rest(path: &Path, mut late: Vec<u8>, open: &mut [fs::File]) -> io::Result<()> {
    for file in open {
        file.read_to_end(&mut late)?;
    }
    append(path, &late)
}

/// Remove what a finished change leaves: the files it set aside, the record as it was first among
/// them, and the new text last. While that one is there, a process that stops in between leaves a
/// change that reads as made.
fn clear(asides: &[PathBuf], next: &Path) -> io::Result<()> {
    asides.iter().try_for_each(fs::drop_file)?;
    fs::drop_file(next)
}

/// One record that was changed, whose late writers still have time to finish.
struct Lingering {
    path: PathBuf,
    taken: Taken,
    since: Instant,
    /// How long they have.
    time: Duration,
}

impl Lingering {
    fn settle(self) -> io::Result<()> {
        clock::sleep(self.time.saturating_sub(clock::since(self.since)));
        settle(&self.path, self.taken)
    }
}

/// Records changed one after another, whose late writers get their time together, so that many
/// changes take hardly longer than one. Until [`Changes::settle`], what was set aside stays beside
/// each record; a process that stops before leaves it for [`recover`]. The thread that holds this
/// changes records through it alone.
pub struct Changes {
    lingering: Vec<Lingering>,
    _in_turn: MutexGuard<'static, ()>,
}

impl Changes {
    #[must_use]
    pub fn begin() -> Self {
        Self {
            lingering: Vec::new(),
            _in_turn: in_turn(),
        }
    }

    /// As [`revise`], with the time for the record's late writers still to come.
    ///
    /// # Errors
    /// As [`revise`].
    pub fn revise(&mut self, path: &Path, seen: &[u8], now: Option<&[u8]>) -> io::Result<Revised> {
        // What is set aside is named by its record, so an earlier change of this one ends first.
        if let Some(at) = self.lingering.iter().position(|one| one.path == path) {
            self.lingering.swap_remove(at).settle()?;
        }
        let began = clock::instant();
        let (revised, taken) = change(path, seen, now)?;
        // Only a page gets lines added to it.
        let time = if path.extension().is_some_and(|x| x == "md") {
            (clock::since(began) * AS_SLOW).clamp(LINGER, LINGER_AT_MOST)
        } else {
            Duration::ZERO
        };
        self.lingering.push(Lingering {
            path: path.to_path_buf(),
            taken,
            since: clock::instant(),
            time,
        });
        Ok(revised)
    }

    /// Give the late writers of every record changed so far the rest of their time, and finish.
    ///
    /// # Errors
    /// The first record that could not be finished; the others are.
    pub fn settle(self) -> io::Result<()> {
        let done = self.lingering.into_iter().map(Lingering::settle);
        done.fold(Ok(()), io::Result::and)
    }
}

/// Change the record at `path`, which read `seen`, to `now`, or remove it when that is `None`.
/// Lines added to it since follow the new text; a removed record then stays with those alone.
///
/// # Errors
/// A link at `path`, no record there, or a step failing; what was set aside stays for [`recover`].
pub fn revise(path: &Path, seen: &[u8], now: Option<&[u8]>) -> io::Result<Revised> {
    let mut changes = Changes::begin();
    let revised = changes.revise(path, seen, now)?;
    changes.settle()?;
    Ok(revised)
}

/// Finish or undo what an earlier change of the record at `path` by this process left when a step of
/// it failed, so that nothing it set aside is written over.
fn finish_earlier(path: &Path) -> io::Result<()> {
    if !beside(path, WAS)?.is_named() && !beside(path, NEXT)?.is_named() {
        return Ok(());
    }
    let record = path.file_name().unwrap_or_default().to_string_lossy();
    let pid = crate::system::env::process_id().to_string();
    recover_one(path.parent().unwrap_or(path), &record, &pid)
}

/// The change itself: what became of the record, and what was taken from its name for it.
fn change(path: &Path, seen: &[u8], now: Option<&[u8]>) -> io::Result<(Revised, Taken)> {
    finish_earlier(path)?;
    if !is_plain_file(path) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a plain file", path.display()),
        ));
    }
    let was = beside(path, WAS)?;
    fs::write(beside(path, NEXT)?, b"")?;
    patiently(|| fs::rename(path, &was))?;
    let old = fs::read(&was)?;
    let mut taken = Taken::default();
    taken.asides.push(Aside {
        file: was,
        read: old.len(),
    });
    let revised = if let Some(tail) = added(&old, seen) {
        let mut text = now.unwrap_or_default().to_vec();
        follow(&mut text, tail);
        if now.is_none() && text.is_empty() {
            Revised::Done
        } else {
            place(path, text, &old, &mut taken)?
        }
    } else {
        place(path, old.clone(), &old, &mut taken)?;
        Revised::Changed
    };
    Ok((revised, taken))
}

/// The record, the process and the part a file that [`revise`] sets aside names.
fn parts(name: &str) -> Option<(&str, &str, &str)> {
    let (rest, role) = name.strip_prefix('.')?.rsplit_once('.')?;
    let (record, pid) = rest.rsplit_once('.')?;
    let turn = role.strip_prefix(MEANWHILE);
    let ours = ([WAS, NEXT].contains(&role)
        || turn.is_some_and(nightshift_domain::words::is_digits))
        && !pid.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit());
    ours.then_some((record, pid, role))
}

/// Whether `name` is what [`revise`] calls a file it set aside.
#[must_use]
pub fn is_aside(name: &str) -> bool {
    parts(name).is_some()
}

/// The record and the process that a file [`revise`] sets aside names.
pub(crate) fn aside_of(name: &str) -> Option<(&str, &str)> {
    parts(name).map(|(record, pid, _)| (record, pid))
}

/// Finish what a process that stopped in [`revise`] left in the folder `dir`: a change that was in
/// place stays, and any other record is as it was, with what was written since. The thread that holds
/// [`Changes`] settles them first.
///
/// # Errors
/// The process that set a record aside still runs, or a file cannot be read, written or removed.
pub fn recover(dir: &Path) -> io::Result<()> {
    // What another thread of this process has set aside is a change it is still making.
    let _in_turn = in_turn();
    let mut left: Vec<(String, String)> = Vec::new();
    match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => {
            for entry in entries? {
                let name = entry?.file_name().to_string_lossy().into_owned();
                let Some((record, pid, _)) = parts(&name) else {
                    continue;
                };
                let one = (record.to_owned(), pid.to_owned());
                if !left.contains(&one) {
                    left.push(one);
                }
            }
        }
    }
    left.sort();
    for (record, pid) in left {
        if pid != crate::system::env::process_id().to_string() && pid_alive(&pid) == Alive::Yes {
            return Err(io::Error::other(format!(
                "process {pid} is writing {}",
                dir.join(&record).display()
            )));
        }
        recover_one(dir, &record, &pid)?;
    }
    Ok(())
}

fn recover_one(dir: &Path, record: &str, pid: &str) -> io::Result<()> {
    let path = dir.join(record);
    let aside = |role: &str| dir.join(format!(".{record}.{pid}.{role}"));
    let read = |p: &Path| match fs::read(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    };
    let (was, next) = (read(&aside(WAS))?, read(&aside(NEXT))?.unwrap_or_default());
    let now = read(&path)?;
    let placed = !next.is_empty() && now.as_ref().is_some_and(|now| now.starts_with(&next));
    // A record may be given back once more than it was placed.
    let turns: Vec<PathBuf> = (1..=2 * TRIES)
        .map(|turn| aside(&format!("{MEANWHILE}{turn}")))
        .collect();
    if let Some(mut text) = was.filter(|_| !placed) {
        let mut later = Vec::new();
        for turn in &turns {
            later.extend(read(turn)?);
        }
        later.extend(now);
        for more in later {
            if more.starts_with(&text) {
                text = more;
            } else {
                follow(&mut text, &more);
            }
        }
        write::replace_bytes(&path, &text)?;
    }
    let asides: Vec<PathBuf> = std::iter::once(aside(WAS)).chain(turns).collect();
    clear(&asides, &aside(NEXT))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-revise-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn add(path: &Path, line: &str) {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(line.as_bytes())
            .unwrap();
    }

    fn only_file(dir: &Path) {
        let names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["log.md"]);
    }

    #[test]
    fn lines_added_meanwhile_follow_the_change_and_any_other_edit_stands() {
        let dir = scratch("edits");
        let log = dir.join("log.md");
        fs::write(&log, "one\ntwo\nthree\n").unwrap();
        let done = revise(&log, b"one\ntwo\n", Some(b"1\n2\n")).unwrap();
        assert_eq!(done, Revised::Done);
        assert_eq!(fs::read_to_string(&log).unwrap(), "1\n2\nthree\n");
        let done = revise(&log, b"1\n2\n", None).unwrap();
        assert_eq!(done, Revised::Done);
        assert_eq!(fs::read_to_string(&log).unwrap(), "three\n");
        // An indented line belongs to the last one, and a word in it was changed.
        for now in ["three\n  more\n", "THREE\n"] {
            fs::write(&log, now).unwrap();
            let left = revise(&log, b"three\n", Some(b"3\n")).unwrap();
            assert_eq!(left, Revised::Changed);
            assert_eq!(fs::read_to_string(&log).unwrap(), now);
        }
        only_file(&dir);
        assert_eq!(revise(&log, b"THREE\n", None).unwrap(), Revised::Done);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn what_a_failed_change_set_aside_is_back_before_the_next_change() {
        let dir = scratch("failed");
        let log = dir.join("log.md");
        // The record was set aside and never given back, and a writer began it anew.
        fs::write(beside(&log, WAS).unwrap(), "one\ntwo\n").unwrap();
        fs::write(beside(&log, NEXT).unwrap(), "").unwrap();
        add(&log, "three\n");
        let left = revise(&log, b"three\n", Some(b"3\n")).unwrap();
        assert_eq!(left, Revised::Changed);
        assert_eq!(fs::read_to_string(&log).unwrap(), "one\ntwo\nthree\n");
        only_file(&dir);
    }

    #[test]
    fn many_records_changed_together_keep_their_late_lines_and_wait_once() {
        let dir = scratch("together");
        let page = |n: usize| dir.join(format!("{n}.md"));
        let mut writers = Vec::new();
        for n in 0..40 {
            fs::write(page(n), "one\n").unwrap();
            let opened = std::fs::OpenOptions::new().append(true).open(page(n));
            writers.push(opened.unwrap());
        }
        let mut changes = Changes::begin();
        for n in 0..40 {
            let done = changes.revise(&page(n), b"one\n", Some(b"two\n")).unwrap();
            assert_eq!(done, Revised::Done);
        }
        // The same record again is changed from how it stands now.
        let done = changes.revise(&page(0), b"two\n", Some(b"three\n"));
        assert_eq!(done.unwrap(), Revised::Done);
        // A writer that had a record open before its change ends its line only now.
        for mut writer in writers.into_iter().skip(1) {
            writer.write_all(b"late\n").unwrap();
        }
        changes.settle().unwrap();
        assert_eq!(fs::read_to_string(page(0)).unwrap(), "three\n");
        for n in 1..40 {
            assert_eq!(fs::read_to_string(page(n)).unwrap(), "two\nlate\n");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 40);
    }

    #[test]
    fn a_change_that_is_made_stays_made_wherever_its_clearing_stops() {
        let dir = scratch("clearing");
        let log = dir.join("log.md");
        let aside = |role: &str| dir.join(format!(".log.md.999999999.{role}"));
        let set_aside = [aside(WAS), aside("meanwhile1")];
        // A folder in the place of one of them stops the clearing there.
        for stop in [aside(WAS), aside("meanwhile1"), aside(NEXT)] {
            for (path, text) in [
                (aside(WAS), "a\n"),
                (aside("meanwhile1"), "late\n"),
                (aside(NEXT), "b\nlate\n"),
                (log.clone(), "b\nlate\n"),
            ] {
                fs::write(path, text).unwrap();
            }
            let held = fs::read(&stop).unwrap();
            fs::remove_file(&stop).unwrap();
            fs::create_dir(&stop).unwrap();
            clear(&set_aside, &aside(NEXT)).unwrap_err();
            fs::remove_dir(&stop).unwrap();
            fs::write(&stop, held).unwrap();
            recover(&dir).unwrap();
            assert_eq!(fs::read_to_string(&log).unwrap(), "b\nlate\n", "{stop:?}");
            only_file(&dir);
        }
    }

    #[test]
    fn a_change_cut_short_is_finished_or_undone() {
        let dir = scratch("cut");
        let log = dir.join("log.md");
        // No process has this id.
        let aside = |role: &str| dir.join(format!(".log.md.999999999.{role}"));
        for (was, next, now, whole) in [
            // Set aside, nothing placed yet.
            (Some("a\n"), Some(""), None, "a\n"),
            (Some("a\n"), Some("b\n"), None, "a\n"),
            // A line written before the change was placed.
            (Some("a\n"), Some("b\n"), Some("late\n"), "a\nlate\n"),
            // Placed, with a line written since.
            (Some("a\n"), Some("b\n"), Some("b\nlate\n"), "b\nlate\n"),
            (None, Some(""), Some("a\n"), "a\n"),
        ] {
            for (path, text) in [(aside(WAS), was), (aside(NEXT), next), (log.clone(), now)] {
                fs::drop_file(&path).unwrap();
                if let Some(text) = text {
                    fs::write(path, text).unwrap();
                }
            }
            recover(&dir).unwrap();
            assert_eq!(fs::read_to_string(&log).unwrap(), whole);
            only_file(&dir);
        }
        // Two writers' lines were taken from its name before the change was placed.
        for (path, text) in [
            (aside(WAS), "a\n"),
            (aside(NEXT), "b\none\n"),
            (aside("meanwhile1"), "one\n"),
            (aside("meanwhile2"), "two\n"),
        ] {
            fs::write(path, text).unwrap();
        }
        fs::remove_file(&log).unwrap();
        recover(&dir).unwrap();
        assert_eq!(fs::read_to_string(&log).unwrap(), "a\none\ntwo\n");
        only_file(&dir);
    }
}
