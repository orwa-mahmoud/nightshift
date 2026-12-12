//! The events stream the open screens listen on: a server-sent event for each change. The
//! person's project records are watched by looking at them a few times a second, so the stream
//! needs no notification service from the system.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};
use tiny_http::Request;

use crate::Shared;
use nightshift_application::app::contract::value;
use nightshift_application::app::{projects, runs, timeline};

/// How often the records are looked at.
const LOOK_EVERY: Duration = Duration::from_millis(150);
/// How long a quiet stream waits before it sends a comment, so a proxy or a sleeping laptop finds a
/// dead connection.
const KEEPALIVE: Duration = Duration::from_secs(15);
/// The record folders a project's screens follow; anything else under `.nightshift/` is filed
/// history or a worktree.
const SKIPPED: [&str; 3] = ["archive", "worktrees", ".git"];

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

    /// Send `event` to every open stream; a stream that has closed is dropped.
    pub fn publish(&self, event: &Value) {
        let text = event.to_string();
        self.all().retain(|(_, tx)| tx.send(text.clone()).is_ok());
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
            Ok(text) => format!("data: {text}\n\n"),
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

/// Every record file of a project and when it last changed.
fn snapshot(state: &Path) -> BTreeMap<PathBuf, SystemTime> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<PathBuf, SystemTime>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            let name = e.file_name();
            if dir == root && SKIPPED.iter().any(|s| name == *s) {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&path, root, out),
                Ok(t) if t.is_file() => {
                    if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                        out.insert(path, m);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(state, state, &mut out);
    out
}

/// The files that changed, appeared or went between two looks, relative to the project.
fn changed(
    before: &BTreeMap<PathBuf, SystemTime>,
    after: &BTreeMap<PathBuf, SystemTime>,
    project: &Path,
) -> Vec<String> {
    let mut out: Vec<String> = after
        .iter()
        .filter(|(p, t)| before.get(*p) != Some(t))
        .map(|(p, _)| p)
        .chain(before.keys().filter(|p| !after.contains_key(*p)))
        .filter_map(|p| p.strip_prefix(project).ok())
        .map(|p| p.display().to_string().replace('\\', "/"))
        .collect();
    out.sort();
    out.dedup();
    out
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

/// The person's own schedules folder, which no project's records hold.
fn person_schedules() -> Option<PathBuf> {
    let table = nightshift_infra::layout_table().ok()?;
    let name = table
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "schedules")?
        .to_owned();
    nightshift_infra::paths::user_folder().map(|f| f.join(name))
}

/// The moments already sent for each shift, by `<project>/<run>`.
type Sent = BTreeMap<String, BTreeSet<String>>;

/// Remember every shift's moments as they stand, so opening the app does not replay a finished
/// night; the timeline route is that history.
fn remember_shifts(project_id: &str, project: &Path, sent: &mut Sent) {
    let all = match runs::all(project) {
        Ok(all) => all,
        Err(e) => {
            eprintln!(
                "ns ui: reading the runs of {} for the live timeline failed: {e:?}",
                project.display()
            );
            return;
        }
    };
    for run in all.iter().filter(|r| r.role == runs::Role::Shift) {
        match timeline::of(project, &run.id) {
            Ok((id, moments)) => {
                sent.insert(
                    format!("{project_id}/{id}"),
                    moments.into_iter().map(|m| m.id).collect(),
                );
            }
            Err(e) => eprintln!("ns ui: reading the timeline of {} failed: {e:?}", run.id),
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
    for run_id in touched {
        let (id, moments) = match timeline::of(project, &run_id) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("ns ui: reading the timeline of {run_id} failed: {e:?}");
                continue;
            }
        };
        let key = format!("{project_id}/{id}");
        let before = sent.remove(&key).unwrap_or_default();
        for m in moments.iter().filter(|m| !before.contains(&m.id)) {
            shared.events.publish(&json!({
                "type": value("EVENT_TYPES", "timeline"),
                "projectId": project_id,
                "runId": id,
                "event": crate::routes::timeline::moment_json(m),
                "at": now(),
            }));
        }
        sent.insert(key, moments.into_iter().map(|m| m.id).collect());
    }
}

/// Look at the project list and each ready project's records a few times a second, and send a
/// `projects-changed`, `records-changed` or `timeline` event for each change.
pub fn watch_projects(shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut list_seen: Option<String> = None;
        let mut list_failure: Option<String> = None;
        let mut seen: BTreeMap<String, BTreeMap<PathBuf, SystemTime>> = BTreeMap::new();
        let mut sent = Sent::new();
        let person = person_schedules();
        let mut person_seen = person.as_deref().map(snapshot);
        let schedules_prefix = nightshift_infra::layout_table()
            .ok()
            .and_then(|t| {
                t.path_at(nightshift_domain::layout::LAYOUT_VERSION, "schedules")
                    .map(str::to_owned)
            })
            .map(|folder| format!("{}/{folder}", nightshift_domain::layout::STATE_FOLDER));
        if schedules_prefix.is_none() {
            eprintln!("ns ui: the layout names no schedules folder, so a project's schedule changes are seen only on a reload");
        }
        loop {
            if let Some(folder) = person.as_deref() {
                let now_seen = snapshot(folder);
                if person_seen.as_ref() != Some(&now_seen) {
                    person_seen = Some(now_seen);
                    reload_schedules(&shared);
                }
            }
            let all = match projects::list() {
                Ok((_, all)) => {
                    list_failure = None;
                    all
                }
                Err(e) => {
                    if list_failure.as_deref() != Some(e.as_str()) {
                        eprintln!("ns ui: reading the project list failed: {e}");
                        list_failure = Some(e);
                    }
                    std::thread::sleep(LOOK_EVERY);
                    continue;
                }
            };
            let fingerprint = all
                .iter()
                .map(|p| format!("{}={}", p.path, p.state.word()))
                .collect::<Vec<_>>()
                .join("\n");
            if list_seen.as_ref().is_some_and(|s| *s != fingerprint) {
                shared.events.publish(
                    &json!({ "type": value("EVENT_TYPES", "projectsChanged"), "at": now() }),
                );
                reload_schedules(&shared);
            }
            list_seen = Some(fingerprint);
            for p in all.iter().filter(|p| p.state == projects::State::Ready) {
                let project = Path::new(&p.path);
                let now_seen = snapshot(&project.join(nightshift_domain::layout::STATE_FOLDER));
                match seen.get(&p.id) {
                    Some(before) => {
                        let paths = changed(before, &now_seen, project);
                        if !paths.is_empty() {
                            shared.events.publish(&json!({ "type": value("EVENT_TYPES", "recordsChanged"), "projectId": p.id, "paths": paths, "at": now() }));
                            send_new_moments(&shared, &p.id, project, &paths, &mut sent);
                            if schedules_prefix.as_ref().is_some_and(|pre| {
                                paths.iter().any(|path| path.starts_with(pre.as_str()))
                            }) {
                                reload_schedules(&shared);
                            }
                        }
                    }
                    None => remember_shifts(&p.id, project, &mut sent),
                }
                seen.insert(p.id.clone(), now_seen);
            }
            std::thread::sleep(LOOK_EVERY);
        }
    });
}
