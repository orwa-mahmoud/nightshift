//! The events stream the open screens listen on: a server-sent event for each change. The
//! person's project records are watched by looking at them a few times a second, so the stream
//! needs no notification service from the system.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tiny_http::Request;

use crate::Shared;
use nightshift_application::app::contract::value;
use nightshift_application::app::{projects, settings, shifts, timeline};

/// How long the watcher gathers changes before it tells the screens, so one burst is one event.
const CHANGE_BATCH: Duration = Duration::from_millis(150);
/// How long a quiet stream waits before it sends a comment, so a proxy or a sleeping laptop finds a
/// dead connection.
const KEEPALIVE: Duration = Duration::from_secs(15);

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

fn now() -> String {
    nightshift_infra::clock::utc_millis()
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
        .publish(&json!({ "type": value("EVENT_TYPES", "schedulesChanged"), "at": now() }));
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
            .publish(&json!({ "type": value("EVENT_TYPES", "charactersChanged"), "at": now() })),
        Ok(false) => {}
        Err(e) => eprintln!("ns ui: reading the characters again failed: {e:?}"),
    }
}

/// The person's own schedules folder, which no project's records hold.
fn person_schedules() -> Option<PathBuf> {
    let table = nightshift_infra::layout_table().ok()?;
    let name = table
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "schedules")?
        .to_owned();
    nightshift_infra::paths::user_folder().map(|f| f.join(name))
}

/// The moments already sent for each shift, by `<project>/<shift>`.
type Sent = BTreeMap<String, BTreeSet<String>>;

/// Remember every shift's moments as they stand, so opening the app does not replay a finished
/// night; the timeline route is that history.
fn remember_shifts(project_id: &str, project: &Path, sent: &mut Sent) {
    let all = match shifts::all(project) {
        Ok(all) => all,
        Err(e) => {
            eprintln!(
                "ns ui: reading the shifts of {} for the live timeline failed: {e:?}",
                project.display()
            );
            return;
        }
    };
    for shift in all.iter().filter(|r| r.role == shifts::Role::Shift) {
        match timeline::of(project, &shift.id) {
            Ok((id, moments)) => {
                sent.insert(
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
    for shift_id in touched {
        let (id, moments) = match timeline::of(project, &shift_id) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("ns ui: reading the timeline of {shift_id} failed: {e:?}");
                continue;
            }
        };
        let key = format!("{project_id}/{id}");
        let before = sent.remove(&key).unwrap_or_default();
        for m in moments.iter().filter(|m| !before.contains(&m.id)) {
            shared.events.publish(&json!({
                "type": value("EVENT_TYPES", "timeline"),
                "projectId": project_id,
                "shiftId": id,
                "event": crate::routes::timeline::moment_json(m),
                "at": now(),
            }));
        }
        sent.insert(key, moments.into_iter().map(|m| m.id).collect());
    }
}

/// What the watcher knows between two batches of changes.
struct Watched {
    /// The listed projects that are set up, with their folder as given and as the system spells
    /// it, which is how notifications name it.
    ready: Vec<(projects::Summary, PathBuf)>,
    fingerprint: String,
    list_folder: Option<PathBuf>,
    person: Option<PathBuf>,
    /// The folder of the app's store.
    app: Option<PathBuf>,
}

fn real(path: &Path) -> PathBuf {
    nightshift_infra::paths::resolved(path).unwrap_or_else(|_| path.to_path_buf())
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
    let fingerprint = all
        .iter()
        .map(|p| format!("{}={}", p.path, p.state.word()))
        .collect::<Vec<_>>()
        .join("\n");
    let changed = fingerprint != w.fingerprint;
    w.fingerprint = fingerprint;
    w.ready = all
        .into_iter()
        .filter(|p| p.state == projects::State::Ready)
        .map(|p| {
            let state = real(&Path::new(&p.path).join(nightshift_domain::layout::STATE_FOLDER));
            (p, state)
        })
        .collect();
    changed
}

/// Every folder the watcher watches: the project list's, the app's store's, each project's record
/// folders, and the person's schedules and their starts.
fn folders(w: &Watched) -> BTreeSet<PathBuf> {
    let mut all: BTreeSet<PathBuf> = w
        .ready
        .iter()
        .flat_map(|(_, state)| nightshift_application::app::records::record_folders(state))
        .collect();
    all.extend(w.list_folder.clone());
    all.extend(w.app.clone());
    if let Some(person) = &w.person {
        all.insert(person.clone());
        all.extend(
            nightshift_application::app::records::record_folders(person)
                .into_iter()
                .filter(|f| f.starts_with(person)),
        );
    }
    all
}

/// Wait for a change, then gather every change in the next batch window.
fn batch(rx: &Receiver<PathBuf>) -> Option<BTreeSet<PathBuf>> {
    let first = rx.recv().ok()?;
    let mut paths = BTreeSet::from([first]);
    let until = std::time::Instant::now() + CHANGE_BATCH;
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(p) => {
                paths.insert(p);
            }
            Err(_) => break,
        }
    }
    Some(paths)
}

/// Whether a change at `rel`, inside the records folder, changes nothing a screen shows.
fn is_silent(rel: &str) -> bool {
    timeline::is_silent(rel).unwrap_or_else(|e| {
        eprintln!("ns ui: whether {rel} is shown could not be told: {e:?}");
        false
    })
}

/// The changes a batch brings to one project: its `records-changed` event, its timeline's new
/// moments, and its schedules when they changed.
fn project_changes(
    shared: &Shared,
    p: &projects::Summary,
    state: &Path,
    real_paths: &[PathBuf],
    watching: &BTreeSet<PathBuf>,
    schedules_prefix: Option<&str>,
    sent: &mut Sent,
) {
    let mut changed: Vec<String> = real_paths
        .iter()
        .filter(|path| {
            watching.contains(*path) || path.parent().is_some_and(|d| watching.contains(d))
        })
        .filter_map(|path| path.strip_prefix(state).ok())
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .filter(|rel| !is_silent(rel))
        .map(|rel| format!("{}/{rel}", nightshift_domain::layout::STATE_FOLDER))
        .collect();
    changed.sort();
    changed.dedup();
    if changed.is_empty() {
        return;
    }
    shared.events.publish(&json!({ "type": value("EVENT_TYPES", "recordsChanged"), "projectId": p.id, "paths": changed, "at": now() }));
    send_new_moments(shared, &p.id, Path::new(&p.path), &changed, sent);
    if schedules_prefix
        .as_ref()
        .is_some_and(|pre| changed.iter().any(|path| path.starts_with(pre)))
    {
        reload_schedules(shared);
    }
}

/// Follow the project list and each ready project's records through the system's file
/// notifications, and send a `projects-changed`, `records-changed`, `timeline`,
/// `schedules-changed` or `characters-changed` event for each change. The folders are watched when this returns, so a
/// screen that connects afterwards hears of every change made from then on.
pub fn watch_projects(shared: Arc<Shared>) {
    if let Some(following) = Following::start() {
        std::thread::spawn(move || following.follow(&shared));
    }
}

/// The folder of the project's records that holds its schedules, from the project.
fn schedules_prefix() -> Option<String> {
    nightshift_infra::layout_table()
        .ok()
        .and_then(|t| {
            t.path_at(nightshift_domain::layout::LAYOUT_VERSION, "schedules")
                .map(str::to_owned)
        })
        .map(|folder| format!("{}/{folder}", nightshift_domain::layout::STATE_FOLDER))
}

/// The changed paths with their folders' links resolved, as the watched folders are.
fn real_paths(paths: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    paths
        .iter()
        .map(|p| real(p.parent().unwrap_or(p)).join(p.file_name().unwrap_or_default()))
        .collect()
}

/// The watch on the project list and each ready project's records.
struct Following {
    watcher: nightshift_infra::record_watch::Watcher,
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
        let mut watcher = match nightshift_infra::record_watch::Watcher::new(tx) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("ns ui: {e}; the screens will not hear of changes until they reload");
                return None;
            }
        };
        let list_file = nightshift_infra::projects::list_file();
        let list_folder = list_file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        if let Some(folder) = &list_folder {
            // The project list's folder exists before anything watches it, so a first project shows at once.
            if let Err(e) = std::fs::create_dir_all(folder) {
                eprintln!("ns ui: creating {} failed: {e}", folder.display());
            }
        }
        let person = person_schedules().map(|p| real(&p));
        let mut list = Watched {
            ready: Vec::new(),
            fingerprint: String::new(),
            list_folder: list_folder.as_deref().map(real),
            person,
            app: settings::folder().ok().map(|f| real(&f)),
        };
        read_projects(&mut list);
        let folders = folders(&list);
        watcher.set(&folders);
        Some(Self {
            watcher,
            changes,
            list_file,
            list,
            folders,
        })
    }

    /// Sends what each change brings until the notifications end.
    fn follow(self, shared: &Shared) {
        let Self {
            mut watcher,
            changes,
            list_file,
            mut list,
            folders: mut watching,
        } = self;
        let schedules_prefix = schedules_prefix();
        let mut sent = Sent::new();
        for (p, _) in &list.ready {
            remember_shifts(&p.id, Path::new(&p.path), &mut sent);
        }
        while let Some(paths) = batch(&changes) {
            let changed = real_paths(&paths);
            let list_touched = list_file.as_ref().is_some_and(|f| {
                changed.iter().any(|p| {
                    p.file_name() == f.file_name() && p.parent() == list.list_folder.as_deref()
                })
            });
            if list_touched && read_projects(&mut list) {
                projects_changed(shared, &list, &mut sent);
            }
            if list
                .person
                .as_ref()
                .is_some_and(|person| changed.iter().any(|p| p.starts_with(person)))
            {
                reload_schedules(shared);
            }
            if list.app.is_some() && changed.iter().any(|p| p.parent() == list.app.as_deref()) {
                look_at_characters(shared);
            }
            for (p, state) in &list.ready {
                project_changes(
                    shared,
                    p,
                    state,
                    &changed,
                    &watching,
                    schedules_prefix.as_deref(),
                    &mut sent,
                );
            }
            watching = folders(&list);
            watcher.set(&watching);
        }
    }
}

/// Tells the screens the project list changed, reloads the schedules, and remembers the shifts
/// of each project that is new to the list.
fn projects_changed(shared: &Shared, w: &Watched, sent: &mut Sent) {
    shared
        .events
        .publish(&json!({ "type": value("EVENT_TYPES", "projectsChanged"), "at": now() }));
    reload_schedules(shared);
    for (p, _) in &w.ready {
        if !sent.keys().any(|k| k.starts_with(&format!("{}/", p.id))) {
            remember_shifts(&p.id, Path::new(&p.path), sent);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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
