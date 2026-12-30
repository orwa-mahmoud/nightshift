//! The memory a process holds for itself. The resident memory a process list tells counts what
//! programs share in each of them, so the sum over a browser's processes says far more than they
//! take together.

#[cfg(target_os = "macos")]
mod sys {
    /// The figures the system keeps of one process, in the first of its layouts.
    #[repr(C)]
    #[derive(Default)]
    struct Usage {
        id: [u8; 16],
        user_time: u64,
        system_time: u64,
        idle_wakeups: u64,
        interrupt_wakeups: u64,
        page_ins: u64,
        wired: u64,
        resident: u64,
        /// What Activity Monitor shows as the memory of a process.
        footprint: u64,
        started: u64,
        ended: u64,
    }

    const FIRST_LAYOUT: i32 = 0;

    extern "C" {
        fn proc_pid_rusage(pid: i32, layout: i32, usage: *mut Usage) -> i32;
    }

    #[allow(unsafe_code)]
    pub fn of(pid: u32) -> Option<u64> {
        let pid = i32::try_from(pid).ok()?;
        let mut usage = Usage::default();
        // SAFETY: `usage` has the layout that is asked for, and outlives the call.
        let answer = unsafe { proc_pid_rusage(pid, FIRST_LAYOUT, &raw mut usage) };
        (answer == 0).then_some(usage.footprint)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    /// A page that programs share counts in each by its part.
    pub fn of(pid: u32) -> Option<u64> {
        crate::proc_files::shared_out_memory(&pid.to_string())
    }
}

#[cfg(windows)]
mod sys {
    pub fn of(pid: u32) -> Option<u64> {
        super::super::windows::own_memory(pid)
    }
}

/// The memory the process `pid` holds, in bytes, what it shares counted once over all of them;
/// `None` when the system does not tell.
#[must_use]
pub fn of(pid: u32) -> Option<u64> {
    sys::of(pid)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_holds_what_it_filled_and_one_that_is_not_there_tells_nothing() {
        const HELD: usize = 64 << 20;
        let before = super::of(std::process::id()).expect("this process");
        let held = std::hint::black_box(vec![7_u8; HELD]);
        let after = super::of(std::process::id()).expect("this process");
        assert!(after >= before + (HELD as u64) / 2, "{before} then {after}");
        drop(held);
        assert_eq!(super::of(u32::MAX), None);
    }
}
