//! What Cleaner may take: a temporary file's leftover, once what its lifecycle row names as its
//! release holds, and never anything else. Every decision is made from facts read on disk just
//! before it, never from a file's age alone, and every skip says why.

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Take(&'static str),
    Skip(String),
}

fn run_stands(standing: Standing) -> Result<&'static str, String> {
    match standing {
        Standing::Finished => Ok("its shift finished"),
        Standing::Filed => Ok("its shift is filed"),
        Standing::Resumable => {
            Err("its shift stopped with work open and can be resumed".to_owned())
        }
        Standing::Working => Err("its shift is working".to_owned()),
    }
}

/// Whether Cleaner may take the leftover `f` describes.
#[must_use]
pub fn judge(f: &Facts) -> Verdict {
    match f.guard {
        Guard::Linked => {
            return Verdict::Skip("it is a link, which Cleaner never follows".to_owned())
        }
        Guard::Excluded => return Verdict::Skip("your settings exclude it".to_owned()),
        Guard::None => {}
    }
    let why = match f.release {
        Release::Kept => Err("only its producer or you remove it".to_owned()),
        Release::ShiftEnded => run_stands(f.standing),
        // A lock is taken only when its holder is gone and nothing could come back for it.
        Release::HolderExited => match f.holder_alive {
            Some(true) => Err("the process holding it still runs".to_owned()),
            None => Err("no holder it can name: it is not a lock Cleaner recognises".to_owned()),
            Some(false) => run_stands(f.standing).map(|_| "its holder exited"),
        },
        Release::ProvisionSettled if f.provision_open => {
            Err("a provisioning transaction is still open".to_owned())
        }
        Release::ProvisionSettled => Ok("no provisioning transaction is open"),
        Release::WatchmanGone if f.watchman_runs => Err("the watchman still runs".to_owned()),
        Release::WatchmanGone => Ok("no watchman runs"),
    };
    match why {
        Err(skip) => Verdict::Skip(skip),
        Ok(_) if f.age_days < f.keep_days => Verdict::Skip(format!(
            "your settings keep disposable files for {} days",
            f.keep_days
        )),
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
            Verdict::Take("its holder exited")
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
        assert!(matches!(judge(&linked), Verdict::Skip(s) if s.contains("link")));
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
        assert!(matches!(judge(&young), Verdict::Skip(s) if s.contains("7 days")));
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
        assert_eq!(judge(&tick(false)), Verdict::Take("no watchman runs"));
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
