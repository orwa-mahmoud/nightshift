//! A folder of records another program holds a file of open. Windows refuses to move such a folder;
//! the other systems move it all the same.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use nightshift_domain::ports::open_files::{HeldOpen, OpenFiles};

/// How long a file open for a moment is waited for.
const PATIENCE: Duration = Duration::from_secs(2);
/// How often it is looked at meanwhile.
const EVERY: Duration = Duration::from_millis(100);

/// Whether the system refused because a file is in use, or is just being taken away.
pub(crate) fn in_use(e: &io::Error) -> bool {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    cfg!(windows)
        && matches!(
            e.raw_os_error(),
            Some(ACCESS_DENIED | SHARING_VIOLATION | LOCK_VIOLATION)
        )
}

/// `act`, tried again for a moment while the system says a file is in use. Any other error, and
/// every error outside Windows, is answered at once.
///
/// # Errors
/// What `act` answered last.
pub(crate) fn patiently<T>(act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    again_while(in_use, (PATIENCE, EVERY), act)
}

fn again_while<T>(
    waits: impl Fn(&io::Error) -> bool,
    (patience, every): (Duration, Duration),
    mut act: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let began = Instant::now();
    loop {
        match act() {
            Err(e) if waits(&e) && began.elapsed() < patience => std::thread::sleep(every),
            done => return done,
        }
    }
}

/// The adapter for files another program holds open.
pub struct SystemOpenFiles;

impl OpenFiles for SystemOpenFiles {
    fn held_in(&self, folder: &Path) -> Option<HeldOpen> {
        held_in(folder)
    }

    fn patiently(&self, act: &mut dyn FnMut() -> io::Result<()>) -> io::Result<()> {
        patiently(act)
    }
}

/// A file under `folder` that another program still holds open after a moment's wait.
#[cfg(windows)]
pub(crate) fn held_in(folder: &Path) -> Option<HeldOpen> {
    let mut held = None;
    let free = patiently(|| {
        held = sys::open_elsewhere(folder);
        match &held {
            Some((_, e)) => Err(io::Error::from_raw_os_error(*e)),
            None => Ok(()),
        }
    });
    let (file, _) = held.filter(|_| free.is_err())?;
    let by = sys::holder(&file);
    Some(HeldOpen { file, by })
}

/// No file: a folder moves whoever holds its files open.
#[cfg(not(windows))]
fn held_in(_folder: &Path) -> Option<HeldOpen> {
    None
}

#[cfg(windows)]
mod sys {
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    use windows_sys::Win32::System::RestartManager::{
        RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
        RM_PROCESS_INFO,
    };

    /// The first file under `folder` that does not open for this process alone, with the error.
    pub fn open_elsewhere(folder: &Path) -> Option<(PathBuf, i32)> {
        for entry in std::fs::read_dir(folder).ok()?.filter_map(Result::ok) {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
                continue;
            };
            if kind.is_dir() {
                if let Some(found) = open_elsewhere(&path) {
                    return Some(found);
                }
            } else if kind.is_file() {
                let alone = std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(&path);
                let code = alone.err().and_then(|e| e.raw_os_error());
                if let Some(code) = code.filter(|c| {
                    [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION]
                        .iter()
                        .any(|held| u32::try_from(*c) == Ok(*held))
                }) {
                    return Some((path, code));
                }
            }
        }
        None
    }

    /// The name of the program that holds `file`, as the Restart Manager tells it. Each `unsafe`
    /// block is one call into the Windows API, with arguments that live for the length of the call.
    #[allow(unsafe_code)]
    pub fn holder(file: &Path) -> Option<String> {
        const DONE: u32 = 0;
        let mut session = 0;
        let mut key = [0_u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: `key` holds the session key's length and its end, as the call asks.
        if unsafe { RmStartSession(&raw mut session, 0, key.as_mut_ptr()) } != DONE {
            return None;
        }
        let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        let names = [name.as_ptr()];
        // SAFETY: one name is passed, which ends in a zero and outlives the call; no process and
        // no service is named.
        let asked = unsafe {
            RmRegisterResources(
                session,
                1,
                names.as_ptr(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
            )
        };
        // SAFETY: an all-zero RM_PROCESS_INFO is a valid value of this plain C struct.
        let mut found: [RM_PROCESS_INFO; 4] = unsafe { std::mem::zeroed() };
        let (mut needed, mut count, mut reasons) = (0, 4, 0);
        let listed = asked == DONE && {
            // SAFETY: `count` is the length of `found`, and each argument outlives the call.
            let answer = unsafe {
                RmGetList(
                    session,
                    &raw mut needed,
                    &raw mut count,
                    found.as_mut_ptr(),
                    &raw mut reasons,
                )
            };
            answer == DONE
        };
        // SAFETY: the session was started above and is ended once.
        unsafe { RmEndSession(session) };
        if !listed || count == 0 {
            return None;
        }
        let app = &found[0].strAppName;
        let len = app.iter().position(|&c| c == 0).unwrap_or(app.len());
        Some(String::from_utf16_lossy(&app[..len])).filter(|name| !name.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: (Duration, Duration) = (Duration::from_millis(50), Duration::from_millis(1));

    #[test]
    fn a_file_in_use_is_waited_for_and_any_other_error_is_not() {
        let busy = |e: &io::Error| e.kind() == io::ErrorKind::ResourceBusy;
        let mut tries = 0;
        let freed = again_while(busy, SOON, || {
            tries += 1;
            if tries < 3 {
                Err(io::ErrorKind::ResourceBusy.into())
            } else {
                Ok(())
            }
        });
        assert!(freed.is_ok());
        assert_eq!(tries, 3);
        let held: io::Result<()> =
            again_while(busy, SOON, || Err(io::ErrorKind::ResourceBusy.into()));
        assert!(held.is_err());
        tries = 0;
        let refused: io::Result<()> = again_while(busy, SOON, || {
            tries += 1;
            Err(io::ErrorKind::NotFound.into())
        });
        assert!(refused.is_err());
        assert_eq!(tries, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_open_is_named_until_it_is_closed() {
        let folder = std::env::temp_dir().join(format!("ns-held-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inbox")).expect("a folder");
        let file = folder.join("inbox/snag-log.md");
        std::fs::write(&file, "text").expect("written");
        assert_eq!(held_in(&folder), None);
        let open = std::fs::File::open(&file).expect("opened");
        assert_eq!(held_in(&folder).expect("held").file, file);
        drop(open);
        assert_eq!(held_in(&folder), None);
        std::fs::remove_dir_all(&folder).expect("removed");
    }
}
