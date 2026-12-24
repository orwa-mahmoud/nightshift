//! The app's own store: `app.db` in the person's app folder, holding what no record can rebuild,
//! their preferences and their conversations with agents. It is the only copy, so it is never
//! deleted to repair it, and a copy from before each day's first write is kept beside it.

mod conversations;
mod earlier_files;

use std::path::{Path, PathBuf};

pub use conversations::{KeptEvent, Line, Queued};
use rusqlite::{params, Connection, OptionalExtension};

/// The store's file inside the app folder.
pub const FILE: &str = "app.db";
/// The copy kept from before the day's first write.
const BACKUP: &str = "app.db.backup";
/// The preference the app's settings are kept under.
pub const SETTINGS: &str = "settings";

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
}

#[cfg(test)]
mod tests {
    use super::earlier_files::{IMPORTED, SESSIONS_FOLDER, SETTINGS_FILE, TRANSCRIPTS_FOLDER};
    use super::*;
    use std::collections::BTreeMap;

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
