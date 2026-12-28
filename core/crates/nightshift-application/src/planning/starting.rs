//! One Start of a shift at a time: whoever prepares and launches it holds its start lock, so
//! however many Starts come at the same moment, the first works it and the others find it at work.

use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::system::lock::PidLock;
use crate::system::process::{pid_alive, Alive};

/// How often the lock is tried, a fifth of a second apart: long enough for a Start to prepare the
/// shift and see its worker stay up, and within what the app waits for a command.
const TRIES: u32 = 200;

/// The variable a Start names itself by to the steps it runs as processes of their own.
pub const HELD_BY: &str = "NIGHTSHIFT_START_PID";

/// The start lock of a shift.
pub enum Held {
    /// This process took it, and lets it go when this is dropped.
    Taken(PidLock),
    /// The Start this step belongs to holds it.
    ByItsStart,
}

/// Another Start holds the lock and did not end in time: its process, when it is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Busy(pub String);

impl Busy {
    /// Why the start lock of `shift` was not taken, and what to do about it. No process is named
    /// where the lock could not be written.
    #[must_use]
    pub fn told(&self, shift: &str) -> (String, String) {
        let Self(pid) = self;
        if pid.is_empty() {
            return (
                format!("start the lock for starting {shift} was not taken, though no process holds it"),
                "check that .nightshift/ and all in it are yours to write and the disk has room, then run this again".to_owned(),
            );
        }
        (
            format!("start another Start of {shift} is under way (process {pid})"),
            format!("run this again once it is through; if it hangs, end process {pid} first"),
        )
    }
}

/// The start lock of the site's shift. A layout without the folder keeps one shift, which its own
/// lock and lease guard.
fn lock_of(site: &Site) -> Option<PathBuf> {
    let shift = site.selected_shift().filter(|s| !s.is_empty())?;
    Some(site.path("starting")?.join(shift.replace('/', "-")))
}

/// The process that holds the lock `dir`, empty when none is named.
fn holder(dir: &Path) -> String {
    crate::system::fs::read_to_string(dir.join("pid"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// Whether a Start of the site's shift goes on at this moment.
#[must_use]
pub fn under_way(site: &Site) -> bool {
    lock_of(site).is_some_and(|dir| pid_alive(&holder(&dir)) == Alive::Yes)
}

/// Take the start lock of the site's shift, after any Start of it that is under way.
///
/// # Errors
/// Another Start of the shift goes on.
pub fn hold(site: &Site) -> Result<Held, Busy> {
    let Some(dir) = lock_of(site) else {
        return Ok(Held::ByItsStart);
    };
    if crate::system::env::var(HELD_BY).is_ok_and(|pid| !pid.is_empty() && pid == holder(&dir)) {
        return Ok(Held::ByItsStart);
    }
    PidLock::acquire_for_long(&dir, TRIES)
        .map(Held::Taken)
        .ok_or_else(|| Busy(holder(&dir)))
}
