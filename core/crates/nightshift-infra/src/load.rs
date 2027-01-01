//! The adapter for how busy the computer is as a whole.

use std::path::Path;

use nightshift_domain::ports::load::{Load, Room};

/// The load of the computer the program runs on.
pub struct SystemLoad;

impl Load for SystemLoad {
    fn memory_in_use(&self) -> Option<u64> {
        sys::memory_in_use()
    }

    fn processor_time(&self) -> Option<i64> {
        sys::processor_time()
    }

    fn room(&self, at: &Path) -> Option<Room> {
        disk::room(at)
    }
}

#[cfg(target_os = "macos")]
mod sys {
    /// The kernel's counts of pages, as its `vm_statistics64` lays them out.
    #[repr(C)]
    #[derive(Default)]
    struct Pages {
        free: u32,
        active: u32,
        inactive: u32,
        wired: u32,
        events: [u64; 9],
        purgeable: u32,
        speculative: u32,
        compressions: [u64; 4],
        compressor: u32,
        throttled: u32,
        of_files: u32,
        of_programs: u32,
        compressed: u64,
    }

    /// The ticks all cores spent, a hundred to a second.
    #[repr(C)]
    #[derive(Default)]
    struct Ticks {
        user: u32,
        system: u32,
        idle: u32,
        nice: u32,
    }

    const PAGES: i32 = 4;
    const TICKS: i32 = 3;

    extern "C" {
        fn mach_host_self() -> u32;
        fn host_page_size(host: u32, size: *mut usize) -> i32;
        fn host_statistics(host: u32, kind: i32, into: *mut i32, count: *mut u32) -> i32;
        fn host_statistics64(host: u32, kind: i32, into: *mut i32, count: *mut u32) -> i32;
    }

    /// The size of `T` as the kernel counts it, in numbers of four bytes.
    fn count_of<T>() -> Option<u32> {
        u32::try_from(size_of::<T>() / size_of::<i32>()).ok()
    }

    #[allow(unsafe_code)]
    pub fn memory_in_use() -> Option<u64> {
        let mut pages = Pages::default();
        let mut count = count_of::<Pages>()?;
        let mut size = 0_usize;
        // SAFETY: `pages` is as large as `count` says, and both outlive the calls.
        let answers = unsafe {
            let host = mach_host_self();
            [
                host_statistics64(host, PAGES, (&raw mut pages).cast(), &raw mut count),
                host_page_size(host, &raw mut size),
            ]
        };
        let held = u64::from(pages.of_programs.saturating_sub(pages.purgeable))
            + u64::from(pages.wired)
            + u64::from(pages.compressor);
        (answers == [0, 0]).then_some(held * u64::try_from(size).ok()?)
    }

    #[allow(unsafe_code)]
    pub fn processor_time() -> Option<i64> {
        let mut ticks = Ticks::default();
        let mut count = count_of::<Ticks>()?;
        // SAFETY: `ticks` is as large as `count` says, and both outlive the call.
        let answer = unsafe {
            host_statistics(
                mach_host_self(),
                TICKS,
                (&raw mut ticks).cast(),
                &raw mut count,
            )
        };
        let worked = i64::from(ticks.user) + i64::from(ticks.system) + i64::from(ticks.nice);
        (answer == 0).then_some(worked)
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    /// The system counts time in tenths of a microsecond.
    const IN_A_HUNDREDTH: i64 = 100_000;

    #[allow(unsafe_code)]
    pub fn memory_in_use() -> Option<u64> {
        let mut status = MEMORYSTATUSEX {
            dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
            ..MEMORYSTATUSEX::default()
        };
        // SAFETY: `status` names its own size, as the call asks, and outlives it.
        let read = unsafe { GlobalMemoryStatusEx(&raw mut status) };
        (read != 0).then(|| status.ullTotalPhys.saturating_sub(status.ullAvailPhys))
    }

    fn hundredths(time: FILETIME) -> i64 {
        ((i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)) / IN_A_HUNDREDTH
    }

    #[allow(unsafe_code)]
    pub fn processor_time() -> Option<i64> {
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: the three times outlive the call.
        let read = unsafe { GetSystemTimes(&raw mut idle, &raw mut kernel, &raw mut user) };
        // The kernel's time holds the idle one.
        (read != 0).then(|| hundredths(kernel) - hundredths(idle) + hundredths(user))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod sys {
    pub fn memory_in_use() -> Option<u64> {
        let table = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kib = |name: &str| -> Option<u64> {
            let line = table.lines().find_map(|line| line.strip_prefix(name))?;
            line.trim().strip_suffix("kB")?.trim().parse().ok()
        };
        Some(kib("MemTotal:")?.saturating_sub(kib("MemAvailable:")?) * 1024)
    }

    /// The first line of the kernel's table: user, nice, system, idle, waiting for the disk, then
    /// two kinds of interrupts, in hundredths of a second.
    pub fn processor_time() -> Option<i64> {
        let table = std::fs::read_to_string("/proc/stat").ok()?;
        let all: Vec<i64> = table
            .lines()
            .next()?
            .strip_prefix("cpu ")?
            .split_whitespace()
            .map_while(|figure| figure.parse().ok())
            .collect();
        let [user, nice, system, _, _, interrupts @ ..] = all.as_slice() else {
            return None;
        };
        Some(user + nice + system + interrupts.iter().take(2).sum::<i64>())
    }
}

#[cfg(unix)]
mod disk {
    use std::path::Path;

    use super::Room;

    /// The line `df` prints for one disk: its name, which may hold blanks, then its size, what is
    /// used and what is free in KiB.
    fn told(line: &str) -> Option<Room> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let figures = words.windows(4).skip(1).find_map(|four| {
            let [total, used, free, share] = four else {
                return None;
            };
            let figure = |word: &str| word.parse::<u64>().ok();
            (share.ends_with('%') && figure(used).is_some())
                .then(|| figure(total).zip(figure(free)))
                .flatten()
        });
        let (total, free) = figures?;
        Some(Room {
            total: total * 1024,
            free: free * 1024,
        })
    }

    pub fn room(at: &Path) -> Option<Room> {
        let out = std::process::Command::new("df")
            .arg("-kP")
            .arg(at)
            .output()
            .ok()?;
        told(String::from_utf8_lossy(&out.stdout).lines().last()?)
    }

    #[cfg(test)]
    #[test]
    fn a_disk_whose_name_holds_blanks_and_numbers_is_read() {
        let room = told("//me@host/Time 1 2 3 971350180 659311536 286261276 70% /Volumes/Time 1");
        assert_eq!(
            room,
            Some(Room {
                total: 971_350_180 * 1024,
                free: 286_261_276 * 1024
            })
        );
        assert_eq!(told("Filesystem 1024-blocks Used Available Capacity"), None);
    }
}

#[cfg(windows)]
mod disk {
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    use super::Room;

    #[allow(unsafe_code)]
    pub fn room(at: &Path) -> Option<Room> {
        let name: Vec<u16> = at.as_os_str().encode_wide().chain(Some(0)).collect();
        let (mut free, mut total) = (0_u64, 0_u64);
        // SAFETY: the name ends in a zero, and both figures outlive the call.
        let read = unsafe {
            GetDiskFreeSpaceExW(
                name.as_ptr(),
                &raw mut free,
                &raw mut total,
                std::ptr::null_mut(),
            )
        };
        (read != 0).then_some(Room { total, free })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use nightshift_domain::ports::load::Load as _;
    use nightshift_domain::ports::memory::Memory as _;

    use super::SystemLoad;

    #[test]
    fn the_computer_tells_its_load() {
        let has = crate::computer::SystemMemory.computer().memory;
        let held = SystemLoad.memory_in_use().expect("the memory in use");
        assert!(
            held > 50_000_000 && has.is_some_and(|has| held < has),
            "{held}"
        );
        let room = SystemLoad.room(&std::env::temp_dir()).expect("the disk");
        assert!(room.free > 0 && room.free < room.total, "{room:?}");
    }

    #[test]
    fn work_counts_as_processor_time() {
        let before = SystemLoad.processor_time().expect("the time");
        let end = Instant::now() + Duration::from_millis(300);
        while Instant::now() < end {
            std::hint::spin_loop();
        }
        let worked = SystemLoad.processor_time().expect("the time") - before;
        assert!(worked >= 10, "{worked} hundredths");
    }
}
