//! The app's own store: `app.db` in the person's app folder, holding what no record can rebuild,
//! their preferences and their conversations with agents. It is the only copy, so it is never
//! deleted to repair it, and a copy from before each day's first write is kept beside it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

/// The store's file inside the app folder.
pub const FILE: &str = "app.db";
/// The copy kept from before the day's first write.
const BACKUP: &str = "app.db.backup";
/// Where the files the store was first filled from are kept afterwards.
const IMPORTED: &str = "before-app-db";
/// The preference the app's settings are kept under.
pub const SETTINGS: &str = "settings";

/// The files earlier versions kept in the app folder.
const SETTINGS_FILE: &str = "settings.json";
const SESSIONS_FOLDER: &str = "sessions";
const TRANSCRIPTS_FOLDER: &str = "transcripts";

/// One event of a conversation as the store keeps it: its number in the conversation, the turn
/// it belongs to, when it happened and the event itself as JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptEvent {
    pub seq: i64,
    pub turn: i64,
    pub at: String,
    pub json: String,
}

/// One message waiting in a conversation's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub id: String,
    pub text: String,
    /// `waiting`, `sending` while it is being handed to the agent, or `uncertain` when the app
    /// cannot tell whether the agent received it.
    pub state: String,
    /// The turn it was sent as, while it is being sent or after; zero while it waits.
    pub turn: i64,
    /// The attachments it carries, by id, in order.
    pub attachments: Vec<String>,
}

/// A conversation's line of waiting messages, in order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// Goes up with every change, so a change made from an older view can be told.
    pub revision: i64,
    /// `each` sends one message a turn; `together` sends all that wait as one turn.
    pub mode: String,
    pub messages: Vec<Queued>,
}

/// One choice of character as the store keeps it: its scope's key, the project, session or
/// participant it is for and the participant's council, each empty where the scope has none, and
/// the character, `None` to clear the choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterChoice {
    pub scope: String,
    pub target: String,
    pub council: String,
    pub character: Option<String>,
}

/// The app's store, opened at its first use and then held, for a part of the app that keeps its
/// own connection to it.
pub struct Lazy {
    folder: PathBuf,
    store: std::sync::Mutex<Option<AppStore>>,
}

impl Lazy {
    /// The store in `folder`, not opened yet.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            store: std::sync::Mutex::new(None),
        }
    }

    /// Do `work` with the store, opening it the first time.
    ///
    /// # Errors
    /// The store cannot be opened, or `work`'s own error.
    pub fn with<T>(&self, work: impl FnOnce(&AppStore) -> Result<T, String>) -> Result<T, String> {
        let mut store = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if store.is_none() {
            *store = Some(AppStore::open(&self.folder)?);
        }
        let open = store
            .as_ref()
            .ok_or_else(|| "the app's store did not open".to_owned())?;
        work(open)
    }
}

/// The tables that keep one JSON record by id.
#[derive(Debug, Clone, Copy)]
enum Records {
    Councils,
    Characters,
    Delegations,
    CatalogReceipts,
    PlanSuggestions,
    SkillLibraries,
    PersonalSkills,
}

impl Records {
    fn name(self) -> &'static str {
        match self {
            Self::Councils => "councils",
            Self::Characters => "characters",
            Self::Delegations => "delegations",
            Self::CatalogReceipts => "catalog_receipts",
            Self::PlanSuggestions => "plan_suggestions",
            Self::SkillLibraries => "skill_libraries",
            Self::PersonalSkills => "personal_skills",
        }
    }

    /// What keeping one is, for an error.
    fn keep(self) -> &'static str {
        match self {
            Self::Councils => "keep a planning council",
            Self::Characters => "keep a character",
            Self::Delegations => "keep a delegation",
            Self::CatalogReceipts => "keep a catalog call's receipt",
            Self::PlanSuggestions => "keep the suggestions for a plan",
            Self::SkillLibraries => "keep a skill library",
            Self::PersonalSkills => "keep a skill of your own",
        }
    }

    /// What reading them is, for an error.
    fn read(self) -> &'static str {
        match self {
            Self::Councils => "read the planning councils",
            Self::Characters => "read the characters",
            Self::Delegations => "read the delegations",
            Self::CatalogReceipts => "read the catalog calls' receipts",
            Self::PlanSuggestions => "read the suggestions for a plan",
            Self::SkillLibraries => "read the skill libraries",
            Self::PersonalSkills => "read your own skills",
        }
    }
}

/// The app's store, open.
pub struct AppStore {
    conn: Connection,
    file: PathBuf,
}

/// An earlier version's file, read whole.
fn read_earlier(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("reading {} failed: {e}", path.display()))
}

/// The files in `dir` with `extension`, each with its stem, sorted; none when `dir` is absent.
fn listed(dir: &Path, extension: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("listing {} failed: {e}", dir.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("listing {} failed: {e}", dir.display()))?
            .path();
        if path.extension().is_none_or(|x| x != extension) {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            found.push((stem.to_owned(), path));
        }
    }
    found.sort();
    Ok(found)
}

/// One conversation's history from an earlier file, unless the store already holds one for it.
fn import_transcript(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    path: &Path,
    write: &impl Fn(rusqlite::Error) -> String,
) -> Result<(), String> {
    let held: i64 = tx
        .query_row(
            "SELECT count(*) FROM transcripts WHERE session = ?1",
            [id],
            |r| r.get(0),
        )
        .map_err(write)?;
    if held == 0 {
        tx.execute(
            "INSERT INTO transcripts (session, text) VALUES (?1, ?2)",
            params![id, read_earlier(path)?],
        )
        .map_err(write)?;
    }
    Ok(())
}

/// Each brought-in file or folder that exists, moved under its name into `kept`.
fn keep_imported<const N: usize>(kept: &Path, files: [(PathBuf, &str); N]) -> Result<(), String> {
    std::fs::create_dir_all(kept)
        .map_err(|e| format!("creating {} failed: {e}", kept.display()))?;
    for (from, name) in files {
        if from.exists() {
            let to = kept.join(name);
            std::fs::rename(&from, &to).map_err(|e| {
                format!("moving {} to {} failed: {e}", from.display(), to.display())
            })?;
        }
    }
    Ok(())
}

fn insert_event(conn: &Connection, session: &str, event: &KeptEvent) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO chat_events (session, seq, turn, at, event) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session, event.seq, event.turn, event.at, event.json],
    )
    .map(|_| ())
}

fn failed<'a>(file: &'a Path, what: &'a str) -> impl Fn(rusqlite::Error) -> String + 'a {
    move |e| {
        format!(
            "the app's store at {} could not {what}: {e}",
            file.display()
        )
    }
}

impl AppStore {
    /// Open the store in `folder`, creating it, and bring in the settings and conversations an
    /// earlier version kept there as files.
    ///
    /// # Errors
    /// The store cannot be opened or written, or an earlier file cannot be read, with its path.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let file = folder.join(FILE);
        let conn = crate::sqlite::open(&file)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS preferences (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS sessions (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS transcripts (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT, session TEXT NOT NULL, text TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS transcripts_by_session ON transcripts (session, seq);
             CREATE TABLE IF NOT EXISTS chat_events (
                 session TEXT NOT NULL, seq INTEGER NOT NULL, turn INTEGER NOT NULL,
                 at TEXT NOT NULL, event TEXT NOT NULL, PRIMARY KEY (session, seq)
             );
             CREATE TABLE IF NOT EXISTS chat_turns AS
                 SELECT id AS session, '' AS app FROM sessions
                 WHERE CASE WHEN json_valid(record)
                       THEN json_extract(record, '$.summary.state') END = 'working';
             CREATE UNIQUE INDEX IF NOT EXISTS chat_turns_by_session ON chat_turns (session);
             CREATE TABLE IF NOT EXISTS chat_queue (
                 session TEXT NOT NULL, id TEXT NOT NULL, position INTEGER NOT NULL,
                 text TEXT NOT NULL, state TEXT NOT NULL, turn INTEGER NOT NULL,
                 PRIMARY KEY (session, id)
             );
             CREATE TABLE IF NOT EXISTS chat_queue_meta (
                 session TEXT PRIMARY KEY, revision INTEGER NOT NULL, mode TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS chat_queue_attachments (
                 session TEXT NOT NULL, message TEXT NOT NULL, position INTEGER NOT NULL,
                 attachment TEXT NOT NULL, PRIMARY KEY (session, message, position)
             );
             CREATE TABLE IF NOT EXISTS chat_attachments (
                 id TEXT PRIMARY KEY, session TEXT NOT NULL, record TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS chat_attachments_by_session ON chat_attachments (session);
             CREATE TABLE IF NOT EXISTS councils (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS boards (
                 project TEXT NOT NULL, plan TEXT NOT NULL, record TEXT NOT NULL,
                 PRIMARY KEY (project, plan)
             );
             CREATE TABLE IF NOT EXISTS characters (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS delegations (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS catalog_receipts (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS plan_suggestions (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS skill_libraries (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS personal_skills (id TEXT PRIMARY KEY, record TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS character_choices (
                 scope TEXT NOT NULL, target TEXT NOT NULL, council TEXT NOT NULL,
                 character TEXT NOT NULL, PRIMARY KEY (scope, target, council)
             );",
        )
        .map_err(failed(&file, "create its tables"))?;
        let mut store = Self { conn, file };
        store.import_files(folder)?;
        Ok(store)
    }

    fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(failed(&self.file, "read its notes"))
    }

    /// Before the first write of a day, keep a copy of the store as it stood.
    fn back_up(&self) -> Result<(), String> {
        let today = crate::clock::today();
        if self.meta("backed-up")?.as_deref() == Some(today.as_str()) {
            return Ok(());
        }
        let copy = self.file.with_file_name(BACKUP);
        match std::fs::remove_file(&copy) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("removing {} failed: {e}", copy.display())),
        }
        self.conn
            .execute("VACUUM INTO ?1", [copy.display().to_string()])
            .map_err(failed(&self.file, "keep its daily copy"))?;
        self.conn
            .execute(
                "INSERT INTO meta (key, value) VALUES ('backed-up', ?1)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [&today],
            )
            .map_err(failed(&self.file, "note its daily copy"))?;
        Ok(())
    }

    /// One preference as stored.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn preference(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row("SELECT value FROM preferences WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(failed(&self.file, "read a preference"))
    }

    /// Keep one preference.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn set_preference(&self, key: &str, value: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO preferences (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "keep a preference"))
    }

    /// Every conversation's record, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn sessions(&self) -> Result<Vec<(String, String)>, String> {
        let read = failed(&self.file, "read the conversations");
        let mut rows = self
            .conn
            .prepare("SELECT id, record FROM sessions ORDER BY id")
            .map_err(&read)?;
        let found = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(&read)?;
        found.collect::<Result<Vec<_>, _>>().map_err(&read)
    }

    /// Keep a conversation's record.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_session(&self, id: &str, record: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO sessions (id, record) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET record = excluded.record",
                params![id, record],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "keep a conversation"))
    }

    /// Forget a conversation: its record, its history, its events, its waiting messages, its
    /// attachments' records and the character chosen for it, all or none. The attachments' files
    /// are the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn remove_session(&self, id: &str) -> Result<(), String> {
        self.back_up()?;
        let write = failed(&self.file, "forget a conversation");
        let tx = self.conn.unchecked_transaction().map_err(&write)?;
        for table in [
            "transcripts",
            "chat_events",
            "chat_turns",
            "chat_queue",
            "chat_queue_meta",
            "chat_queue_attachments",
            "chat_attachments",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE session = ?1"), [id])
                .map_err(&write)?;
        }
        tx.execute("DELETE FROM sessions WHERE id = ?1", [id])
            .map_err(&write)?;
        tx.commit().map_err(&write)
    }

    /// Forget a planning council. Its participants' conversations are the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn remove_council(&self, id: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute("DELETE FROM councils WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(failed(&self.file, "forget a planning council"))
    }

    /// Add `text` to the end of a conversation's history.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn append_transcript(&self, session: &str, text: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO transcripts (session, text) VALUES (?1, ?2)",
                params![session, text],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "keep a conversation's history"))
    }

    /// Keep one event of a conversation under its number. An event already kept under that
    /// number stays as it is, so the same event written twice is kept once.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn append_event(&self, session: &str, event: &KeptEvent) -> Result<(), String> {
        self.back_up()?;
        insert_event(&self.conn, session, event)
            .map_err(failed(&self.file, "keep a conversation's event"))
    }

    /// Take a conversation's turn for `app`; `false`, with nothing changed, while another holds it.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn take_turn(&self, session: &str, app: &str) -> Result<bool, String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO chat_turns (session, app) VALUES (?1, ?2)
                 ON CONFLICT (session) DO UPDATE SET app = excluded.app
                 WHERE chat_turns.app = excluded.app",
                params![session, app],
            )
            .map(|taken| taken > 0)
            .map_err(failed(&self.file, "note who runs a conversation's turn"))
    }

    /// End the turn `app` holds in a conversation, and keep `end` as its last event, in one step;
    /// `false`, with nothing changed, when `app` does not hold it.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn end_turn(
        &self,
        session: &str,
        app: &str,
        end: Option<&KeptEvent>,
    ) -> Result<bool, String> {
        self.back_up()?;
        let write = failed(&self.file, "end a conversation's turn");
        let tx = self.conn.unchecked_transaction().map_err(&write)?;
        let held = tx
            .execute(
                "DELETE FROM chat_turns WHERE session = ?1 AND app = ?2",
                params![session, app],
            )
            .map_err(&write)?;
        if let Some(end) = end.filter(|_| held > 0) {
            insert_event(&tx, session, end).map_err(&write)?;
        }
        tx.commit().map_err(&write)?;
        Ok(held > 0)
    }

    /// The app that holds each conversation's turn, by conversation, as the roll of agents names
    /// an app; empty for a turn an earlier version of the app left, which did not say.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn held_turns(&self) -> Result<BTreeMap<String, String>, String> {
        let read = failed(&self.file, "read who runs the conversations' turns");
        let mut rows = self
            .conn
            .prepare("SELECT session, app FROM chat_turns")
            .map_err(&read)?;
        let held = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(&read)?;
        held.collect::<Result<_, _>>().map_err(&read)
    }

    /// A conversation's events after number `after`, in order; all of them from zero.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn events(&self, session: &str, after: i64) -> Result<Vec<KeptEvent>, String> {
        let read = failed(&self.file, "read a conversation's events");
        let mut rows = self
            .conn
            .prepare("SELECT seq, turn, at, event FROM chat_events WHERE session = ?1 AND seq > ?2 ORDER BY seq")
            .map_err(&read)?;
        let found = rows
            .query_map(params![session, after], |r| {
                Ok(KeptEvent {
                    seq: r.get(0)?,
                    turn: r.get(1)?,
                    at: r.get(2)?,
                    json: r.get(3)?,
                })
            })
            .map_err(&read)?;
        found.collect::<Result<Vec<_>, _>>().map_err(&read)
    }

    /// The number and the turn of the last event a conversation keeps; zeros for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn last_event(&self, session: &str) -> Result<(i64, i64), String> {
        self.conn
            .query_row(
                "SELECT seq, turn FROM chat_events WHERE session = ?1 ORDER BY seq DESC LIMIT 1",
                [session],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map(Option::unwrap_or_default)
            .map_err(failed(&self.file, "read a conversation's last event"))
    }

    /// The number of the last event each conversation keeps; none for one with no events.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn last_events(&self) -> Result<BTreeMap<String, i64>, String> {
        let read = failed(&self.file, "read the conversations' last events");
        let mut rows = self
            .conn
            .prepare(
                "SELECT id, last FROM (SELECT id, (SELECT MAX(seq) FROM chat_events WHERE session = sessions.id) AS last
                 FROM sessions) WHERE last IS NOT NULL",
            )
            .map_err(&read)?;
        let last = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(&read)?;
        last.collect::<Result<_, _>>().map_err(&read)
    }

    /// A conversation's line of waiting messages; empty, at revision zero, for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn line(&self, session: &str) -> Result<Line, String> {
        let read = failed(&self.file, "read a conversation's waiting messages");
        let (revision, mode) = self
            .conn
            .query_row(
                "SELECT revision, mode FROM chat_queue_meta WHERE session = ?1",
                [session],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(&read)?
            .unwrap_or((0, "each".to_owned()));
        let mut rows = self
            .conn
            .prepare("SELECT id, text, state, turn FROM chat_queue WHERE session = ?1 ORDER BY position, id")
            .map_err(&read)?;
        let mut messages = rows
            .query_map([session], |r| {
                Ok(Queued {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    state: r.get(2)?,
                    turn: r.get(3)?,
                    attachments: Vec::new(),
                })
            })
            .map_err(&read)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(&read)?;
        let mut carried = self
            .conn
            .prepare("SELECT message, attachment FROM chat_queue_attachments WHERE session = ?1 ORDER BY message, position")
            .map_err(&read)?;
        let pairs = carried
            .query_map([session], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(&read)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(&read)?;
        for (message, attachment) in pairs {
            if let Some(m) = messages.iter_mut().find(|m| m.id == message) {
                m.attachments.push(attachment);
            }
        }
        Ok(Line {
            revision,
            mode,
            messages,
        })
    }

    /// Replace a conversation's line with `line`, as one change: all of it is kept or none.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_line(&self, session: &str, line: &Line) -> Result<(), String> {
        self.back_up()?;
        let write = failed(&self.file, "keep a conversation's waiting messages");
        let tx = self.conn.unchecked_transaction().map_err(&write)?;
        tx.execute("DELETE FROM chat_queue WHERE session = ?1", [session])
            .map_err(&write)?;
        tx.execute(
            "DELETE FROM chat_queue_attachments WHERE session = ?1",
            [session],
        )
        .map_err(&write)?;
        for (position, m) in line.messages.iter().enumerate() {
            tx.execute(
                "INSERT INTO chat_queue (session, id, position, text, state, turn) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![session, m.id, i64::try_from(position).unwrap_or(i64::MAX), m.text, m.state, m.turn],
            )
            .map_err(&write)?;
            for (at, attachment) in m.attachments.iter().enumerate() {
                tx.execute(
                    "INSERT INTO chat_queue_attachments (session, message, position, attachment) VALUES (?1, ?2, ?3, ?4)",
                    params![session, m.id, i64::try_from(at).unwrap_or(i64::MAX), attachment],
                )
                .map_err(&write)?;
            }
        }
        tx.execute(
            "INSERT INTO chat_queue_meta (session, revision, mode) VALUES (?1, ?2, ?3)
             ON CONFLICT(session) DO UPDATE SET revision = excluded.revision, mode = excluded.mode",
            params![session, line.revision, line.mode],
        )
        .map_err(&write)?;
        tx.commit().map_err(&write)
    }

    /// Keep a record in `table`, by its id.
    fn put_record(&self, table: Records, id: &str, record: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                &format!(
                    "INSERT INTO {} (id, record) VALUES (?1, ?2)
                     ON CONFLICT(id) DO UPDATE SET record = excluded.record",
                    table.name()
                ),
                params![id, record],
            )
            .map(|_| ())
            .map_err(failed(&self.file, table.keep()))
    }

    /// Every record in `table`, by id.
    fn records(&self, table: Records) -> Result<Vec<(String, String)>, String> {
        self.pairs(
            &format!("SELECT id, record FROM {} ORDER BY id", table.name()),
            table.read(),
        )
    }

    /// The two texts of every row `query` finds; `reading` says what it reads.
    fn pairs(&self, query: &str, reading: &'static str) -> Result<Vec<(String, String)>, String> {
        let read = failed(&self.file, reading);
        let mut rows = self.conn.prepare(query).map_err(&read)?;
        let all = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(&read)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(&read);
        all
    }

    /// Keep a planning council's record, by its id.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_council(&self, id: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::Councils, id, record)
    }

    /// Every planning council's record, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn councils(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::Councils)
    }

    /// Keep a plan's proposal board, by its project's id and the plan's identity.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_board(&self, project: &str, plan: &str, record: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO boards (project, plan, record) VALUES (?1, ?2, ?3)
                 ON CONFLICT(project, plan) DO UPDATE SET record = excluded.record",
                params![project, plan, record],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "keep a proposal board"))
    }

    /// A plan's proposal board, when it has one.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn board(&self, project: &str, plan: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT record FROM boards WHERE project = ?1 AND plan = ?2",
                params![project, plan],
                |r| r.get(0),
            )
            .optional()
            .map_err(failed(&self.file, "read a proposal board"))
    }

    /// The project's id and the plan of every proposal board.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn boards(&self) -> Result<Vec<(String, String)>, String> {
        self.pairs(
            "SELECT project, plan FROM boards ORDER BY project, plan",
            "read the proposal boards",
        )
    }

    /// Keep the proposal board kept under the plan `from` under `to` instead.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn move_board(&self, project: &str, from: &str, to: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "UPDATE boards SET plan = ?3 WHERE project = ?1 AND plan = ?2",
                params![project, from, to],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "move a proposal board"))
    }

    /// Keep a character's record, by its id.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_character(&self, id: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::Characters, id, record)
    }

    /// Every character's record, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn characters(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::Characters)
    }

    /// Keep a skill library's record, by its id.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_skill_library(&self, id: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::SkillLibraries, id, record)
    }

    /// Every skill library's record, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn skill_libraries(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::SkillLibraries)
    }

    /// Forget the skill library `id`; its folder is not touched.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn remove_skill_library(&self, id: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute("DELETE FROM skill_libraries WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(failed(&self.file, "forget a skill library"))
    }

    /// Keep what the app knows of a skill of the person's own beyond its package, by its key.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_personal_skill(&self, key: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::PersonalSkills, key, record)
    }

    /// What the app knows of each skill of the person's own beyond its package, by key.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn personal_skills(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::PersonalSkills)
    }

    /// Keep a delegation's record, by its id.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_delegation(&self, id: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::Delegations, id, record)
    }

    /// Every delegation's record, by id, revoked ones included.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn delegations(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::Delegations)
    }

    /// Keep what was suggested for a plan, by the project and the plan's identity.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_plan_suggestions(&self, plan: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::PlanSuggestions, plan, record)
    }

    /// What is suggested for every plan, by the project and the plan's identity.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn plan_suggestions(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::PlanSuggestions)
    }

    /// Keep the receipt of a catalog call an agent made for the person, by the call's id.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_catalog_receipt(&self, call: &str, record: &str) -> Result<(), String> {
        self.put_record(Records::CatalogReceipts, call, record)
    }

    /// Every kept receipt of a catalog call an agent made for the person, by the call's id.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn catalog_receipts(&self) -> Result<Vec<(String, String)>, String> {
        self.records(Records::CatalogReceipts)
    }

    /// Choose `character` in one scope, for its target and council (empty where the scope has
    /// none); `None` clears that choice.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn choose_character(&self, choice: &CharacterChoice) -> Result<(), String> {
        self.back_up()?;
        let write = failed(&self.file, "keep a choice of character");
        match &choice.character {
            Some(character) => self.conn.execute(
                "INSERT INTO character_choices (scope, target, council, character) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(scope, target, council) DO UPDATE SET character = excluded.character",
                params![choice.scope, choice.target, choice.council, character],
            ),
            None => self.conn.execute(
                "DELETE FROM character_choices WHERE scope = ?1 AND target = ?2 AND council = ?3",
                params![choice.scope, choice.target, choice.council],
            ),
        }
        .map(|_| ())
        .map_err(write)
    }

    /// Every choice of character kept.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn character_choices(&self) -> Result<Vec<CharacterChoice>, String> {
        let read = failed(&self.file, "read the choices of character");
        let mut rows = self
            .conn
            .prepare("SELECT scope, target, council, character FROM character_choices ORDER BY scope, target, council")
            .map_err(&read)?;
        let all = rows
            .query_map([], |r| {
                Ok(CharacterChoice {
                    scope: r.get(0)?,
                    target: r.get(1)?,
                    council: r.get(2)?,
                    character: Some(r.get(3)?),
                })
            })
            .map_err(&read)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(&read);
        all
    }

    /// The last event of `kind` a conversation keeps, as JSON; `None` when it keeps none.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn last_event_of(&self, session: &str, kind: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT event FROM chat_events WHERE session = ?1 AND json_extract(event, '$.kind') = ?2
                 ORDER BY seq DESC LIMIT 1",
                params![session, kind],
                |r| r.get(0),
            )
            .optional()
            .map_err(failed(&self.file, "read a conversation's last event of a kind"))
    }

    /// Every kept event of `kind` whose `field` is `value`, in any conversation, each with its
    /// conversation, oldest first.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn events_naming(
        &self,
        kind: &str,
        field: &str,
        value: &str,
    ) -> Result<Vec<(String, KeptEvent)>, String> {
        let read = failed(&self.file, "read the events that name something");
        let mut rows = self
            .conn
            .prepare(
                "SELECT session, seq, turn, at, event FROM chat_events
                 WHERE json_extract(event, '$.kind') = ?1 AND json_extract(event, ?2) = ?3
                 ORDER BY at, session, seq",
            )
            .map_err(&read)?;
        let all = rows
            .query_map(params![kind, format!("$.{field}"), value], |r| {
                Ok((
                    r.get(0)?,
                    KeptEvent {
                        seq: r.get(1)?,
                        turn: r.get(2)?,
                        at: r.get(3)?,
                        json: r.get(4)?,
                    },
                ))
            })
            .map_err(&read)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(&read);
        all
    }

    /// Keep an attachment's record, by its id, as one of `session`'s.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn put_attachment(&self, session: &str, id: &str, record: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute(
                "INSERT INTO chat_attachments (id, session, record) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET session = excluded.session, record = excluded.record",
                params![id, session, record],
            )
            .map(|_| ())
            .map_err(failed(&self.file, "keep an attachment"))
    }

    /// An attachment's session and record, by its id; `None` for one the store does not hold.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn attachment(&self, id: &str) -> Result<Option<(String, String)>, String> {
        self.conn
            .query_row(
                "SELECT session, record FROM chat_attachments WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(failed(&self.file, "read an attachment"))
    }

    /// Forget an attachment's record. Its file is the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    pub fn remove_attachment(&self, id: &str) -> Result<(), String> {
        self.back_up()?;
        self.conn
            .execute("DELETE FROM chat_attachments WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(failed(&self.file, "forget an attachment"))
    }

    /// A conversation's whole history, in the order it was written; empty for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn transcript(&self, session: &str) -> Result<String, String> {
        let read = failed(&self.file, "read a conversation's history");
        let mut rows = self
            .conn
            .prepare("SELECT text FROM transcripts WHERE session = ?1 ORDER BY seq")
            .map_err(&read)?;
        let parts = rows
            .query_map([session], |r| r.get::<_, String>(0))
            .map_err(&read)?;
        parts.collect::<Result<String, _>>().map_err(&read)
    }

    /// Bring in what an earlier version kept as files in `folder`, once: the settings, each
    /// conversation's record and its history. The files are then moved into a folder of their
    /// own beside the store, so nothing is deleted and nothing is read twice.
    fn import_files(&mut self, folder: &Path) -> Result<(), String> {
        let settings = folder.join(SETTINGS_FILE);
        let sessions = folder.join(SESSIONS_FOLDER);
        let transcripts = folder.join(TRANSCRIPTS_FOLDER);
        if !settings.is_file() && !sessions.is_dir() && !transcripts.is_dir() {
            return Ok(());
        }
        let file = self.file.clone();
        let tx = self
            .conn
            .transaction()
            .map_err(failed(&file, "start bringing in earlier files"))?;
        let write = failed(&file, "bring in an earlier file");
        if settings.is_file() {
            tx.execute(
                "INSERT OR IGNORE INTO preferences (key, value) VALUES (?1, ?2)",
                params![SETTINGS, read_earlier(&settings)?],
            )
            .map_err(&write)?;
        }
        for (id, path) in listed(&sessions, "json")? {
            tx.execute(
                "INSERT OR IGNORE INTO sessions (id, record) VALUES (?1, ?2)",
                params![id, read_earlier(&path)?],
            )
            .map_err(&write)?;
        }
        for (id, path) in listed(&transcripts, "md")? {
            import_transcript(&tx, &id, &path, &write)?;
        }
        tx.commit().map_err(&write)?;
        keep_imported(
            &folder.join(IMPORTED),
            [
                (settings, SETTINGS_FILE),
                (sessions, SESSIONS_FOLDER),
                (transcripts, TRANSCRIPTS_FOLDER),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-app-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder is made");
        dir
    }

    #[test]
    fn what_is_kept_is_there_after_the_store_is_opened_again() {
        let dir = folder("kept");
        {
            let store = AppStore::open(&dir).expect("it opens");
            store
                .set_preference(SETTINGS, "{\"theme\":\"dark\"}")
                .expect("kept");
            store.put_session("s1", "{\"summary\":1}").expect("kept");
            store
                .put_session("s1", "{\"summary\":2}")
                .expect("kept again");
            store
                .append_transcript("s1", "## You\n\nhello\n")
                .expect("kept");
            store.append_transcript("s2", "other\n").expect("kept");
            store
                .append_transcript("s1", "## Agent\n\nhi\n")
                .expect("kept");
        }
        let store = AppStore::open(&dir).expect("it opens again");
        assert_eq!(
            store.preference(SETTINGS).expect("read").as_deref(),
            Some("{\"theme\":\"dark\"}")
        );
        assert_eq!(store.preference("missing").expect("read"), None);
        assert_eq!(
            store.sessions().expect("read"),
            [("s1".to_owned(), "{\"summary\":2}".to_owned())]
        );
        assert_eq!(
            store.transcript("s1").expect("read"),
            "## You\n\nhello\n## Agent\n\nhi\n"
        );
        assert_eq!(store.transcript("none").expect("read"), "");
        assert!(dir.join(BACKUP).is_file(), "the day's copy is kept");
        // Windows removes no file a connection still has open.
        drop(store);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn a_turn_is_held_by_one_app_and_ended_only_by_the_one_that_holds_it() {
        let dir = folder("turns");
        let store = AppStore::open(&dir).expect("it opens");
        let end = |seq| KeptEvent {
            seq,
            turn: 1,
            at: "2026-12-13T02:00:00Z".into(),
            json: "{\"kind\":\"interrupted\"}".into(),
        };
        assert!(store.take_turn("s1", "first").expect("taken"));
        assert!(!store.take_turn("s1", "second").expect("refused"));
        assert!(store.end_turn("s1", "first", Some(&end(1))).expect("ended"));
        assert!(store.take_turn("s1", "second").expect("taken"));
        // One that decided to end the first turn before it saw the second changes nothing.
        assert!(!store.end_turn("s1", "first", Some(&end(2))).expect("left"));
        assert_eq!(store.events("s1", 0).expect("read"), [end(1)]);
        let held = store.held_turns().expect("read");
        assert_eq!(held.get("s1").map(String::as_str), Some("second"));
        drop(store);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn a_conversation_an_earlier_version_left_working_is_held_by_an_app_it_does_not_name() {
        let dir = folder("earlier-turns");
        let store = AppStore::open(&dir).expect("it opens");
        for (id, state) in [("s1", "working"), ("s2", "idle")] {
            let record = format!("{{\"summary\":{{\"state\":\"{state}\"}}}}");
            store.put_session(id, &record).expect("kept");
        }
        store
            .conn
            .execute("DROP TABLE chat_turns", [])
            .expect("as an earlier version kept it");
        drop(store);
        let store = AppStore::open(&dir).expect("it opens again");
        let held = store.held_turns().expect("read");
        assert_eq!(held, BTreeMap::from([("s1".to_owned(), String::new())]));
        assert!(store.end_turn("s1", "", None).expect("ended"));
        drop(store);
        let store = AppStore::open(&dir).expect("it opens once more");
        assert!(store.held_turns().expect("read").is_empty());
        drop(store);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn earlier_files_are_brought_in_once_and_kept_beside_the_store() {
        let dir = folder("import");
        std::fs::write(dir.join(SETTINGS_FILE), "{\"theme\":\"light\"}\n").expect("written");
        std::fs::create_dir_all(dir.join(SESSIONS_FOLDER)).expect("made");
        std::fs::create_dir_all(dir.join(TRANSCRIPTS_FOLDER)).expect("made");
        std::fs::write(
            dir.join(SESSIONS_FOLDER).join("abc.json"),
            "{\"summary\":{}}\n",
        )
        .expect("written");
        std::fs::write(
            dir.join(TRANSCRIPTS_FOLDER).join("abc.md"),
            "## You\n\nearlier\n",
        )
        .expect("written");
        {
            let store = AppStore::open(&dir).expect("it opens");
            assert_eq!(
                store.preference(SETTINGS).expect("read").as_deref(),
                Some("{\"theme\":\"light\"}\n")
            );
            assert_eq!(store.sessions().expect("read").len(), 1);
            store
                .append_transcript("abc", "## Agent\n\nlater\n")
                .expect("kept");
        }
        assert!(!dir.join(SETTINGS_FILE).exists() && !dir.join(SESSIONS_FOLDER).exists());
        assert_eq!(
            std::fs::read_to_string(dir.join(IMPORTED).join(TRANSCRIPTS_FOLDER).join("abc.md"))
                .expect("kept"),
            "## You\n\nearlier\n"
        );
        let store = AppStore::open(&dir).expect("it opens again");
        assert_eq!(
            store.transcript("abc").expect("read"),
            "## You\n\nearlier\n## Agent\n\nlater\n",
            "nothing is brought in twice"
        );
        // Windows removes no file a connection still has open.
        drop(store);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }
}
