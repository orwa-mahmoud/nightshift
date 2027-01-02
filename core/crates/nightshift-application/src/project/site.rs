//! One workspace's state, resolved through the layout: the place every reader and writer asks
//! where a key lives.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    expand_injected, layout_version, selected_shift, shift_tail, shifts, Layout, LayoutTable,
    TableError, STATE_FOLDER,
};
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::{inbox, punch};

use crate::project::state_dir::StateDir;
use crate::project::workspace::{name_from, records_folder};
use crate::system::lock::PidLock;
use crate::system::process::Processes;

/// A workspace and its records folder.
#[derive(Clone)]
pub struct Site {
    workspace: PathBuf,
    state: StateDir,
    table: &'static LayoutTable,
    named_shift: Option<String>,
    /// The keys kept elsewhere than the layout says: the personal ones the person's room moves out
    /// of the shared tree, and a waiting plan's own.
    moved: Vec<(String, PathBuf)>,
    /// The member settings of the start this site is read for, empty when it names none; `None` when
    /// it is read for no start.
    start: Option<String>,
    /// The folder of the waiting plan this site reads as the shift it becomes once Start moves it;
    /// `None` when it reads no waiting plan.
    waiting: Option<PathBuf>,
    /// What says whether the processes its records name still run.
    processes: Processes,
}

impl Site {
    /// The site of `workspace`, resolving per-shift keys in `named_shift` (as `NIGHTSHIFT_SHIFT`).
    ///
    /// # Errors
    /// A row of the shipped layout table that cannot be read.
    pub fn open(workspace: &Path, named_shift: Option<String>) -> Result<Self, TableError> {
        let table = crate::project::tables::layout_table()?;
        Ok(Self {
            workspace: workspace.to_path_buf(),
            state: StateDir::new(records_folder(workspace)),
            moved: crate::planning::room::moved(workspace, table),
            table,
            named_shift,
            start: None,
            waiting: None,
            processes: Processes::default(),
        })
    }

    /// The project's default folder, no shift of it named, where it is still there while the
    /// project keeps its records in another.
    #[must_use]
    pub(crate) fn default_left(&self) -> Option<Self> {
        let root = self.workspace.join(STATE_FOLDER);
        (self.records_name() != STATE_FOLDER && root.holds_folder()).then(|| self.kept_in(root))
    }

    /// The same project with its records read from the folder `root`, no shift of them named and
    /// nothing of them in the person's room.
    #[must_use]
    pub(crate) fn kept_in(&self, root: PathBuf) -> Self {
        Self {
            workspace: self.workspace.clone(),
            state: StateDir::new(root),
            table: self.table,
            named_shift: None,
            moved: Vec::new(),
            start: None,
            waiting: None,
            processes: self.processes.clone(),
        }
    }

    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    #[must_use]
    pub fn state(&self) -> &StateDir {
        &self.state
    }

    #[must_use]
    pub fn table(&self) -> &LayoutTable {
        self.table
    }

    #[must_use]
    pub fn layout(&self) -> Layout<'_> {
        Layout {
            table: self.table,
            view: &self.state,
            named_shift: self.named_shift.as_deref(),
        }
    }

    /// The absolute path of `key`, when this layout has it: where the person's room moves it, else
    /// where the layout keeps it.
    #[must_use]
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        if let Some((_, moved)) = self.moved.iter().find(|(k, _)| k == key) {
            return Some(moved.clone());
        }
        self.layout()
            .relative(key, "")
            .map(|rel| self.state.root().join(rel))
    }

    /// This site with `key` kept at `path` instead of where it is.
    #[must_use]
    pub fn with_moved(&self, key: &str, path: PathBuf) -> Self {
        let mut site = self.clone();
        site.moved.retain(|(k, _)| k != key);
        site.moved.push((key.to_owned(), path));
        site
    }

    /// The lock over every record of the project, tried `tries` times; `None` while another process
    /// holds it, and once the records folder is gone: one that was moved away is never made again.
    #[must_use]
    pub fn hold(&self, tries: u32) -> Option<PidLock> {
        let lock = self.path("lock")?;
        let folder = lock.parent()?;
        if folder != self.state().root() {
            match crate::system::fs::create_dir(folder) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                    eprintln!(
                        "ns: the lock folder {} was not created: {e}",
                        folder.display()
                    );
                    return None;
                }
                _ => {}
            }
        }
        PidLock::acquire_where_kept(&lock, tries)
    }

    /// Whether this layout keeps each shift in its own shift folder.
    #[must_use]
    pub fn keeps_shifts(&self) -> bool {
        self.table
            .path_at(layout_version(&self.state), "punch-list")
            .is_some_and(nightshift_domain::layout::is_per_shift)
    }

    /// The shift per-shift keys resolve in, when one is named or is the only one.
    #[must_use]
    pub fn selected_shift(&self) -> Option<String> {
        selected_shift(&self.state, self.named_shift.as_deref())
    }

    /// The shifts a person planned, in byte order: no folder of an agent working for one of them.
    #[must_use]
    pub fn planned_shifts(&self) -> Vec<String> {
        let root = nightshift_domain::layout::shifts_folder(&self.state);
        shifts(&self.state)
            .into_iter()
            .filter(|name| {
                nightshift_domain::layout::shift_dir(&self.state, name)
                    .is_some_and(|dir| dir == format!("{root}/{name}"))
                    && self.for_shift(name).parent_shift().is_none()
            })
            .collect()
    }

    /// ` --shift <name>` for a command about this site's shift where the project has several, since a
    /// command that names none is refused there; nothing for a project's only shift.
    #[must_use]
    pub fn shift_option(&self) -> String {
        self.selected_shift()
            .filter(|_| self.planned_shifts().len() > 1)
            .map_or_default(|name| format!(" --shift {name}"))
    }

    /// The site once for every shift a person planned, with that shift named; this one alone where the
    /// layout keeps no shift folders.
    #[must_use]
    pub fn each_shift(&self) -> Vec<Self> {
        if self.keeps_shifts() {
            self.planned_shifts()
                .iter()
                .map(|name| self.for_shift(name))
                .collect()
        } else {
            vec![self.clone()]
        }
    }

    /// Checks that `name` is one of the shifts the project keeps.
    ///
    /// # Errors
    /// There is no shift of that name, and the shifts there are.
    pub fn known_shift(&self, name: &str) -> Result<(), String> {
        let known = nightshift_domain::layout::shift_name_ok(name)
            && nightshift_domain::layout::shift_dir(&self.state, name)
                .is_some_and(|dir| self.state.root().join(dir).holds_folder());
        if known {
            return Ok(());
        }
        Err(nightshift_domain::fits::SHIFT.refusal(name, self.planned_shifts()))
    }

    /// Whether the shift `name` holds no work: no item in its punch list, no start and no ending, and
    /// nothing in its inbox or its receipts. A folder made for a shift that never came is one.
    fn holds_no_work(&self, name: &str) -> bool {
        let site = self.for_shift(name);
        // What cannot be read may hold anything.
        let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        let absent = |key: &str| {
            site.path(key)
                .is_none_or(|p| crate::system::fs::symlink_metadata(p).is_err_and(|e| gone(&e)))
        };
        let no_files = |key: &str| {
            site.path(key).is_none_or(|p| {
                crate::system::fs::read_dir(p)
                    .map_or_else(|e| gone(&e), |mut all| all.next().is_none())
            })
        };
        let nothing_in = |key: &str, empty: fn(&str) -> bool| {
            site.path(key).is_none_or(|p| {
                crate::shift::punch_file::read(&p).map_or_else(|e| gone(&e), |text| empty(&text))
            })
        };
        ["armed", "ended", "stop"].into_iter().all(absent)
            && ["parked", "snags", "receipts"].into_iter().all(no_files)
            && nothing_in("punch-list", |t| punch::items(t).is_empty())
            && nothing_in("parking-lot", |t| {
                inbox::read_lot(t).entries().next().is_none()
            })
            && nothing_in("snag-log", |t| inbox::read(t).entries().next().is_none())
    }

    /// The shift the selected agent works for; `None` for the shift itself.
    #[must_use]
    pub fn parent_shift(&self) -> Option<String> {
        let run = self.selected_shift().filter(|r| !r.is_empty())?;
        self.layout().agent_field(&run, "parent")
    }

    /// The site a command acts on: in a workspace that keeps shifts, the shift `named`, else the one
    /// `NIGHTSHIFT_SHIFT` names, else the only shift, or the only one that holds work.
    ///
    /// # Errors
    /// The state folder cannot be read, the name is not a shift, or there are several shifts or none
    /// and no name; the message says which and lists the shifts.
    pub fn choose(ws: &Path, named: Option<String>) -> Result<Site, String> {
        let site = Self::open(ws, None).map_err(|e| e.to_string())?;
        if !site.keeps_shifts() {
            return Ok(site);
        }
        let name = named.filter(|n| !n.is_empty()).or_else(|| {
            crate::system::env::var("NIGHTSHIFT_SHIFT")
                .ok()
                .filter(|n| !n.is_empty())
        });
        let own = site.planned_shifts();
        let list = own.join(" ");
        match name {
            Some(n) => site.known_shift(&n).map(|()| site.for_shift(&n)),
            None if own.len() == 1 => Ok(site.for_shift(&own[0])),
            None if own.is_empty() => {
                Err("there are no shifts yet; start a plan with ns start-shift".into())
            }
            None => {
                let mut with_work = own.iter().filter(|name| !site.holds_no_work(name));
                match (with_work.next(), with_work.next()) {
                    (Some(only), None) => Ok(site.for_shift(only)),
                    _ => Err(format!(
                        "there are several shifts; name one with --shift: {list}"
                    )),
                }
            }
        }
    }

    /// The project itself, with none of its shifts selected, also when it has only one: its rules,
    /// catalogs and profile are then the project's own, not those a shift keeps from its start.
    #[must_use]
    pub fn of_project(&self) -> Self {
        self.for_shift(nightshift_domain::layout::UNNAMED_SHIFT)
    }

    /// The same workspace, resolving per-shift keys in `run`.
    #[must_use]
    pub fn for_shift(&self, run: &str) -> Self {
        Self {
            workspace: self.workspace.clone(),
            state: self.state.clone(),
            table: self.table,
            named_shift: Some(run.to_owned()),
            moved: self.moved.clone(),
            start: self.start.clone(),
            waiting: self.waiting.clone(),
            processes: self.processes.clone(),
        }
    }

    /// The same workspace, resolving per-shift keys in the shift `run` that the plan waiting in
    /// `folder` becomes once Start moves it: until then they, and the shift's own rules, are read
    /// where the plan waits.
    #[must_use]
    pub fn for_waiting(&self, run: &str, folder: &Path) -> Self {
        let version = layout_version(&self.state);
        let mut site = self.for_shift(run);
        for row in self.table.rows() {
            let tail = self.table.path_at(version, &row.key).and_then(shift_tail);
            let kept = site.moved.iter().any(|(key, _)| *key == row.key);
            if let Some(tail) = tail.filter(|_| !kept) {
                let path = folder.join(tail.replace('*', ""));
                site.moved.push((row.key.clone(), path));
            }
        }
        site.waiting = Some(folder.to_path_buf());
        site
    }

    /// The same site as a start that names the member settings `settings` reads it before it writes
    /// anything: with those settings over the team's rules, the session's own launch scope for a shift
    /// that records none yet, where the shift works as the start will write it into the shift's own
    /// rules, and no copy kept of what it reads.
    #[must_use]
    pub fn for_start(&self, settings: &str) -> Self {
        Self {
            start: Some(settings.to_owned()),
            ..self.clone()
        }
    }

    /// The member settings of the start this site is read for, empty when it names none; `None` when
    /// it is read for no start.
    #[must_use]
    pub fn start(&self) -> Option<&str> {
        self.start.as_deref()
    }

    /// The folder of the waiting plan this site reads as the shift it becomes once Start moves it;
    /// `None` when it reads no waiting plan.
    #[must_use]
    pub fn waiting_plan(&self) -> Option<&Path> {
        self.waiting.as_deref()
    }

    /// The same site, for one answer that asks about many of the processes its records name: they
    /// are listed once, here and in every shift of it.
    #[must_use]
    pub fn listing_processes_once(&self) -> Self {
        let mut site = self.clone();
        if !site.processes.are_listed() {
            site.processes = Processes::listed_once();
        }
        site
    }

    /// The same site, whose recorded processes `processes` answers for: one listing serves every
    /// project of an answer that reads several.
    #[must_use]
    pub fn asking(mut self, processes: &Processes) -> Self {
        self.processes = processes.clone();
        self
    }

    /// What says whether the processes its records name still run.
    #[must_use]
    pub fn processes(&self) -> &Processes {
        &self.processes
    }

    /// Whether a shift is armed and has not ended: in the shift named or the only shift, or, with
    /// several shifts and none named, in any of them.
    #[must_use]
    pub fn is_live(&self) -> bool {
        if self.keeps_shifts() && self.selected_shift().is_none() {
            return shifts(&self.state)
                .iter()
                .any(|run| self.for_shift(run).is_live());
        }
        let armed = self.path("armed").is_some_and(|a| a.holds_file());
        let ended = self
            .path("ended")
            .is_some_and(|e| crate::project::state_dir::is_plain_file(&e));
        armed && !ended
    }

    /// The live shift whose session record names the conversation `session`; `None` for a conversation
    /// that works none.
    #[must_use]
    pub fn of_conversation(&self, session: &str) -> Option<Self> {
        if session.is_empty() || !self.keeps_shifts() {
            return None;
        }
        let works_it = |site: &Self| {
            let record = site
                .path("session")
                .filter(|r| crate::project::state_dir::is_plain_file(r))
                .and_then(|r| crate::system::fs::read_to_string(&r).ok())
                .unwrap_or_default();
            let first = record.lines().next().unwrap_or("");
            nightshift_domain::line_ends::bare(first) == session && site.is_live()
        };
        shifts(&self.state)
            .iter()
            .map(|run| self.for_shift(run))
            .find(works_it)
    }

    /// The shift a record made by the conversation `session` belongs to: the one this site names, an
    /// agent's being the shift it works for, else the live one the conversation works. `None` for the
    /// project itself.
    #[must_use]
    pub fn in_hand(&self, session: &str) -> Option<Self> {
        if self.named_shift.as_deref().is_none_or(str::is_empty) {
            return self.of_conversation(session);
        }
        self.at_work()
    }

    /// The shift this site stands at, for an agent the one it works for; `None` with no shift.
    #[must_use]
    pub fn at_work(&self) -> Option<Self> {
        let parent = self.parent_shift().map(|shift| self.for_shift(&shift));
        parent.or_else(|| self.selected_shift().map(|_| self.clone()))
    }

    /// The site a hook works on for conversation `session`: a shift already named stays named;
    /// otherwise the shift whose session record names this conversation, while that shift is armed
    /// and has not ended, else the one armed shift no conversation has bound yet (the binding probe
    /// right after Start). With none of those the resolver's own rule stands: the only shift, or no
    /// shift, which leaves a hook on a workspace of several shifts off every shift.
    #[must_use]
    pub fn for_session(&self, session: &str) -> Self {
        if self.named_shift.as_deref().is_some_and(|n| !n.is_empty()) || !self.keeps_shifts() {
            return self.clone();
        }
        if let Some(site) = self.of_conversation(session) {
            return site;
        }
        let mut unbound: Vec<String> = Vec::new();
        for run in shifts(&self.state) {
            let site = self.for_shift(&run);
            let (Some(record), Some(armed)) = (site.path("session"), site.path("armed")) else {
                continue;
            };
            let record_there = record.is_named();
            if armed.holds_file() && !record_there {
                unbound.push(run);
            }
        }
        if let [only] = unbound.as_slice() {
            return self.for_shift(only);
        }
        self.clone()
    }

    /// The records folder as a message names it, with no `/` at its end: by its default name unless
    /// the project gives it another name or place.
    #[must_use]
    pub fn records_name(&self) -> String {
        name_from(&self.workspace, self.state.root())
    }

    /// The path of `key` as a message names it: in the folder [`records_name`](Self::records_name)
    /// names.
    #[must_use]
    pub fn name(&self, key: &str) -> String {
        format!(
            "{}/{}",
            self.records_name(),
            self.layout()
                .relative(key, "")
                .unwrap_or_else(|| key.to_owned())
        )
    }

    /// The part of `stored`, a path kept in a record or a rule, that is inside the records folder:
    /// one that opens with the default name means the folder in use, whatever it is called. `None`
    /// for every other path, and where the folder has that name.
    fn in_renamed<'a>(&self, stored: &'a str) -> Option<&'a str> {
        let inside = stored
            .strip_prefix("./")
            .unwrap_or(stored)
            .strip_prefix(STATE_FOLDER)
            .filter(|rest| rest.is_empty() || rest.starts_with('/'))?;
        (self.records_name() != STATE_FOLDER).then_some(inside)
    }

    /// Where `stored`, a path kept in a record or a rule, leads: from the workspace, or, when it
    /// opens with the default name of the records folder, from that folder.
    #[must_use]
    pub fn stored_path(&self, stored: &str) -> PathBuf {
        match self.in_renamed(stored) {
            Some(inside) => self.state.root().join(inside.trim_start_matches('/')),
            None => self.workspace.join(stored),
        }
    }

    /// `stored`, a path kept in a record or a rule, as a message names it: one in the records by
    /// the folder the project keeps them in.
    #[must_use]
    pub fn stored_name(&self, stored: &str) -> String {
        self.in_renamed(stored).map_or_else(
            || stored.to_owned(),
            |inside| format!("{}{inside}", self.records_name()),
        )
    }

    /// `named`, a path a person typed, from inside the records folder when it opens with the name
    /// the project gave that folder. Every other path stays as it was typed, and so does one that
    /// is a record as it stands.
    #[must_use]
    pub fn below_records<'a>(&self, named: &'a str) -> &'a str {
        let records = self.records_name();
        if records == STATE_FOLDER {
            return named;
        }
        let is_record = !is_absolute(named)
            && crate::system::fs::symlink_metadata(self.state.root().join(named)).is_ok();
        let inside = named
            .strip_prefix("./")
            .unwrap_or(named)
            .strip_prefix(records.as_str())
            .and_then(|rest| rest.strip_prefix('/'));
        inside.filter(|_| !is_record).unwrap_or(named)
    }

    /// `text`, which an owner wrote for a session prompt, with the project's folders and the paths
    /// of its records filled in for the shift this site selects.
    #[must_use]
    pub fn expand(&self, text: &str) -> String {
        expand_injected(
            self.table,
            &self.workspace.display().to_string(),
            &self.records_name(),
            layout_version(&self.state),
            &self.selected_shift().unwrap_or_default(),
            text,
        )
    }
}
