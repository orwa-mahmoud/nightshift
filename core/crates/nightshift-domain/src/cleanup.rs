//! What Cleaner may take: a temporary file's leftover, once what its lifecycle row names as its
//! release holds, and never anything else. Every decision is made from facts read on disk just
//! before it, never from a file's age alone, and every skip says why.

use std::fmt;

use crate::lifecycle::Release;

/// Where a shift stands, for its leftovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    /// Done: every item closed, nothing works on it.
    Finished,
    /// Filed by Archive.
    Filed,
    /// Stopped or ended with work still open: it can be resumed.
    Resumable,
    /// Armed: a session or the watchman works on it.
    Working,
}

impl Standing {
    /// The standing of something every shift shares: the least settled of them.
    #[must_use]
    pub fn of_all(runs: &[Self]) -> Self {
        runs.iter().copied().max().unwrap_or(Self::Finished)
    }
}

/// What sets a leftover apart before its release is weighed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    None,
    /// It is a link, which Cleaner never follows.
    Linked,
    /// The owner's settings exclude its key.
    Excluded,
}

/// What is known of one leftover just before it is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub release: Release,
    pub standing: Standing,
    /// For a held thing: whether its holder still runs; `None` when no holder can be named.
    pub holder_alive: Option<bool>,
    pub watchman_runs: bool,
    pub provision_open: bool,
    pub guard: Guard,
    /// Its age in days, and the days the owner's settings keep disposable files for.
    pub age_days: u64,
    pub keep_days: u64,
}

/// Why a leftover may go, or why it stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    ShiftFinished,
    ShiftFiled,
    HolderExited,
    NoInstall,
    NoWatchman,
    ShiftResumable,
    ShiftWorking,
    Linked,
    Excluded,
    /// Only its producer or the owner removes it.
    NotCleaners,
    HolderRuns,
    /// Nothing names what holds it.
    HolderUnknown,
    InstallOpen,
    WatchmanRuns,
    /// It is younger than the days the owner's settings keep disposable files for.
    Young(u64),
}

impl Why {
    /// The name a page words it by.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::ShiftFinished => "shiftFinished",
            Self::ShiftFiled => "shiftFiled",
            Self::HolderExited => "holderExited",
            Self::NoInstall => "noInstall",
            Self::NoWatchman => "noWatchman",
            Self::ShiftResumable => "shiftResumable",
            Self::ShiftWorking => "shiftWorking",
            Self::Linked => "linked",
            Self::Excluded => "excluded",
            Self::NotCleaners => "notCleaners",
            Self::HolderRuns => "holderRuns",
            Self::HolderUnknown => "holderUnknown",
            Self::InstallOpen => "installOpen",
            Self::WatchmanRuns => "watchmanRuns",
            Self::Young(_) => "young",
        }
    }

    /// The days the owner's settings keep it for, when they are why it stays.
    #[must_use]
    pub fn keep_days(self) -> Option<u64> {
        match self {
            Self::Young(days) => Some(days),
            _ => None,
        }
    }
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let said = match self {
            Self::ShiftFinished => "its shift finished",
            Self::ShiftFiled => "its shift is filed",
            Self::HolderExited => "its holder exited",
            Self::NoInstall => "no provisioning transaction is open",
            Self::NoWatchman => "no watchman runs",
            Self::ShiftResumable => "its shift stopped with work open and can be resumed",
            Self::ShiftWorking => "its shift is working",
            Self::Linked => "it is a link, which Cleaner never follows",
            Self::Excluded => "your settings exclude it",
            Self::NotCleaners => "only its producer or you remove it",
            Self::HolderRuns => "the process holding it still runs",
            Self::HolderUnknown => "no holder it can name: it is not a lock Cleaner recognises",
            Self::InstallOpen => "a provisioning transaction is still open",
            Self::WatchmanRuns => "the watchman still runs",
            Self::Young(days) => {
                return write!(f, "your settings keep disposable files for {days} days");
            }
        };
        f.write_str(said)
    }
}

/// Whether a leftover may go, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Take(Why),
    Skip(Why),
}

fn run_stands(standing: Standing) -> Result<Why, Why> {
    match standing {
        Standing::Finished => Ok(Why::ShiftFinished),
        Standing::Filed => Ok(Why::ShiftFiled),
        Standing::Resumable => Err(Why::ShiftResumable),
        Standing::Working => Err(Why::ShiftWorking),
    }
}

/// Whether Cleaner may take the leftover `f` describes.
#[must_use]
pub fn judge(f: &Facts) -> Verdict {
    match f.guard {
        Guard::Linked => return Verdict::Skip(Why::Linked),
        Guard::Excluded => return Verdict::Skip(Why::Excluded),
        Guard::None => {}
    }
    let why = match f.release {
        Release::Kept => Err(Why::NotCleaners),
        Release::ShiftEnded => run_stands(f.standing),
        // A lock is taken only when its holder is gone and nothing could come back for it.
        Release::HolderExited => match f.holder_alive {
            Some(true) => Err(Why::HolderRuns),
            None => Err(Why::HolderUnknown),
            Some(false) => run_stands(f.standing).map(|_| Why::HolderExited),
        },
        Release::ProvisionSettled if f.provision_open => Err(Why::InstallOpen),
        Release::ProvisionSettled => Ok(Why::NoInstall),
        Release::WatchmanGone if f.watchman_runs => Err(Why::WatchmanRuns),
        Release::WatchmanGone => Ok(Why::NoWatchman),
    };
    match why {
        Err(skip) => Verdict::Skip(skip),
        Ok(_) if f.age_days < f.keep_days => Verdict::Skip(Why::Young(f.keep_days)),
        Ok(take) => Verdict::Take(take),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(release: Release, standing: Standing) -> Facts {
        Facts {
            release,
            standing,
            holder_alive: None,
            watchman_runs: false,
            provision_open: false,
            guard: Guard::None,
            age_days: 30,
            keep_days: 0,
        }
    }

    #[test]
    fn a_runs_scratch_goes_only_once_the_run_is_done_or_filed() {
        for (standing, takes) in [
            (Standing::Finished, true),
            (Standing::Filed, true),
            (Standing::Resumable, false),
            (Standing::Working, false),
        ] {
            let v = judge(&facts(Release::ShiftEnded, standing));
            assert_eq!(matches!(v, Verdict::Take(_)), takes, "{standing:?}: {v:?}");
        }
    }

    #[test]
    fn a_lock_goes_only_when_its_holder_is_gone_and_its_run_is_done() {
        let lock = |alive, standing| Facts {
            holder_alive: alive,
            ..facts(Release::HolderExited, standing)
        };
        assert_eq!(
            judge(&lock(Some(false), Standing::Finished)),
            Verdict::Take(Why::HolderExited)
        );
        assert!(matches!(
            judge(&lock(Some(true), Standing::Finished)),
            Verdict::Skip(_)
        ));
        assert!(matches!(
            judge(&lock(None, Standing::Finished)),
            Verdict::Skip(_)
        ));
        assert!(matches!(
            judge(&lock(Some(false), Standing::Resumable)),
            Verdict::Skip(_)
        ));
    }

    #[test]
    fn kept_files_links_exclusions_and_young_files_stay_and_age_alone_never_takes() {
        assert!(matches!(
            judge(&facts(Release::Kept, Standing::Filed)),
            Verdict::Skip(_)
        ));
        let linked = Facts {
            guard: Guard::Linked,
            ..facts(Release::ShiftEnded, Standing::Finished)
        };
        assert_eq!(judge(&linked), Verdict::Skip(Why::Linked));
        let excluded = Facts {
            guard: Guard::Excluded,
            ..facts(Release::ShiftEnded, Standing::Finished)
        };
        assert!(matches!(judge(&excluded), Verdict::Skip(_)));
        let young = Facts {
            age_days: 1,
            keep_days: 7,
            ..facts(Release::ShiftEnded, Standing::Finished)
        };
        assert_eq!(judge(&young), Verdict::Skip(Why::Young(7)));
        // However old, scratch of a working shift stays.
        let old = Facts {
            age_days: 10_000,
            ..facts(Release::ShiftEnded, Standing::Working)
        };
        assert!(matches!(judge(&old), Verdict::Skip(_)));
    }

    #[test]
    fn the_watchman_and_provisioning_scratch_wait_for_their_owner() {
        let tick = |runs| Facts {
            watchman_runs: runs,
            ..facts(Release::WatchmanGone, Standing::Working)
        };
        assert!(matches!(judge(&tick(true)), Verdict::Skip(_)));
        assert_eq!(judge(&tick(false)), Verdict::Take(Why::NoWatchman));
        let open = Facts {
            provision_open: true,
            ..facts(Release::ProvisionSettled, Standing::Finished)
        };
        assert!(matches!(judge(&open), Verdict::Skip(_)));
        assert_eq!(
            Standing::of_all(&[Standing::Filed, Standing::Resumable]),
            Standing::Resumable
        );
        assert_eq!(Standing::of_all(&[]), Standing::Finished);
    }
}
