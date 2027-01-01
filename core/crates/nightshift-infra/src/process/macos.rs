//! What macOS itself says of a process, asked without starting a program: a `ps` or an `lsof` for each
//! question costs more than everything else a hook does. The system keeps another user's processes to
//! itself, which only those programs may look into.

use std::ffi::{c_void, CStr, OsStr};
use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;

/// The questions of `proc_pidinfo`.
const OPEN_FILES: i32 = 1;
const FACTS: i32 = 3;
const FOLDERS: i32 = 9;
const NEXT_MAPPED_FILE: i32 = 22;
/// The question of `proc_pidfdinfo` for the path of an open file.
const PATH_OF: i32 = 2;
/// An open file that has a path, among what a process has open.
const WITH_A_PATH: u32 = 1;
/// The state of a process that ended and was not collected.
const ENDED: u32 = 5;
/// `sysctl`'s names for the words a process was started with.
const WORDS: [i32; 2] = [1, 49];

const LONGEST_PATH: usize = 1024;

#[repr(C)]
struct Facts {
    flags: u32,
    status: u32,
    exit: u32,
    pid: u32,
    parent: u32,
    user: u32,
    others: [u32; 6],
    short_name: [u8; 16],
    name: [u8; 32],
    more: [u32; 6],
    started: u64,
    started_micros: u64,
}

#[repr(C)]
struct Named {
    facts: [u8; 152],
    path: [u8; LONGEST_PATH],
}

#[repr(C)]
struct Folders {
    working: Named,
    root: Named,
}

#[repr(C)]
struct Open {
    number: i32,
    kind: u32,
}

#[repr(C)]
struct OpenNamed {
    facts: [u8; 24],
    file: Named,
}

#[repr(C)]
struct Mapped {
    facts: [u64; 10],
    address: u64,
    size: u64,
    file: Named,
}

extern "C" {
    fn proc_listallpids(into: *mut c_void, size: i32) -> i32;
    fn proc_pidinfo(pid: i32, question: i32, of: u64, into: *mut c_void, size: i32) -> i32;
    fn proc_pidfdinfo(pid: i32, number: i32, question: i32, into: *mut c_void, size: i32) -> i32;
    fn sysctl(
        name: *const i32,
        names: u32,
        into: *mut c_void,
        size: *mut usize,
        new: *const c_void,
        new_size: usize,
    ) -> i32;
}

/// A record the system fills in, whose every pattern of bytes is a value.
trait Filled: Sized {}
impl Filled for Facts {}
impl Filled for Folders {}
impl Filled for OpenNamed {}
impl Filled for Mapped {}

/// The record that `ask` fills in, given where it goes and its size; `None` when it fills another
/// size.
#[allow(unsafe_code)]
fn filled<T: Filled>(ask: impl FnOnce(*mut c_void, i32) -> i32) -> Option<T> {
    let size = i32::try_from(size_of::<T>()).ok()?;
    // SAFETY: a `Filled` holds numbers alone, so zeroes are one.
    let mut record: T = unsafe { std::mem::zeroed() };
    (ask((&raw mut record).cast(), size) == size).then_some(record)
}

#[allow(unsafe_code)]
fn told<T: Filled>(pid: u32, question: i32, of: u64) -> Option<T> {
    let pid = i32::try_from(pid).ok()?;
    // SAFETY: the record is as large as the size says, and outlives the call.
    filled(|into, size| unsafe { proc_pidinfo(pid, question, of, into, size) })
}

/// The list that `ask` fills in, given where it goes and the bytes there are, and answers with how
/// many it filled, each `T` of `each` bytes. It is asked first how many there are.
fn listed<T: Clone>(empty: T, ask: impl Fn(*mut c_void, i32) -> i32) -> Vec<T> {
    let bytes = usize::try_from(ask(std::ptr::null_mut(), 0)).unwrap_or(0);
    // More may have come since.
    let mut all = vec![empty; bytes / size_of::<T>() + 64];
    let room = i32::try_from(all.len() * size_of::<T>()).unwrap_or(0);
    let filled = usize::try_from(ask(all.as_mut_ptr().cast(), room)).unwrap_or(0);
    all.truncate(filled / size_of::<T>());
    all
}

/// The text up to the first zero in `bytes`.
fn text(bytes: &[u8]) -> &[u8] {
    CStr::from_bytes_until_nul(bytes).map_or(bytes, CStr::to_bytes)
}

fn path(named: &Named) -> Option<PathBuf> {
    let path = text(&named.path);
    (!path.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(path)))
}

/// A process of the person's own, or any for the system's own user.
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    /// It runs nothing any more.
    pub ended: bool,
    /// When it started, in UNIX seconds.
    pub started: i64,
}

/// `None` for one that is not there, and for another user's.
pub fn process(pid: u32) -> Option<Process> {
    // With 1, one that ended and was not collected is told of too.
    let facts: Facts = told(pid, FACTS, 1)?;
    let name = match text(&facts.name) {
        [] => text(&facts.short_name),
        name => name,
    };
    Some(Process {
        pid: facts.pid,
        parent: facts.parent,
        name: String::from_utf8_lossy(name).into_owned(),
        ended: facts.status == ENDED,
        started: i64::try_from(facts.started).ok()?,
    })
}

/// The ids of every process, other users' among them; `None` when the system does not say.
#[allow(unsafe_code)]
pub fn ids() -> Option<Vec<u32>> {
    let count = |into: *mut c_void, size: i32| {
        // SAFETY: `into` has `size` bytes, or is asked for nothing but the count.
        let found = unsafe { proc_listallpids(into, size) };
        found.saturating_mul(4)
    };
    Some(listed(0_u32, count)).filter(|all| !all.is_empty())
}

/// The working folder of a process.
pub fn cwd(pid: u32) -> Option<PathBuf> {
    path(&told::<Folders>(pid, FOLDERS, 0)?.working)
}

/// The paths of the files a process has open.
#[allow(unsafe_code)]
pub fn open_files(pid: u32) -> Vec<PathBuf> {
    let Ok(id) = i32::try_from(pid) else {
        return Vec::new();
    };
    // SAFETY: `into` has `size` bytes, or is asked for nothing but the count.
    let ask = |into, size| unsafe { proc_pidinfo(id, OPEN_FILES, 0, into, size) };
    let all = listed([0_u32; size_of::<Open>() / 4], ask);
    all.into_iter()
        .filter(|[_, kind]| *kind == WITH_A_PATH)
        .filter_map(|[number, _]| {
            let number = i32::try_from(number).ok()?;
            // SAFETY: the record is as large as the size says, and outlives the call.
            let open: OpenNamed =
                filled(|into, size| unsafe { proc_pidfdinfo(id, number, PATH_OF, into, size) })?;
            path(&open.file)
        })
        .collect()
}

/// The program of a process and the libraries it loaded, each file once.
pub fn loaded(pid: u32) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut from = 0;
    while let Some(mapped) = told::<Mapped>(pid, NEXT_MAPPED_FILE, from) {
        if let Some(file) = path(&mapped.file) {
            if all.last() != Some(&file) {
                all.push(file);
            }
        }
        let next = mapped.address.saturating_add(mapped.size);
        if next <= from {
            break;
        }
        from = next;
    }
    all
}

/// The words a process was started with, and after them its environment.
pub struct Words {
    pub given: Vec<String>,
    pub environment: Vec<String>,
}

#[allow(unsafe_code)]
pub fn words(pid: u32) -> Option<Words> {
    let name = [WORDS[0], WORDS[1], i32::try_from(pid).ok()?];
    let mut held = vec![0_u8; 1 << 20];
    let mut size = held.len();
    // SAFETY: the name has three numbers, and `held` is as large as `size` says.
    let answer = unsafe {
        sysctl(
            name.as_ptr(),
            3,
            held.as_mut_ptr().cast(),
            &raw mut size,
            std::ptr::null(),
            0,
        )
    };
    if answer != 0 {
        return None;
    }
    read_words(held.get(..size)?)
}

/// The count of the words, the program's path, zeroes up to the next word, then each word and each
/// variable ended by a zero.
fn read_words(held: &[u8]) -> Option<Words> {
    let (count, rest) = held.split_first_chunk()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let after_program = &rest[rest.iter().position(|b| *b == 0)?..];
    let first = after_program.iter().position(|b| *b != 0)?;
    let mut all = after_program[first..]
        .split(|b| *b == 0)
        .map(|word| String::from_utf8_lossy(word).into_owned());
    let given: Vec<String> = all.by_ref().take(count).collect();
    let environment = all.take_while(|word| !word.is_empty()).collect();
    (given.len() == count && count > 0).then_some(Words { given, environment })
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::process::{sys, Alive};

    fn said(program: &str, args: &[&str]) -> String {
        let mut asked = Command::new(program);
        asked.args(args).env("LC_ALL", "C").env("TZ", "UTC0");
        let out = asked.output().expect("the system's own program runs");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// Records written by `ps` are compared with what is read here, so both have to say the same.
    #[test]
    fn a_process_is_told_as_the_systems_own_programs_tell_it() {
        let folder = std::env::temp_dir().join(format!("ns-process-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the folder is made");
        let folder = std::fs::canonicalize(&folder).expect("its own name");
        let file = folder.join("log");
        let mut child = Command::new("sleep")
            .arg("60")
            .current_dir(&folder)
            .stdout(std::fs::File::create(&file).expect("the file is made"))
            .spawn()
            .expect("it starts");
        let pid = child.id();
        let id = pid.to_string();

        assert_eq!(
            sys::start_time(&id),
            said("ps", &["-o", "lstart=", "-p", &id])
        );
        assert_eq!(sys::parent(&id), Some(std::process::id().to_string()));
        assert_eq!(sys::command_line(&id).as_deref(), Some("sleep 60"));
        assert_eq!(sys::cwd(&id).as_deref(), folder.to_str());
        assert_eq!(sys::alive(&id), Alive::Yes);
        assert!(open_files(pid).contains(&file));
        assert!(loaded(pid).iter().any(|path| path.ends_with("bin/sleep")));
        let inside = sys::inside(std::slice::from_ref(&folder)).expect("it says");
        assert!(inside.iter().any(|(_, one)| one.pid == pid && one.runs));

        child.kill().expect("it ends");
        let left = || process(pid).is_some_and(|one| one.ended);
        while !left() {
            std::thread::yield_now();
        }
        assert_eq!(sys::alive(&id), Alive::No, "it waits to be collected");
        child.wait().expect("it is collected");
        assert_eq!(sys::alive(&id), Alive::No);
        std::fs::remove_dir_all(&folder).expect("the folder is removed");
    }

    /// What says which command of a program runs reads its words, and a break inside one ends none.
    #[test]
    fn a_word_that_holds_a_tab_or_a_line_end_is_shown_as_ps_shows_it() {
        let mut child = Command::new("sh")
            .args(["-c", "read line; :", "a\tb", "c\nd", "é"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("it starts");
        let pid = child.id().to_string();
        let shown = sys::command_line(&pid).expect("it is told");
        let mut ps = Command::new("ps");
        ps.args(["-ww", "-o", "args=", "-p", &pid])
            .env("LC_ALL", "C.UTF-8");
        let out = ps.output().expect("ps runs");
        child.kill().expect("it ends");
        child.wait().expect("it is collected");
        assert_eq!(shown, String::from_utf8_lossy(&out.stdout).trim_end());
    }
}
