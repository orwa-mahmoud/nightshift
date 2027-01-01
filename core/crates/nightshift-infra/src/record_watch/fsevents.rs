//! One folder tree watched through macOS's file notifications, with the folders in it that are left
//! out. The system reports a whole tree through one stream, and can be told which folders of it a
//! stream is not for: what changes in those never reaches this program.

use std::ffi::{c_char, c_void, CStr, OsStr};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use objc2_core_foundation::{CFArray, CFRetained, CFString};
use objc2_core_services as system;

/// The most folders one stream can leave out.
const MOST_LEFT_OUT: usize = 8;

/// A change as the system tells it: its path, and whether the system lost count of what changed
/// below it.
pub struct Told {
    pub path: PathBuf,
    pub lost: bool,
}

type Tell = Box<dyn Fn(Told) + Send + Sync>;
type Queue = *mut c_void;

extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> Queue;
    fn dispatch_release(queue: Queue);
    fn dispatch_sync_f(queue: Queue, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn FSEventStreamSetDispatchQueue(stream: system::FSEventStreamRef, queue: Queue);
}

/// A tree being watched until this is dropped.
pub struct Tree {
    stream: system::FSEventStreamRef,
    /// Where the system calls [`changed`], one call at a time.
    queue: Queue,
    /// What [`changed`] is handed; it stays until the last call is over.
    tell: *mut Tell,
}

// SAFETY: the stream and its queue may be used from any thread, and `tell` is only read, by the
// calls on the queue, until `drop` has waited for the last of them.
#[allow(unsafe_code)]
unsafe impl Send for Tree {}

fn named(folders: &[PathBuf]) -> CFRetained<CFArray<CFString>> {
    let names: Vec<_> = folders
        .iter()
        .map(|folder| CFString::from_str(&folder.to_string_lossy()))
        .collect();
    CFArray::from_retained_objects(&names)
}

impl Tree {
    /// Watch everything below `root` but what is in the folders `left_out`, there already or not,
    /// and hand each change to `tell`.
    ///
    /// # Errors
    /// The system opens or starts no stream for it.
    #[allow(unsafe_code)]
    pub fn watch(
        root: &Path,
        left_out: &[PathBuf],
        tell: impl Fn(Told) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let tell: *mut Tell = Box::into_raw(Box::new(Box::new(tell)));
        let mut context = system::FSEventStreamContext {
            version: 0,
            info: tell.cast(),
            retain: None,
            release: None,
            copyDescription: None,
        };
        let roots = named(&[root.to_path_buf()]);
        // SAFETY: the paths are strings, `changed` has the type the system calls, and `tell`, which
        // it is handed, outlives the stream.
        let stream = unsafe {
            system::FSEventStreamCreate(
                None,
                Some(changed),
                &raw mut context,
                roots.as_opaque(),
                system::kFSEventStreamEventIdSinceNow,
                0.0,
                system::kFSEventStreamCreateFlagFileEvents
                    | system::kFSEventStreamCreateFlagNoDefer
                    | system::kFSEventStreamCreateFlagWatchRoot,
            )
        };
        if stream.is_null() {
            // SAFETY: no stream was made, so nothing else holds it.
            drop(unsafe { Box::from_raw(tell) });
            return Err("the system opened no stream for it".to_owned());
        }
        // SAFETY: the label is a C string, and no attributes asks for one call at a time.
        let queue =
            unsafe { dispatch_queue_create(c"nightshift.records".as_ptr(), std::ptr::null()) };
        let tree = Self {
            stream,
            queue,
            tell,
        };
        let left_out = &left_out[..left_out.len().min(MOST_LEFT_OUT)];
        // SAFETY: the stream is open and not started yet, as both calls ask.
        let started = unsafe {
            if !left_out.is_empty()
                && !system::FSEventStreamSetExclusionPaths(stream, named(left_out).as_opaque())
            {
                eprintln!(
                    "ns ui: the system reports every change below {}, those outside the records too",
                    root.display()
                );
            }
            FSEventStreamSetDispatchQueue(stream, queue);
            system::FSEventStreamStart(stream)
        };
        if started {
            Ok(tree)
        } else {
            Err("the system did not start the stream for it".to_owned())
        }
    }
}

impl Drop for Tree {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        extern "C" fn nothing(_: *mut c_void) {}
        // SAFETY: the stream is open and on its queue. Once it is off it, no new call begins, and
        // waiting for the queue leaves none under way, so what the calls read can go.
        unsafe {
            system::FSEventStreamStop(self.stream);
            system::FSEventStreamInvalidate(self.stream);
            dispatch_sync_f(self.queue, std::ptr::null_mut(), nothing);
            system::FSEventStreamRelease(self.stream);
            dispatch_release(self.queue);
            drop(Box::from_raw(self.tell));
        }
    }
}

/// What the system calls with the changes of a stream.
#[allow(unsafe_code)]
unsafe extern "C-unwind" fn changed(
    _stream: system::ConstFSEventStreamRef,
    tell: *mut c_void,
    count: usize,
    paths: NonNull<c_void>,
    flags: NonNull<system::FSEventStreamEventFlags>,
    _ids: NonNull<system::FSEventStreamEventId>,
) {
    // SAFETY: the system hands back what the stream was made with, and `count` paths, each a C
    // string, with as many flags; all of them stay for the length of this call.
    let (tell, paths, flags) = unsafe {
        (
            &*tell.cast::<Tell>(),
            std::slice::from_raw_parts(paths.cast::<*const c_char>().as_ptr(), count),
            std::slice::from_raw_parts(flags.as_ptr(), count),
        )
    };
    for (path, flags) in paths.iter().zip(flags) {
        // SAFETY: as above.
        let path = unsafe { CStr::from_ptr(*path) };
        tell(Told {
            path: PathBuf::from(OsStr::from_bytes(path.to_bytes())),
            lost: flags & system::kFSEventStreamEventFlagMustScanSubDirs != 0,
        });
    }
}
