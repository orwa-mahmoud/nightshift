//! The checks Windows answers itself, through a handle to the process or to a snapshot of
//! the process list, opened, read and closed: no program is started, so a check takes
//! microseconds. Each `unsafe` block is one
//! call into the Windows API, with arguments this module owns for the length of the call.

use super::super::{filetime_epoch, filetime_text, Alive};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, ERROR_INVALID_PARAMETER, FILETIME, HANDLE,
    HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, STILL_ACTIVE,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Mark this process's standard input, output and error as not inherited. Windows hands
/// every inheritable handle to each process started, so one started to outlive this
/// process would keep its output open; the standard library still gives each child its
/// own copies where it asks for them.
pub fn keep_own_handles() {
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: `GetStdHandle` takes a plain value and answers this process's handle,
        // or null or invalid when it has none.
        let handle = unsafe { GetStdHandle(which) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: the handle is this process's own and stays open; only its inherit flag
        // changes. A handle that is no pipe or file refuses, and stays as it was.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

/// One process in a snapshot of the process list.
pub struct Listed {
    pub pid: u32,
    pub parent: u32,
    /// Its program's file name, `ns.exe` say.
    pub exe: String,
}

/// Every running process, its parent and its program, from one snapshot; `None` when
/// Windows would not take one.
pub fn snapshot() -> Option<Vec<Listed>> {
    // SAFETY: `CreateToolhelp32Snapshot` takes plain values and answers a handle.
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let held = Opened(handle);
    // SAFETY: an all-zero PROCESSENTRY32W is a valid value of this plain C struct.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).ok()?;
    let mut all = Vec::new();
    // SAFETY: the snapshot is open, and `entry` with its size set outlives the call.
    let mut more = unsafe { Process32FirstW(held.0, &raw mut entry) } != 0;
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        all.push(Listed {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            exe: String::from_utf16_lossy(&entry.szExeFile[..len]),
        });
        // SAFETY: as for the first entry.
        more = unsafe { Process32NextW(held.0, &raw mut entry) } != 0;
    }
    Some(all)
}

/// An open process handle, closed when dropped.
struct Opened(HANDLE);

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the handle came from `OpenProcess` and is closed only here, once.
        unsafe { CloseHandle(self.0) };
    }
}

/// What opening a process found.
enum Open {
    Handle(Opened),
    /// No process has the id.
    Gone,
    /// It exists, or the system would not say: another user's, say.
    Unreadable,
}

fn open(pid: u32) -> Open {
    // SAFETY: `OpenProcess` takes plain values and answers a handle or null.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if !handle.is_null() {
        return Open::Handle(Opened(handle));
    }
    // SAFETY: reads this thread's last error, which `OpenProcess` just set.
    if unsafe { GetLastError() } == ERROR_INVALID_PARAMETER {
        Open::Gone
    } else {
        Open::Unreadable
    }
}

pub fn alive(pid: u32) -> Alive {
    let process = match open(pid) {
        Open::Handle(process) => process,
        Open::Gone => return Alive::No,
        Open::Unreadable => return Alive::Unknown,
    };
    let mut code = 0_u32;
    // SAFETY: the handle is open, and `code` outlives the call that writes it.
    if unsafe { GetExitCodeProcess(process.0, &raw mut code) } == 0 {
        return Alive::Unknown;
    }
    // A process that ended stays openable while a handle to it is held elsewhere.
    if code == STILL_ACTIVE.unsigned_abs() {
        Alive::Yes
    } else {
        Alive::No
    }
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// When a process was created and the processor time it used, both in ticks of 100 ns.
fn times(process: &Opened) -> Option<(u64, u64)> {
    let empty = || FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (empty(), empty(), empty(), empty());
    // SAFETY: the handle is open, and the four times outlive the call that writes them.
    let read = unsafe {
        GetProcessTimes(
            process.0,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    (read != 0).then(|| (ticks(created), ticks(kernel) + ticks(user)))
}

pub fn start_time(pid: u32) -> Option<String> {
    let Open::Handle(process) = open(pid) else {
        return None;
    };
    times(&process).map(|(created, _)| filetime_text(created))
}

/// The memory a process keeps in the computer's, in bytes.
fn resident(process: &Opened) -> Option<u64> {
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    // SAFETY: the handle is open, and `counters`, of the size named, outlives the call.
    let read = unsafe { K32GetProcessMemoryInfo(process.0, &raw mut counters, size) };
    (read != 0)
        .then(|| u64::try_from(counters.WorkingSetSize).ok())
        .flatten()
}

/// The memory the process `pid` holds for itself, in bytes.
pub fn own_memory(pid: u32) -> Option<u64> {
    let Open::Handle(process) = open(pid) else {
        return None;
    };
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size,
        ..PROCESS_MEMORY_COUNTERS_EX::default()
    };
    // SAFETY: the handle is open, and `counters`, of the size named, outlives the call, which takes
    // the longer layout where that size is its own.
    let read = unsafe { K32GetProcessMemoryInfo(process.0, (&raw mut counters).cast(), size) };
    (read != 0)
        .then(|| u64::try_from(counters.PrivateUsage).ok())
        .flatten()
}

/// What the system counts for one process; what it does not tell is absent.
#[derive(Default)]
pub struct Counted {
    /// When it started, in UNIX seconds.
    pub started: Option<i64>,
    /// Its processor time, in hundredths of a second.
    pub cpu: Option<i64>,
    /// Its resident memory, in bytes.
    pub memory: Option<u64>,
}

/// What the system counts for the process `pid`; `None` once it is gone.
pub fn counted(pid: u32) -> Option<Counted> {
    const TICKS_PER_CENTISECOND: u64 = 100_000;
    let process = match open(pid) {
        Open::Handle(process) => process,
        Open::Gone => return None,
        Open::Unreadable => return Some(Counted::default()),
    };
    let times = times(&process);
    Some(Counted {
        started: times.map(|(created, _)| filetime_epoch(created)),
        cpu: times.and_then(|(_, used)| i64::try_from(used / TICKS_PER_CENTISECOND).ok()),
        memory: resident(&process),
    })
}
