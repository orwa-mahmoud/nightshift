//! How much memory there is, and how much a process takes.

/// What a computer has. None for a figure the system did not give.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Computer {
    /// Its memory, in bytes.
    pub memory: Option<u64>,
    /// How many cores it can run work on at once.
    pub cores: Option<u64>,
}

/// The computer's memory.
pub trait Memory: Send + Sync {
    /// What a process takes for itself, in bytes; memory it shares with others is left out.
    fn own(&self, pid: u32) -> Option<u64>;
    /// What the computer has.
    fn computer(&self) -> Computer;
}
