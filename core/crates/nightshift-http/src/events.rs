//! The events stream the open screens listen on: a server-sent event for each change. The system's
//! file notifications tell of them, and [`OwnLook`] of what they leave out of a shift at work.

use nightshift_application::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tiny_http::Request;

use crate::own_look::OwnLook;
use crate::Shared;
use nightshift_application::app::contract::value;
use nightshift_application::app::records::{beside_records, record_folders, RecordFolders};
use nightshift_application::app::{projects, settings, shifts, timeline};
use nightshift_application::project::workspace::records_folder;
use nightshift_application::told_changes;

/// How long the watcher gathers changes before it tells the screens, so one burst is one event.
const CHANGE_BATCH: Duration = Duration::from_millis(150);
/// How long a quiet stream waits before it sends a comment, so a proxy or a sleeping laptop finds a
/// dead connection.
const KEEPALIVE: Duration = Duration::from_secs(15);

/// How long the app's start waits for the folders to be watched. The system's notifications answer in
/// a few milliseconds, or in many seconds while their service is stuck.
const WATCH_START: Duration = Duration::from_secs(1);

/// Every open stream.
#[derive(Default)]
pub struct Hub {
    listeners: Mutex<Vec<(u64, Sender<String>)>>,
    next: Mutex<u64>,
}

impl Hub {
    fn all(&self) -> std::sync::MutexGuard<'_, Vec<(u64, Sender<String>)>> {
        self.listeners
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Send `event` to every open stream, named by its `type` so a screen's listener for that type
    /// hears it; a stream that has closed is dropped.
    pub fn publish(&self, event: &Value) {
        let frame = frame_of(event);
        self.all().retain(|(_, tx)| tx.send(frame.clone()).is_ok());
    }

    fn listen(&self) -> (u64, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let id = {
            let mut n = self
                .next
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *n += 1;
            *n
        };
        self.all().push((id, tx));
        (id, rx)
    }

    /// Whether a screen listens.
    pub fn is_heard(&self) -> bool {
        !self.all().is_empty()
    }

    fn unlisten(&self, id: u64) {
        self.all().retain(|(n, _)| *n != id);
    }
}

impl nightshift_application::app::catalog::Sink for Hub {
    fn publish(&self, event: &Value) {
        Hub::publish(self, event);
    }

    fn listeners(&self) -> usize {
        self.all().len()
    }
}

/// One server-sent event: `event: <type>` and the event as its data, ended by a blank line.
fn frame_of(event: &Value) -> String {
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("message");
    format!("event: {kind}\ndata: {event}\n\n")
}

/// Hold `request` open as an event stream until the screen goes away.
pub fn stream(shared: &Shared, request: Request) {
    let (id, rx) = shared.events.listen();
    serve_stream(request, &rx);
    shared.events.unlisten(id);
}

fn serve_stream(request: Request, rx: &Receiver<String>) {
    let mut out = request.into_writer();
    let head = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n",
        nightshift_application::app::contract::status("ok")
    );
    if out
        .write_all(head.as_bytes())
        .and_then(|()| out.flush())
        .is_err()
    {
        return;
    }
    loop {
        let frame = match rx.recv_timeout(KEEPALIVE) {
            Ok(frame) => frame,
            Err(RecvTimeoutError::Timeout) => ": keepalive\n\n".to_owned(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if out
            .write_all(frame.as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            return;
        }
    }
}

/// Read the schedules again and tell the screens they changed.
pub fn schedules_changed(shared: &Shared) {
    shared
        .events
        .publish(&json!({ "type": value("EVENT_TYPES", "schedulesChanged"), "at": nightshift_application::system::clock::utc_millis() }));
}

fn reload_schedules(shared: &Shared) {
    shared.scheduler.reload();
    schedules_changed(shared);
}

/// Tell the screens when a character, a choice of one or a skill library changed: the app keeps
/// them in its own store, which `ns character` writes too.
fn look_at_characters(shared: &Shared) {
    match shared.characters.look_again() {
        Ok(true) => shared
            .events
            .publish(&json!({ "type": value("EVENT_TYPES", "charactersChanged"), "at": nightshift_application::system::clock::utc_millis() })),
        Ok(false) => {}
        Err(e) => eprintln!("ns ui: reading the characters again failed: {e:?}"),
    }
}

/// The folder schedules are kept in, inside a project's records and in the person's own folder.
fn schedules_folder() -> Option<String> {
    nightshift_application::project::tables::layout_table()
        .ok()?
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "schedules")
        .map(str::to_owned)
}

/// The person's own schedules folder, which no project's records hold.
fn person_schedules() -> Option<PathBuf> {
    let name = schedules_folder()?;
    nightshift_application::project::paths::user_folder().map(|f| f.join(name))
}

/// What the open screens have been sent.
#[derive(Default)]
struct Sent {
    /// The moments of each shift, by `<project>/<shift>`.
    moments: BTreeMap<String, BTreeSet<String>>,
    /// The records folder each project's shifts were read from, by the project's id.
    from: BTreeMap<String, PathBuf>,
}

/// Remember every shift's moments as they stand, so opening the app does not replay a finished
/// night; the timeline route is that history.
fn remember_shifts(project_id: &str, project: &Path, sent: &mut Sent) {
    let all = match shifts::recorded(project) {
        Ok(all) => all,
        Err(e) => {
            eprintln!(
                "ns ui: reading the shifts of {} for the live timeline failed: {e:?}",
                project.display()
            );
            return;
        }
    };
    // A filed shift goes on no more: its moments are read when something of it changes.
    let live =
        |shift: &&shifts::Shift| shift.role == shifts::Role::Shift && shift.archive.is_none();
    for shift in all.iter().filter(live) {
        match timeline::of(project, &shift.id) {
            Ok((id, moments)) => {
                sent.moments.insert(
                    format!("{project_id}/{id}"),
                    moments.into_iter().map(|m| m.id).collect(),
                );
            }
            Err(e) => eprintln!("ns ui: reading the timeline of {} failed: {e:?}", shift.id),
        }
    }
}

/// Send each moment the changed `paths` added to a shift's timeline.
fn send_new_moments(
    shared: &Shared,
    project_id: &str,
    project: &Path,
    paths: &[String],
    sent: &mut Sent,
) {
    let touched = match timeline::shifts_touched(project, paths) {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "ns ui: finding the shifts a change touched in {} failed: {e:?}",
                project.display()
            );
            return;
        }
    };
    if touched.is_empty() {
        return;
    }
    // One that is filed was not read when the app opened, so what it did is no news.
    let filed: BTreeSet<String> = shifts::recorded(project)
        .inspect_err(|e| eprintln!("ns ui: reading the shifts of {project_id} failed: {e:?}"))
        .unwrap_or_default()
        .into_iter()
        .filter(|shift| shift.archive.is_some())
        .map(|shift| shift.id)
        .collect();
    for shift_id in touched {
        let (id, moments) = match timeline::of(project, &shift_id) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("ns ui: reading the timeline of {shift_id} failed: {e:?}");
                continue;
            }
        };
        let key = format!("{project_id}/{id}");
        let before = sent.moments.remove(&key);
        let is_history = before.is_none() && filed.contains(&id);
        let before = before.unwrap_or_default();
        for m in moments
            .iter()
            .filter(|m| !is_history && !before.contains(&m.id))
        {
            shared.events.publish(&json!({
                "type": value("EVENT_TYPES", "timeline"),
                "projectId": project_id,
                "shiftId": id,
                "event": crate::routes::timeline::moment_json(m),
                "at": nightshift_application::system::clock::utc_millis(),
            }));
        }
        sent.moments
            .insert(key, moments.into_iter().map(|m| m.id).collect());
    }
}

/// What the watcher knows between two batches of changes.
struct Watched {
    /// Every listed project as it was last read.
    listed: Vec<projects::Summary>,
    /// Those that are set up, with their records folder as the system spells it, which is how
    /// notifications name it.
    ready: Vec<(projects::Summary, PathBuf)>,
    /// The record folders of each of those, by its records folder.
    records: BTreeMap<PathBuf, Listed>,
    /// The folders last left out of the watch.
    left_out: BTreeSet<PathBuf>,
    list_folder: Option<PathBuf>,
    person: Option<PathBuf>,
    /// The folder of the app's store.
    app: Option<PathBuf>,
}

/// The record folders of one ready project as they were last listed.
struct Listed {
    /// The project's own folder.
    project: PathBuf,
    /// The folder its filed shifts live in.
    archive: PathBuf,
    /// Those outside the archive.
    live: BTreeSet<PathBuf>,
    /// The archive and those of the shifts filed in it.
    filed: BTreeSet<PathBuf>,
    /// The folders in its records that hold none.
    left_out: BTreeSet<PathBuf>,
}

impl Listed {
    /// The record folders of `project`, kept in `state`, as they are now. The filed shifts are many,
    /// so they stay as `was` has them unless one of `moved` is among them or above them, or they are
    /// filed in another folder now.
    fn read(project: &Path, state: &Path, was: Option<Self>, moved: &[&PathBuf]) -> Self {
        let folders = RecordFolders::of(state, Some(project));
        let archive = folders.archive();
        let moves_filed =
            |path: &&PathBuf| path.starts_with(&archive) || archive.starts_with(path.as_path());
        let filed = match was {
            Some(was) if was.archive == archive && !moved.iter().any(moves_filed) => was.filed,
            _ => folders.filed(),
        };
        Self {
            project: project.to_path_buf(),
            live: folders.live(),
            filed,
            left_out: beside_records(state, project),
            archive,
        }
    }
}

/// Lists again the record folders of each ready project that one of `moved` is in, and those of a
/// project that is new among the ready ones; the others stay as they were last listed.
fn list_again(w: &mut Watched, moved: &[PathBuf]) {
    let mut before = std::mem::take(&mut w.records);
    for (p, state) in &w.ready {
        // Two folders on the list can keep their records in one place.
        if w.records.contains_key(state) {
            continue;
        }
        let project = Path::new(&p.path);
        let was = before
            .remove(state)
            .filter(|was| was.project.as_path() == project);
        let here: Vec<&PathBuf> = moved
            .iter()
            .filter(|path| path.starts_with(state))
            .collect();
        let listed = match was {
            Some(was) if here.is_empty() => was,
            was => Listed::read(project, state, was, &here),
        };
        w.records.insert(state.clone(), listed);
    }
}

fn real(path: &Path) -> PathBuf {
    nightshift_application::system::fs::resolved_or_same(path)
}

/// The project list as it stands, and whether it changed.
fn read_projects(w: &mut Watched) -> bool {
    let all = match projects::list() {
        Ok((_, all)) => all,
        Err(e) => {
            eprintln!("ns ui: reading the project list failed: {e}");
            return false;
        }
    };
    let changed = all != w.listed;
    w.ready = all
        .iter()
        .filter(|p| p.state == projects::State::Ready)
        .map(|p| (p.clone(), real(&records_folder(Path::new(&p.path)))))
        .collect();
    w.listed = all;
    changed
}

/// Whether the folder of a listed project, or of its records, went or came back since the projects were
/// last read. The system does not tell that of every folder: one can go with a folder above it or with
/// its drive, and a folder that is not there is not watched.
fn one_moved(w: &Watched) -> bool {
    w.listed.iter().any(|p| !projects::stands(p))
}

/// Whether a listed project waits for its records folder or for its link to be accepted.
fn one_waits(w: &Watched) -> bool {
    w.listed.iter().any(|p| p.records.trouble.is_some())
}

/// `folder`, or the nearest one above it that is there. None for one that holds the person's whole
/// home, where far more changes than the folder waited for.
fn nearest(folder: &Path) -> Option<PathBuf> {
    let there = real(folder.ancestors().find(|f| f.holds_folder())?);
    let holds_home = nightshift_application::project::paths::home()
        .is_some_and(|home| real(&home).starts_with(&there));
    (!holds_home).then_some(there)
}

/// Where a project that waits is put right: its own folder, which holds its link, the places its
/// records folder comes to and leaves, and the person's room, which keeps the links they accepted.
fn waited_for(p: &projects::Summary) -> Vec<PathBuf> {
    let Some(trouble) = &p.records.trouble else {
        return Vec::new();
    };
    let project = Path::new(&p.path);
    let left = trouble
        .left
        .as_deref()
        .and_then(|left| Path::new(left).parent());
    let room = nightshift_application::planning::room::folder(project);
    [
        Some(project),
        Some(Path::new(&p.records.folder)),
        left,
        room.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter_map(nearest)
    .collect()
}

/// Every folder the watcher watches: the project list's, the app's store's, each project's record
/// folders or the places it waits for, and the person's schedules and their starts.
fn folders(w: &Watched) -> BTreeSet<PathBuf> {
    let mut all: BTreeSet<PathBuf> = w
        .records
        .values()
        .flat_map(|listed| listed.live.iter().chain(&listed.filed).cloned())
        .chain(w.listed.iter().flat_map(waited_for))
        .collect();
    all.extend(w.list_folder.clone());
    all.extend(w.app.clone());
    if let Some(person) = &w.person {
        all.insert(person.clone());
        all.extend(
            record_folders(person, None)
                .into_iter()
                .filter(|f| f.starts_with(person)),
        );
    }
    all
}

/// The folders in the projects' records that hold none.
fn left_out(w: &Watched) -> BTreeSet<PathBuf> {
    w.records
        .values()
        .flat_map(|listed| listed.left_out.iter().cloned())
        .collect()
}

/// Those of `folders` whose folder above is not among them.
fn tops(folders: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let is_top = |folder: &&PathBuf| !folder.parent().is_some_and(|above| folders.contains(above));
    folders.iter().filter(is_top).cloned().collect()
}

/// Watches every folder of `list`, of which `watching` are watched already, and returns them. Only
/// the record folders of the projects `moved` is in are listed again. A folder made inside a new one
/// before that one was watched is told by nobody, so the projects that gained one are listed again
/// until nothing more has come.
fn watch(
    watcher: &mut nightshift_application::system::record_watch::Watcher,
    list: &mut Watched,
    mut watching: BTreeSet<PathBuf>,
    moved: &[PathBuf],
) -> BTreeSet<PathBuf> {
    list_again(list, moved);
    loop {
        let now = folders(list);
        let out = left_out(list);
        if now == watching && out == list.left_out {
            return watching;
        }
        watcher.set(&now, &out);
        list.left_out = out;
        // What changed in a folder before it was watched, nobody told; one no longer watched is
        // told of no more.
        let differ = now.symmetric_difference(&watching).cloned().collect();
        tell_readers(list, &tops(&differ));
        let new: Vec<PathBuf> = now.difference(&watching).cloned().collect();
        watching = now;
        if new.is_empty() {
            return watching;
        }
        list_again(list, &new);
    }
}

/// Every change of the next batch window once one came, or none when none came `within` that time;
/// `None` once the notifications ended. Each is handed to `heard` as it comes.
fn batch(
    rx: &Receiver<PathBuf>,
    within: Duration,
    heard: impl Fn(&Path),
) -> Option<BTreeSet<PathBuf>> {
    let first = match rx.recv_timeout(within) {
        Ok(first) => first,
        Err(RecvTimeoutError::Timeout) => return Some(BTreeSet::new()),
        Err(RecvTimeoutError::Disconnected) => return None,
    };
    heard(&first);
    let mut paths = BTreeSet::from([first]);
    let until = nightshift_application::system::clock::instant() + CHANGE_BATCH;
    while let Some(left) =
        until.checked_duration_since(nightshift_application::system::clock::instant())
    {
        match rx.recv_timeout(left) {
            Ok(p) => {
                heard(&p);
                paths.insert(p);
            }
            Err(_) => break,
        }
    }
    Some(paths)
}

/// The folders of the shifts at work in every ready project, as the system spells them.
fn at_work(list: &Watched) -> BTreeSet<PathBuf> {
    list.ready
        .iter()
        .flat_map(|(p, _)| {
            shifts::folders_at_work(Path::new(&p.path)).unwrap_or_else(|e| {
                eprintln!(
                    "ns ui: the shifts at work in {} were not found: {e:?}",
                    p.path
                );
                Vec::new()
            })
        })
        .map(|folder| real(&folder))
        .collect()
}

/// Whether a change at `rel`, inside the records folder, changes nothing a screen shows.
fn is_silent(rel: &str) -> bool {
    timeline::is_silent(rel).unwrap_or_else(|e| {
        eprintln!("ns ui: whether {rel} is shown could not be told: {e:?}");
        false
    })
}

/// Whether a change at `rel`, inside the records folder, is only a shift going on with its work.
fn is_progress(rel: &str) -> bool {
    timeline::is_progress(rel).unwrap_or_else(|e| {
        eprintln!("ns ui: whether {rel} is a shift at work could not be told: {e:?}");
        false
    })
}

/// Tell the screens that `paths` in the records of a project changed.
fn records_changed(shared: &Shared, project_id: &str, paths: &[String]) {
    let progress = paths.iter().all(|path| is_progress(path));
    shared.events.publish(&json!({ "type": value("EVENT_TYPES", "recordsChanged"), "projectId": project_id, "paths": paths, "progress": progress, "at": nightshift_application::system::clock::utc_millis() }));
}

/// Tell the screens to read all the records of the project `p` again.
fn all_records_changed(shared: &Shared, p: &projects::Summary) {
    records_changed(shared, &p.id, std::slice::from_ref(&p.records.name));
}

/// The changes a batch brings to one project: its `records-changed` event, its timeline's new
/// moments, and its schedules when they changed.
fn project_changes(
    shared: &Shared,
    p: &projects::Summary,
    state: &Path,
    real_paths: &[PathBuf],
    watching: &BTreeSet<PathBuf>,
    schedules: Option<&str>,
    sent: &mut Sent,
) {
    let mut changed: Vec<String> = real_paths
        .iter()
        .filter(|path| {
            watching.contains(*path) || path.parent().is_some_and(|d| watching.contains(d))
        })
        .filter_map(|path| path.strip_prefix(state).ok())
        .map(nightshift_application::project::paths::shown)
        .filter(|rel| !is_silent(rel))
        .map(|rel| format!("{}/{rel}", p.records.name))
        .collect();
    changed.sort();
    changed.dedup();
    if changed.is_empty() {
        return;
    }
    records_changed(shared, &p.id, &changed);
    send_new_moments(shared, &p.id, Path::new(&p.path), &changed, sent);
    if schedules
        .map(|folder| format!("{}/{folder}", p.records.name))
        .is_some_and(|folder| changed.iter().any(|path| path.starts_with(&folder)))
    {
        reload_schedules(shared);
    }
}

/// Follow the project list and each ready project's records through the system's file
/// notifications, and send a `projects-changed`, `records-changed`, `timeline`,
/// `schedules-changed` or `characters-changed` event for each change. The folders are watched when this returns, so a
/// screen that connects afterwards hears of every change made from then on. Where the system takes
/// longer than [`WATCH_START`], the app opens without waiting, and its screens read everything again
/// once the folders are watched.
pub fn watch_projects(shared: Arc<Shared>) {
    // With no room in it, the channel takes the word only while the start still waits for it.
    let (watched, waiting) = mpsc::sync_channel(0);
    std::thread::spawn(move || {
        if let Some(following) = Following::start() {
            let missed = watched.send(()).is_err();
            told_changes::listen();
            following.follow(&shared, missed);
        }
    });
    if waiting.recv_timeout(WATCH_START) == Err(RecvTimeoutError::Timeout) {
        eprintln!("ns ui: the system is slow to watch the project folders; the screens hear of changes once it does");
    }
}

/// Tells those who keep what they read of the records which of them changed: by the path the system
/// names, and by the one the project list leads to.
fn tell_readers(list: &Watched, changed: &[PathBuf]) {
    for path in changed {
        told_changes::changed(path);
        // The person's own folders hold no records.
        let mut is_known = [&list.list_folder, &list.app, &list.person]
            .into_iter()
            .flatten()
            .any(|own| path.starts_with(own));
        for (p, state) in &list.ready {
            if let Ok(below) = path.strip_prefix(state) {
                told_changes::changed(&records_folder(Path::new(&p.path)).join(below));
                is_known = true;
            }
        }
        if !is_known {
            told_changes::all_changed();
        }
    }
}

/// A changed path with its folder's links resolved, as the watched folders are.
fn real_path(path: &Path) -> PathBuf {
    real(path.parent().unwrap_or(path)).join(path.file_name().unwrap_or_default())
}

/// The watch on the project list and each ready project's records.
struct Following {
    watcher: nightshift_application::system::record_watch::Watcher,
    changes: Receiver<PathBuf>,
    list_file: Option<PathBuf>,
    list: Watched,
    folders: BTreeSet<PathBuf>,
}

impl Following {
    /// Reads the project list and watches its folders; `None`, said on the way, when the system's
    /// notifications cannot be opened.
    fn start() -> Option<Self> {
        let (tx, changes) = mpsc::channel::<PathBuf>();
        let mut watcher = match nightshift_application::system::record_watch::Watcher::new(tx) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("ns ui: {e}; the screens will not hear of changes until they reload");
                return None;
            }
        };
        let list_file = nightshift_application::project::projects::list_file();
        let list_folder = list_file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        if let Some(folder) = &list_folder {
            // The project list's folder exists before anything watches it, so a first project shows at once.
            if let Err(e) = nightshift_application::system::fs::create_dir_all(folder) {
                eprintln!("ns ui: creating {} failed: {e}", folder.display());
            }
        }
        let person = person_schedules().map(|p| real(&p));
        let mut list = Watched {
            listed: Vec::new(),
            ready: Vec::new(),
            records: BTreeMap::new(),
            left_out: BTreeSet::new(),
            list_folder: list_folder.as_deref().map(real),
            person,
            app: settings::folder().ok().map(|f| real(&f)),
        };
        read_projects(&mut list);
        let folders = watch(&mut watcher, &mut list, BTreeSet::new(), &[]);
        Some(Self {
            watcher,
            changes,
            list_file,
            list,
            folders,
        })
    }

    /// Whether a change is to the project list, or to a records folder that went or that a project
    /// waits for, so the projects are to be read again.
    fn moves_projects(list: &Watched, list_file: Option<&Path>, changed: &[PathBuf]) -> bool {
        let is_list = |p: &PathBuf| {
            list_file.is_some_and(|f| {
                p.file_name() == f.file_name() && p.parent() == list.list_folder.as_deref()
            })
        };
        changed.iter().any(is_list)
            || one_waits(list)
            || list.ready.iter().any(|(_, state)| changed.contains(state))
    }

    /// Whether the change at `path` may add or take away a folder to watch: it is to a folder, to the
    /// project list, or to a file beside a project's record folders, where its settings name its
    /// archive. A change inside a file does not, and a shift at work brings several of those a second.
    fn moves_folders(list: &Watched, watching: &BTreeSet<PathBuf>, path: &Path) -> bool {
        let is_beside = path.parent().is_some_and(|folder| {
            list.list_folder.as_deref() == Some(folder)
                || list.ready.iter().any(|(_, state)| state == folder)
        });
        watching.contains(path) || is_beside || path.holds_folder()
    }

    /// Reads again what a change to the person's own files brings: their schedules, and their
    /// characters.
    fn reload_own(shared: &Shared, list: &Watched, changed: &[PathBuf]) {
        let schedules = list.person.as_ref();
        if schedules.is_some_and(|person| changed.iter().any(|p| p.starts_with(person))) {
            reload_schedules(shared);
        }
        if list.app.is_some() && changed.iter().any(|p| p.parent() == list.app.as_deref()) {
            look_at_characters(shared);
        }
    }

    /// What the screens know as the following begins. With `missed`, one may have read the records
    /// before their folders were watched, and reads everything again.
    fn begun(shared: &Shared, list: &Watched, missed: bool) -> Sent {
        let mut sent = Sent::default();
        for (p, state) in &list.ready {
            remember_project(p, state, &mut sent);
        }
        if missed {
            projects_changed(shared, list, &mut sent);
            for (p, _) in &list.ready {
                all_records_changed(shared, p);
            }
        }
        sent
    }

    /// What the app's own look at the folders finds changed, and whether a project's folder went away
    /// or came back.
    fn looked(shared: &Shared, own: &mut OwnLook, list: &mut Watched) -> (Vec<PathBuf>, bool) {
        let mut has_moved = false;
        let found = own.changed(shared.events.is_heard(), || {
            has_moved = one_moved(list) && read_projects(list);
            at_work(list)
        });
        (found, has_moved)
    }

    /// Whether what `changed` makes the list of projects another one, which `list` then holds.
    fn brings_projects(list: &mut Watched, list_file: Option<&Path>, changed: &[PathBuf]) -> bool {
        Self::moves_projects(list, list_file, changed) && read_projects(list)
    }

    /// Sends what each change brings until the notifications end; `missed` as [`Self::begun`] takes it.
    fn follow(self, shared: &Shared, missed: bool) {
        let Self {
            mut watcher,
            changes,
            list_file,
            mut list,
            folders: mut watching,
        } = self;
        let schedules = schedules_folder();
        let mut sent = Self::begun(shared, &list, missed);
        let mut own = OwnLook::new();
        while let Some(paths) = batch(&changes, own.wait(), |path| {
            tell_readers(&list, &[real_path(path)]);
        }) {
            let mut changed: Vec<PathBuf> = paths.iter().map(|path| real_path(path)).collect();
            own.told(&changed);
            let (found, has_moved) = Self::looked(shared, &mut own, &mut list);
            tell_readers(&list, &found);
            changed.extend(found);
            if changed.is_empty() && !has_moved {
                continue;
            }
            let are_other_projects =
                has_moved || Self::brings_projects(&mut list, list_file.as_deref(), &changed);
            if are_other_projects {
                projects_changed(shared, &list, &mut sent);
            }
            Self::reload_own(shared, &list, &changed);
            let schedules = schedules.as_deref();
            for (p, state) in &list.ready {
                project_changes(shared, p, state, &changed, &watching, schedules, &mut sent);
            }
            let moved: Vec<PathBuf> = changed
                .into_iter()
                .filter(|path| Self::moves_folders(&list, &watching, path))
                .collect();
            if are_other_projects || one_waits(&list) || !moved.is_empty() {
                watching = watch(&mut watcher, &mut list, watching, &moved);
            }
            // What a project waits for may have come just before its place was watched.
            if one_waits(&list) && read_projects(&mut list) {
                projects_changed(shared, &list, &mut sent);
                watching = watch(&mut watcher, &mut list, watching, &[]);
            }
        }
    }
}

/// Remembers the shifts of the project `p`, kept in `state`, unless they were remembered from there
/// already; whether they are remembered anew.
fn remember_project(p: &projects::Summary, state: &Path, sent: &mut Sent) -> bool {
    let before = sent.from.insert(p.id.clone(), state.to_path_buf());
    if before.as_deref() == Some(state) {
        return false;
    }
    remember_shifts(&p.id, Path::new(&p.path), sent);
    true
}

/// Forgets the projects that are not among the ready ones any more, each by its id with the records
/// folder it had.
fn forget_gone(w: &Watched, sent: &mut Sent) -> Vec<(String, PathBuf)> {
    let (ready, gone) = std::mem::take(&mut sent.from)
        .into_iter()
        .partition(|(id, _)| w.ready.iter().any(|(p, _)| p.id == *id));
    sent.from = ready;
    gone.into_iter().collect()
}

/// Tells the screens the project list changed, once each conversation goes by its project's id of
/// now, reloads the schedules, and remembers the shifts of each project that became ready or keeps its
/// records in another folder now. The open pages of those, and of each project that is ready no more,
/// read everything again.
fn projects_changed(shared: &Shared, w: &Watched, sent: &mut Sent) {
    // What was read of a project before its folder went says nothing of the one that came back.
    told_changes::all_changed();
    if let Err(e) = shared.chat.follow_projects() {
        eprintln!("ns ui: following the projects of the conversations failed: {e:?}");
    }
    shared
        .events
        .publish(&json!({ "type": value("EVENT_TYPES", "projectsChanged"), "at": nightshift_application::system::clock::utc_millis() }));
    reload_schedules(shared);
    for (id, state) in forget_gone(w, sent) {
        let records = nightshift_application::project::paths::shown(&state);
        records_changed(shared, &id, &[records]);
    }
    for (p, state) in &w.ready {
        if remember_project(p, state, sent) {
            all_records_changed(shared, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use nightshift_application::app::projects;
    use serde_json::json;

    use super::{Following, Watched};

    /// A ready project whose own folder and records folder are both `root`.
    fn project_at(root: &Path) -> projects::Summary {
        projects::Summary {
            id: "harborlight".to_owned(),
            other_ids: Vec::new(),
            name: "harborlight".to_owned(),
            path: root.to_string_lossy().into_owned(),
            records: projects::Records {
                folder: root.to_string_lossy().into_owned(),
                name: ".nightshift".to_owned(),
                chosen_by: nightshift_application::project::workspace::ChosenBy::Default,
                other: None,
                before: Vec::new(),
                trouble: None,
            },
            state: projects::State::Ready,
        }
    }

    fn watched(ready: Vec<(projects::Summary, PathBuf)>) -> Watched {
        Watched {
            listed: Vec::new(),
            ready,
            records: BTreeMap::new(),
            left_out: BTreeSet::new(),
            list_folder: None,
            person: None,
            app: None,
        }
    }

    /// A folder missed here is never watched, so a screen would not hear of the records inside it.
    #[test]
    fn a_folder_that_comes_or_goes_moves_the_watch_and_a_written_record_does_not() {
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-events-{}", std::process::id()));
        let of = |place: &str| root.join(place);
        let shift = of("shifts/night");
        std::fs::create_dir_all(&shift).expect("the shift's folder is made");
        let list = watched(vec![(project_at(&root), root.clone())]);
        let watching = BTreeSet::from([root.clone(), of("shifts"), shift.clone()]);
        let moves = |place: &str| Following::moves_folders(&list, &watching, &of(place));

        assert!(!moves("shifts/night/contract.md"));
        assert!(moves("rules.json"), "it may name another archive");
        std::fs::create_dir(of("shifts/dawn")).expect("another shift's folder is made");
        assert!(moves("shifts/dawn"));
        std::fs::remove_dir(&shift).expect("the shift's folder goes");
        assert!(moves("shifts/night"));
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }

    /// A folder that is not listed again when it came is never watched. One project's change has no
    /// other project looked through, nor its own filed shifts, which are many.
    #[test]
    fn only_what_a_change_is_in_is_listed_again() {
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-events-listed-{}", std::process::id()));
        let made = |place: &str| {
            std::fs::create_dir_all(root.join(place)).expect("the folder is made");
            super::real(&root.join(place))
        };
        let [harbor, quay] = ["harbor", "quay"].map(|project| {
            let state = made(&format!("{project}/.nightshift"));
            std::fs::write(state.join("state-version"), "5\n").expect("its layout is written");
            made(&format!("{project}/.nightshift/shifts/night"));
            made(&format!("{project}/.nightshift/archive/old/receipts"));
            state
        });
        let ready = [&harbor, &quay].map(|state| {
            let project = state.parent().expect("the project's folder");
            (project_at(project), state.clone())
        });
        let mut list = watched(ready.into());
        let watches = |list: &Watched, folder: &Path| super::folders(list).contains(folder);
        let old = |state: &Path| state.join("archive").join("old").join("receipts");

        super::list_again(&mut list, &[]);
        for state in [&harbor, &quay] {
            assert!(watches(&list, &state.join("shifts").join("night")));
            assert!(watches(&list, &old(state)));
        }
        let dawn = made("harbor/.nightshift/shifts/dawn/items");
        let filed = made("harbor/.nightshift/archive/last/receipts");
        let dusk = made("quay/.nightshift/shifts/dusk");
        super::list_again(&mut list, &[harbor.join("shifts").join("dawn")]);
        assert!(watches(&list, &dawn), "the change is in its project");
        assert!(!watches(&list, &filed), "nothing told of the filed shifts");
        assert!(!watches(&list, &dusk), "nothing told of the other project");
        assert!(watches(&list, &old(&quay)));

        super::list_again(&mut list, &[harbor.join("archive").join("last")]);
        assert!(watches(&list, &filed));
        std::fs::remove_dir_all(harbor.join("archive")).expect("the archive goes");
        super::list_again(&mut list, &[harbor.join("archive")]);
        assert!(!watches(&list, &filed), "it went with the archive");
        assert!(watches(&list, &dawn));
        super::list_again(&mut list, std::slice::from_ref(&quay));
        assert!(watches(&list, &dusk), "all of it when its folder changed");
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }

    /// The system does not tell that a whole project went, nor that it came back.
    #[test]
    fn a_project_whose_folder_goes_or_comes_back_is_found_moved() {
        nightshift_application::connect(nightshift_infra::adapters());
        let root = std::env::temp_dir().join(format!("ns-events-moved-{}", std::process::id()));
        let (here, away) = (root.join("harbor"), root.join("away"));
        std::fs::create_dir_all(here.join(".nightshift")).expect("the project is made");
        std::fs::write(here.join(".nightshift").join("state-version"), "5\n")
            .expect("its layout is written");
        let mut project = project_at(&here);
        project.records.folder = here.join(".nightshift").to_string_lossy().into_owned();
        let mut list = watched(Vec::new());
        list.listed = vec![project];

        assert!(!super::one_moved(&list));
        std::fs::rename(&here, &away).expect("the project goes");
        assert!(super::one_moved(&list));
        list.listed[0].state = projects::State::Missing;
        assert!(!super::one_moved(&list), "it is known to be away");
        std::fs::rename(&away, &here).expect("the project comes back");
        assert!(super::one_moved(&list));
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }

    /// Its pages are told once that it went, and its shifts are remembered anew when it is back.
    #[test]
    fn a_project_that_is_ready_no_more_is_forgotten_with_its_folder() {
        let [harbor, quay] = ["/work/harbor", "/work/quay"].map(PathBuf::from);
        let mut sent = super::Sent::default();
        sent.from.insert("harborlight".to_owned(), harbor.clone());
        sent.from.insert("quay".to_owned(), quay.clone());
        let list = watched(vec![(project_at(&harbor), harbor)]);
        assert_eq!(
            super::forget_gone(&list, &mut sent),
            [("quay".to_owned(), quay)]
        );
        assert_eq!(super::forget_gone(&list, &mut sent), []);
        assert!(sent.from.contains_key("harborlight"));
    }

    /// A browser hands a named event only to listeners for that name, and the app listens by type.
    #[test]
    fn each_event_is_named_by_its_type() {
        let frame = super::frame_of(&json!({ "type": "chat", "sessionId": "s1" }));
        let mut lines = frame.lines();
        assert_eq!(lines.next(), Some("event: chat"));
        let data = lines
            .next()
            .and_then(|l| l.strip_prefix("data: "))
            .expect("a data line");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(data).expect("json")["sessionId"],
            "s1"
        );
        assert!(frame.ends_with("\n\n"));
    }
}
