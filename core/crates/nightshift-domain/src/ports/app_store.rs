//! The app's own store: what the app holds that no record can rebuild, such as a person's
//! conversations, characters and preferences.

use std::collections::BTreeMap;
use std::path::Path;

/// The file the store is, in the person's app folder.
pub const FILE: &str = "app.db";
/// The preference that holds the app's settings, as JSON.
pub const SETTINGS: &str = "settings";

/// The kinds of record kept by an id, each as JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Records {
    /// Planning councils.
    Councils,
    Characters,
    /// What a person lets an agent decide, revoked ones included.
    Delegations,
    /// The receipts of the catalog calls an agent made for the person, by the call.
    CatalogReceipts,
    /// What is suggested for each plan, by the project and the plan's identity.
    PlanSuggestions,
    SkillLibraries,
    /// What the app knows of a skill of the person's own beyond its package.
    PersonalSkills,
}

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

/// The stores there are.
pub trait AppStores: Send + Sync {
    /// Open the store in the person's app folder, making it when it is not there.
    ///
    /// # Errors
    /// It cannot be made or opened, with its path.
    fn open(&self, folder: &Path) -> Result<Box<dyn AppStore>, String>;
}

/// An open store.
pub trait AppStore: Send {
    /// Keep a record, by its id.
    ///
    /// # Errors
    /// The store cannot be written.
    fn put(&self, of: Records, id: &str, record: &str) -> Result<(), String>;

    /// Every record of a kind, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    fn all(&self, of: Records) -> Result<Vec<(String, String)>, String>;

    /// Forget a record. What it names elsewhere, a folder or a conversation, is the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    fn forget(&self, of: Records, id: &str) -> Result<(), String>;

    /// One preference as stored.
    ///
    /// # Errors
    /// The store cannot be read.
    fn preference(&self, key: &str) -> Result<Option<String>, String>;

    /// Keep one preference.
    ///
    /// # Errors
    /// The store cannot be written.
    fn set_preference(&self, key: &str, value: &str) -> Result<(), String>;

    /// Keep a plan's proposal board, by its project's id and the plan's identity.
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_board(&self, project: &str, plan: &str, record: &str) -> Result<(), String>;

    /// A plan's proposal board, when it has one.
    ///
    /// # Errors
    /// The store cannot be read.
    fn board(&self, project: &str, plan: &str) -> Result<Option<String>, String>;

    /// The project's id and the plan of every proposal board.
    ///
    /// # Errors
    /// The store cannot be read.
    fn boards(&self) -> Result<Vec<(String, String)>, String>;

    /// Keep the proposal board kept under the plan `from` under `to` instead.
    ///
    /// # Errors
    /// The store cannot be written.
    fn move_board(&self, project: &str, from: &str, to: &str) -> Result<(), String>;

    /// Choose `character` in one scope, for its target and council (empty where the scope has
    /// none); `None` clears that choice.
    ///
    /// # Errors
    /// The store cannot be written.
    fn choose_character(&self, choice: &CharacterChoice) -> Result<(), String>;

    /// Every choice of character kept.
    ///
    /// # Errors
    /// The store cannot be read.
    fn character_choices(&self) -> Result<Vec<CharacterChoice>, String>;

    /// Every conversation's record, by id.
    ///
    /// # Errors
    /// The store cannot be read.
    fn sessions(&self) -> Result<Vec<(String, String)>, String>;

    /// Keep a conversation's record.
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_session(&self, id: &str, record: &str) -> Result<(), String>;

    /// Forget a conversation: its record, its history, its events, its waiting messages, its
    /// attachments' records and the character chosen for it, all or none. The attachments' files
    /// are the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    fn remove_session(&self, id: &str) -> Result<(), String>;

    /// Add `text` to the end of a conversation's history.
    ///
    /// # Errors
    /// The store cannot be written.
    fn append_transcript(&self, session: &str, text: &str) -> Result<(), String>;

    /// Keep one event of a conversation under its number. An event already kept under that
    /// number stays as it is, so the same event written twice is kept once.
    ///
    /// # Errors
    /// The store cannot be written.
    fn append_event(&self, session: &str, event: &KeptEvent) -> Result<(), String>;

    /// Take a conversation's turn for `app`; `false`, with nothing changed, while another holds it.
    ///
    /// # Errors
    /// The store cannot be written.
    fn take_turn(&self, session: &str, app: &str) -> Result<bool, String>;

    /// End the turn `app` holds in a conversation, and keep `end` as its last event, in one step;
    /// `false`, with nothing changed, when `app` does not hold it.
    ///
    /// # Errors
    /// The store cannot be written.
    fn end_turn(&self, session: &str, app: &str, end: Option<&KeptEvent>) -> Result<bool, String>;

    /// The app that holds each conversation's turn, by conversation, as the roll of agents names
    /// an app; empty for a turn an earlier version of the app left, which did not say.
    ///
    /// # Errors
    /// The store cannot be read.
    fn held_turns(&self) -> Result<BTreeMap<String, String>, String>;

    /// A conversation's events after number `after`, in order; all of them from zero.
    ///
    /// # Errors
    /// The store cannot be read.
    fn events(&self, session: &str, after: i64) -> Result<Vec<KeptEvent>, String>;

    /// The number and the turn of the last event a conversation keeps; zeros for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    fn last_event(&self, session: &str) -> Result<(i64, i64), String>;

    /// The number of the last event each conversation keeps; none for one with no events.
    ///
    /// # Errors
    /// The store cannot be read.
    fn last_events(&self) -> Result<BTreeMap<String, i64>, String>;

    /// When the last event each conversation keeps came, as it was stamped; none for one with no
    /// events.
    ///
    /// # Errors
    /// The store cannot be read.
    fn last_times(&self) -> Result<BTreeMap<String, String>, String>;

    /// A conversation's line of waiting messages; empty, at revision zero, for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    fn line(&self, session: &str) -> Result<Line, String>;

    /// Replace a conversation's line with `line`, as one change: all of it is kept or none.
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_line(&self, session: &str, line: &Line) -> Result<(), String>;

    /// The last event of `kind` a conversation keeps, as JSON; `None` when it keeps none.
    ///
    /// # Errors
    /// The store cannot be read.
    fn last_event_of(&self, session: &str, kind: &str) -> Result<Option<String>, String>;

    /// Every kept event of `kind` whose `field` is `value`, in any conversation, each with its
    /// conversation, oldest first.
    ///
    /// # Errors
    /// The store cannot be read.
    fn events_naming(
        &self,
        kind: &str,
        field: &str,
        value: &str,
    ) -> Result<Vec<(String, KeptEvent)>, String>;

    /// Keep an attachment's record, by its id, as one of `session`'s.
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_attachment(&self, session: &str, id: &str, record: &str) -> Result<(), String>;

    /// An attachment's session and record, by its id; `None` for one the store does not hold.
    ///
    /// # Errors
    /// The store cannot be read.
    fn attachment(&self, id: &str) -> Result<Option<(String, String)>, String>;

    /// Forget an attachment's record. Its file is the caller's to remove.
    ///
    /// # Errors
    /// The store cannot be written.
    fn remove_attachment(&self, id: &str) -> Result<(), String>;

    /// A conversation's whole history, in the order it was written; empty for one with none.
    ///
    /// # Errors
    /// The store cannot be read.
    fn transcript(&self, session: &str) -> Result<String, String>;
}
