//! The size of the computer the core runs on: its memory and its processor cores.

/// What the computer has; a part the system does not tell is absent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Computer {
    /// Its memory, in bytes.
    pub memory: Option<u64>,
    /// The processor cores a program can use at once.
    pub cores: Option<u64>,
}

impl Computer {
    /// The computer this runs on.
    #[must_use]
    pub fn now() -> Self {
        Self {
            memory: sys::memory(),
            cores: std::thread::available_parallelism()
                .ok()
                .and_then(|cores| u64::try_from(cores.get()).ok()),
        }
    }
}

#[cfg(target_os = "macos")]
mod sys {
    pub fn memory() -> Option<u64> {
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    #[allow(unsafe_code)]
    pub fn memory() -> Option<u64> {
        let mut status = MEMORYSTATUSEX {
            dwLength: u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>()).ok()?,
            ..MEMORYSTATUSEX::default()
        };
        // SAFETY: `status` names its own size, as the call asks, and outlives it.
        let read = unsafe { GlobalMemoryStatusEx(&raw mut status) };
        (read != 0).then_some(status.ullTotalPhys)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod sys {
    /// The first line of the kernel's own table: `MemTotal:       16314880 kB`.
    pub fn memory() -> Option<u64> {
        let table = std::fs::read_to_string("/proc/meminfo").ok()?;
        let total = table
            .lines()
            .find_map(|line| line.strip_prefix("MemTotal:"))?;
        let kib: u64 = total.trim().strip_suffix("kB")?.trim().parse().ok()?;
        Some(kib * 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::Computer;

    #[test]
    fn the_computer_tells_its_memory_and_cores() {
        let computer = Computer::now();
        assert!(computer.memory.is_some_and(|bytes| bytes > 100_000_000));
        assert!(computer.cores.is_some_and(|cores| cores > 0));
    }
}
