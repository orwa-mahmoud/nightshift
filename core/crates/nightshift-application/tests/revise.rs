//! A record that is changed while others write to it. The disk and the clock the change works through
//! tell each of its steps, so the other writers act at the worst moment every time, however fast the
//! computer is.

use std::cell::{Cell, RefCell};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use nightshift_application::record::revise::{recover, revise, Revised};
use nightshift_application::system::fs::OnDisk as _;
use nightshift_application::system::{clock, env, fs};
use nightshift_domain::ports::clock::{Clock, Happens};
use nightshift_domain::ports::files::{
    Entries, Facts, Files, OpenFile, Opening, Permissions, Readers,
};
use nightshift_domain::ports::Ports;
use nightshift_domain::scheduled::Zone;

/// What the program is about to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Give a file a name that must be free.
    Claim,
    /// Remove a file.
    Remove,
    /// Anything else with the disk.
    Disk,
    /// Give late writers their time.
    Wait,
}

type Act = Box<dyn FnMut(Step)>;

/// A thread that recovers a folder.
type Recovery = JoinHandle<io::Result<()>>;

thread_local! {
    /// What others do before each step of this thread.
    static OTHERS: RefCell<Option<Act>> = const { RefCell::new(None) };
}

/// Let the others act before `step`; false when this thread has none. What they do themselves is no
/// step.
fn told(step: Step) -> bool {
    let Some(mut act) = OTHERS.take() else {
        return false;
    };
    act(step);
    OTHERS.set(Some(act));
    true
}

/// The disk, with each step told first.
struct ToldDisk(Box<dyn Files>);

macro_rules! tell {
    ($($step:ident: $name:ident($($arg:ident: $of:ty),*) -> $out:ty;)*) => {
        $(fn $name(&self, $($arg: $of),*) -> $out {
            told(Step::$step);
            self.0.$name($($arg),*)
        })*
    };
}

impl Files for ToldDisk {
    tell! {
        Disk: read(path: &Path) -> io::Result<Vec<u8>>;
        Disk: read_text(path: &Path) -> io::Result<String>;
        Disk: write(path: &Path, bytes: &[u8]) -> io::Result<()>;
        Disk: replace(path: &Path, bytes: &[u8], readers: Readers) -> io::Result<()>;
        Disk: copy_whole(from: &Path, to: &Path) -> io::Result<()>;
        Disk: copy(from: &Path, to: &Path) -> io::Result<u64>;
        Disk: facts(path: &Path) -> io::Result<Facts>;
        Disk: own_facts(path: &Path) -> io::Result<Facts>;
        Disk: entries(folder: &Path) -> io::Result<Entries>;
        Disk: make_folder(path: &Path) -> io::Result<()>;
        Disk: make_folders(path: &Path) -> io::Result<()>;
        Remove: remove_file(path: &Path) -> io::Result<()>;
        Disk: remove_folder(path: &Path) -> io::Result<()>;
        Disk: remove_folder_all(path: &Path) -> io::Result<()>;
        Disk: drop_path(path: &Path) -> io::Result<()>;
        Disk: rename(from: &Path, to: &Path) -> io::Result<()>;
        Disk: resolve(path: &Path) -> io::Result<PathBuf>;
        Disk: read_link(path: &Path) -> io::Result<PathBuf>;
        Disk: link(to: &Path, link: &Path) -> io::Result<()>;
        Disk: copy_link(from: &Path, to: &Path) -> io::Result<()>;
        Claim: second_name(file: &Path, name: &Path) -> io::Result<()>;
        Disk: set_permissions(path: &Path, to: Permissions) -> io::Result<()>;
        Disk: is_private(path: &Path) -> bool;
        Disk: open(path: &Path, how: Opening) -> io::Result<Box<dyn OpenFile>>;
    }
}

/// The clock, whose wait is over once the others have acted.
struct ToldClock(Box<dyn Clock>);

impl Clock for ToldClock {
    fn now(&self) -> SystemTime {
        self.0.now()
    }

    fn instant(&self) -> Instant {
        self.0.instant()
    }

    fn sleep(&self, time: Duration) {
        if !told(Step::Wait) {
            self.0.sleep(time);
        }
    }

    fn offset_at(&self, epoch: i64) -> Option<i32> {
        self.0.offset_at(epoch)
    }

    fn happens(&self, wall: i64) -> Happens {
        self.0.happens(wall)
    }

    fn zone(&self, name: Option<&str>) -> Result<Box<dyn Zone>, String> {
        self.0.zone(name)
    }

    fn zones(&self) -> Vec<&'static str> {
        self.0.zones()
    }
}

/// A folder with one record, `log.md`, removed afterwards.
struct Folder {
    root: PathBuf,
    log: PathBuf,
}

impl Folder {
    fn new(name: &str, text: &str) -> Self {
        let Ports { files, clock, .. } = nightshift_infra::adapters();
        nightshift_application::connect(Ports {
            files: Box::new(ToldDisk(files)),
            clock: Box::new(ToldClock(clock)),
            ..nightshift_infra::adapters()
        });
        let root = env::temp_dir().join(format!("ns-revise-among-{name}-{}", env::process_id()));
        if root.is_there() {
            fs::remove_dir_all(&root).expect("an earlier folder is removed");
        }
        fs::create_dir_all(&root).expect("the folder is made");
        let log = root.join("log.md");
        fs::write(&log, text).expect("the record is written");
        Self { root, log }
    }

    /// What the record holds, once nothing else is left beside it.
    fn text(&self) -> String {
        let names = fs::paths_in(&self.root).expect("the folder is read");
        assert_eq!(names, [self.log.as_path()]);
        fs::read_to_string(&self.log).expect("the record is read")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        OTHERS.set(None);
        if let Err(e) = fs::remove_dir_all(&self.root) {
            eprintln!("{} was not removed: {e}", self.root.display());
        }
    }
}

/// The record at `log`, opened as a writer that adds a line opens it.
fn opened(log: &Path) -> fs::File {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .expect("the record is opened")
}

/// Writers that add numbered lines to one record.
struct Writers {
    log: PathBuf,
    /// The one step they act at; every step when there is none.
    only: Option<usize>,
    steps: Rc<Cell<usize>>,
    lines: Rc<Cell<usize>>,
    /// Those that have the record open and did not write their line yet.
    slow: Vec<fs::File>,
}

impl Writers {
    fn line(&self, file: &mut fs::File) {
        let line = format!("- {}\n", self.lines.get());
        file.write_all(line.as_bytes()).expect("a line is added");
        self.lines.set(self.lines.get() + 1);
    }

    /// The slow ones past the first `waiting` write their lines.
    fn finish(&mut self, waiting: usize) {
        for mut file in self.slow.split_off(waiting) {
            self.line(&mut file);
        }
    }

    fn act(&mut self, step: Step) {
        /// When the writers act at every step, two slow ones are left at one step in this many: an
        /// odd number, so each kind of step gets some, and few enough to have open at once.
        const SLOW_EACH: usize = 7;
        match step {
            Step::Wait => self.finish(self.slow.len() / 2),
            // The last moment at which what they write can still be read.
            Step::Remove => self.finish(0),
            Step::Claim | Step::Disk => {}
        }
        let at = self.steps.get();
        self.steps.set(at + 1);
        if self.only.is_some_and(|only| only != at) {
            return;
        }
        self.line(&mut opened(&self.log));
        if self.only.is_some() || at.is_multiple_of(SLOW_EACH) {
            self.slow.extend([opened(&self.log), opened(&self.log)]);
        }
    }
}

/// Change a record `changes` times while writers add lines to it, at the step `only` or at every one;
/// how many steps that took.
fn changed_among_writers(only: Option<usize>, changes: usize) -> usize {
    let folder = Folder::new("writers", "# Log\n- old\n");
    let (steps, lines) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let mut writers = Writers {
        log: folder.log.clone(),
        only,
        steps: Rc::clone(&steps),
        lines: Rc::clone(&lines),
        slow: Vec::new(),
    };
    OTHERS.set(Some(Box::new(move |step| writers.act(step))));
    for _ in 0..changes {
        let seen = fs::read_to_string(&folder.log).expect("the record is read");
        let now = seen.replace("\n- ", "\n+ ");
        let done = revise(&folder.log, seen.as_bytes(), Some(now.as_bytes()));
        assert_eq!(done.expect("it is changed"), Revised::Done, "{only:?}");
    }
    // Whoever still has the record open writes to the one that stands.
    told(Step::Remove);
    OTHERS.set(None);
    let text = folder.text();
    assert!(text.starts_with("# Log\n+ old\n"), "{only:?}: {text}");
    for n in 0..lines.get() {
        let line = format!(" {n}");
        let times = text.lines().filter(|l| l.ends_with(&line)).count();
        assert_eq!(times, 1, "line {n}, {only:?}");
    }
    steps.get()
}

#[test]
fn no_line_is_lost_while_the_record_is_changed_again_and_again() {
    // Somebody takes the record's name every time it is free, so the change never finds it free.
    changed_among_writers(None, 3);
    // One writer at each single moment of a change.
    let mut at = 0;
    while at < changed_among_writers(Some(at), 1) {
        at += 1;
    }
}

#[test]
fn a_line_added_before_an_editor_saves_the_whole_record_follows_what_it_saved() {
    let folder = Folder::new("editor", "one\n");
    let log = folder.log.clone();
    let mut claims = 0;
    OTHERS.set(Some(Box::new(move |step| {
        if step == Step::Claim {
            claims += 1;
            match claims {
                1 => opened(&log).write_all(b"late\n").expect("a line is added"),
                2 => fs::write(&log, "one\n  more").expect("the record is saved"),
                _ => {}
            }
        }
    })));
    let left = revise(&folder.log, b"one\n", Some(b"1\n")).expect("it is looked at");
    OTHERS.set(None);
    assert_eq!(left, Revised::Changed);
    assert_eq!(folder.text(), "one\n  more\nlate\n");
}

#[test]
fn what_another_thread_has_set_aside_is_left_to_it() {
    let folder = Folder::new("threads", "one\n");
    let (root, mut slow) = (folder.root.clone(), opened(&folder.log));
    let recovery: Rc<RefCell<Option<Recovery>>> = Rc::default();
    let started = Rc::clone(&recovery);
    OTHERS.set(Some(Box::new(move |step| {
        if step == Step::Wait {
            slow.write_all(b"late\n").expect("a line is added");
            let root = root.clone();
            let other = std::thread::spawn(move || recover(&root));
            // Time in which it could take what is set aside.
            for _ in 0..50 {
                if !other.is_finished() {
                    clock::sleep(Duration::from_millis(1));
                }
            }
            started.replace(Some(other));
        }
    })));
    let done = revise(&folder.log, b"one\n", Some(b"two\n")).expect("it is changed");
    OTHERS.set(None);
    let other = recovery.take().expect("it was started");
    let recovered = other.join().expect("it ends");
    recovered.expect("the folder is in order");
    assert_eq!(done, Revised::Done);
    assert_eq!(folder.text(), "two\nlate\n");
}
