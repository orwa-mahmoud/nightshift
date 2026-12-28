//! The conversations the store keeps: each one's record, its history, the turn it is in, the line
//! of waiting messages and their attachments.

use std::collections::BTreeMap;

use rusqlite::{params, Connection, OptionalExtension};

use super::{failed, AppStore};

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

fn insert_event(conn: &Connection, session: &str, event: &KeptEvent) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO chat_events (session, seq, turn, at, event) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session, event.seq, event.turn, event.at, event.json],
    )
    .map(|_| ())
}

impl AppStore {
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

    /// When the last event each conversation keeps came, as it was stamped; none for one with no
    /// events.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn last_times(&self) -> Result<BTreeMap<String, String>, String> {
        let read = failed(&self.file, "read when the conversations last changed");
        let mut rows = self
            .conn
            .prepare(
                "SELECT id, last FROM (SELECT id, (SELECT at FROM chat_events WHERE session = sessions.id ORDER BY seq DESC LIMIT 1) AS last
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
}
