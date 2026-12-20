//! One Start of a shift at a time: whoever prepares and launches it holds its start lock, so
//! however many Starts come at the same moment, the first works it and the others find it at work.

use crate::lock::PidLock;
use crate::site::Site;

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

/// Take the start lock of the site's shift, after any Start of it that is under way.
///
/// # Errors
/// Another Start of the shift goes on.
pub fn hold(site: &Site) -> Result<Held, Busy> {
    let shift = site.selected_shift().unwrap_or_default();
    // A layout without the folder keeps one shift, which its own lock and lease guard.
    let Some(dir) = site
        .path("starting")
        .filter(|_| !shift.is_empty())
        .map(|folder| folder.join(shift.replace('/', "-")))
    else {
        return Ok(Held::ByItsStart);
    };
    let holder = || {
        std::fs::read_to_string(dir.join("pid"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    if std::env::var(HELD_BY).is_ok_and(|pid| !pid.is_empty() && pid == holder()) {
        return Ok(Held::ByItsStart);
    }
    PidLock::acquire_for_long(&dir, TRIES)
        .map(Held::Taken)
        .ok_or_else(|| Busy(holder()))
}
