//! A project's record index: `index.db`, built from the decision records, safe to delete and
//! rebuilt whenever it is missing or behind the files. It answers what reading every file each
//! time would: which decisions match a state, a shift, an item, a person, a date or some words, in
//! what order. Nothing is kept only here.

use std::any::Any;
use std::path::Path;

use crate::open_files::{in_use, patiently};
use nightshift_domain::person::Actor;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::ports::record_index::{Query, RecordIndex, RecordIndexes, Sort, Stamp};
use rusqlite::{params, params_from_iter, Connection, Transaction};

/// The version of the tables below and of how a record is read into them, such as the title a
/// decision is shown under; a file written by another version is rebuilt.
const SCHEMA: i64 = 9;

/// A project's index, open.
struct Index {
    conn: Connection,
}

/// Delete the index at `file` with the files SQLite keeps beside it; one that is not there is
/// already gone.
///
/// # Errors
/// A file is there and cannot be removed, with its path.
fn remove(file: &Path) -> Result<(), String> {
    for part in crate::sqlite::files(file) {
        match std::fs::remove_file(&part) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("removing {} failed: {e}", part.display())),
        }
    }
    Ok(())
}

/// Wait for this index to be free and hold it until the answer is dropped. Opening, filling,
/// reading and rebuilding are one piece of work: another request, or another `ns`, that found the
/// index half built would empty it or take the file away under this one.
///
/// # Errors
/// The lock beside the index cannot be made or taken, with its path.
fn hold(file: &Path) -> Result<std::fs::File, String> {
    let path = lock_of(file);
    let failed = |e: std::io::Error| format!("holding {} failed: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let mut options = std::fs::File::options();
    options.create(true).write(true).truncate(false);
    loop {
        let lock = patiently(|| options.open(&path)).map_err(failed)?;
        lock.lock().map_err(failed)?;
        // Whoever held it before may have taken the index away with its lock, which then keeps
        // nobody out, also when another has made a new one since.
        let mine = crate::file_identity::of(&lock).map_err(failed)?;
        match std::fs::File::open(&path) {
            Ok(there) => {
                if crate::file_identity::of(&there).map_err(failed)?.which == mine.which {
                    return Ok(lock);
                }
            }
            // Windows refuses a file that was taken away until the last who has it open lets go.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound || in_use(&e) => {}
            Err(e) => return Err(failed(e)),
        }
    }
}

/// The file whoever uses the index at `file` holds.
fn lock_of(file: &Path) -> std::path::PathBuf {
    file.with_extension("lock")
}

fn failed(what: &str) -> impl Fn(rusqlite::Error) -> String + '_ {
    move |e| format!("the record index could not {what}: {e}")
}

/// The words of a search as an FTS5 query: every word must be found, each as a prefix, and
/// nothing a person types is read as query syntax.
fn match_query(words: &str) -> Option<String> {
    let terms: Vec<String> = words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

/// Write the decision `d` of the file at `path`.
fn put(tx: &Transaction<'_>, path: &str, d: &Decision) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO decisions VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29)",
        params![
            path, d.id, d.title, d.kind, d.status, d.state.word(), d.shift, d.item, d.by.person,
            d.created, d.answered, d.answered_at, d.answer, d.notice, d.archived, d.text,
            d.card.map(|c| c.until),
            d.card.map_or("", |c| c.on_timeout.word()),
            d.card.map_or("", |c| c.state.word()),
            d.follow_up, d.priority, d.tags.join(", "), d.by.computer, d.came.is_made(),
            d.decided_by, d.how, d.recorded_by, d.for_person, d.confirmed_by
        ],
    )?;
    tx.execute(
        "INSERT INTO decisions_fts (path, id, title, text) VALUES (?1, ?2, ?3, ?4)",
        params![path, d.id, d.title, format!("{}\n{}", d.text, d.answer)],
    )?;
    Ok(())
}

impl Index {
    /// Open the index at `file`, creating its tables; one written by another version of them is
    /// emptied, to be filled again from the records. One of this version is only opened: nothing
    /// is written to it.
    ///
    /// # Errors
    /// The file cannot be opened or written, with the path.
    fn open(file: &Path) -> Result<Self, String> {
        let conn = crate::sqlite::open_alone(file)?;
        let found: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(failed("read its version"))?;
        if found == SCHEMA {
            return Ok(Self { conn });
        }
        conn.execute_batch(
            "DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS decisions;
             DROP TABLE IF EXISTS decisions_fts;",
        )
        .map_err(failed("drop its old tables"))?;
        conn.execute_batch(
            "CREATE TABLE files (
                path TEXT PRIMARY KEY, modified_ns INTEGER NOT NULL, size INTEGER NOT NULL
            );
            CREATE TABLE decisions (
                path TEXT NOT NULL, id TEXT NOT NULL,
                title TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL,
                state TEXT NOT NULL, run TEXT NOT NULL, item TEXT NOT NULL, by TEXT NOT NULL,
                created TEXT NOT NULL, answered TEXT NOT NULL, answered_at TEXT NOT NULL,
                answer TEXT NOT NULL, notice INTEGER NOT NULL, archived INTEGER NOT NULL,
                text TEXT NOT NULL, ask_until INTEGER, ask_on_timeout TEXT NOT NULL,
                ask_state TEXT NOT NULL, follow_up INTEGER NOT NULL,
                priority TEXT NOT NULL, tags TEXT NOT NULL, computer TEXT NOT NULL,
                made INTEGER NOT NULL, decided_by TEXT NOT NULL, how TEXT NOT NULL,
                recorded_by TEXT NOT NULL, for_person TEXT NOT NULL, confirmed_by TEXT NOT NULL,
                PRIMARY KEY (path, id)
            );
            CREATE VIRTUAL TABLE decisions_fts
                USING fts5(path UNINDEXED, id UNINDEXED, title, text);",
        )
        .map_err(failed("create its tables"))?;
        conn.pragma_update(None, "user_version", SCHEMA)
            .map_err(failed("write its version"))?;
        Ok(Self { conn })
    }
}

impl RecordIndex for Index {
    fn refresh(
        &mut self,
        stamps: &[Stamp],
        read: &mut dyn FnMut(&str) -> Result<Vec<Decision>, String>,
    ) -> Result<usize, String> {
        let mut known: std::collections::BTreeMap<String, (i64, i64)> =
            std::collections::BTreeMap::new();
        {
            let mut rows = self
                .conn
                .prepare("SELECT path, modified_ns, size FROM files")
                .map_err(failed("list what it holds"))?;
            let listed = rows
                .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))
                .map_err(failed("list what it holds"))?;
            for row in listed {
                let (path, stamp) = row.map_err(failed("list what it holds"))?;
                known.insert(path, stamp);
            }
        }
        let mut fresh = Vec::new();
        for stamp in stamps {
            if known.remove(&stamp.path) != Some((stamp.modified_ns, stamp.size)) {
                fresh.push((stamp, read(&stamp.path)?));
            }
        }
        if fresh.is_empty() && known.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction().map_err(failed("start a change"))?;
        for path in known.keys().chain(fresh.iter().map(|(s, _)| &s.path)) {
            for table in ["files", "decisions", "decisions_fts"] {
                tx.execute(&format!("DELETE FROM {table} WHERE path = ?1"), [path])
                    .map_err(failed("drop a record"))?;
            }
        }
        let mut written = 0;
        for (stamp, decisions) in &fresh {
            tx.execute(
                "INSERT INTO files VALUES (?1, ?2, ?3)",
                params![stamp.path, stamp.modified_ns, stamp.size],
            )
            .map_err(failed("write a file"))?;
            for d in decisions {
                put(&tx, &stamp.path, d).map_err(failed("write a record"))?;
                written += 1;
            }
        }
        tx.commit().map_err(failed("finish a change"))?;
        Ok(written)
    }

    fn decisions(&self, query: &Query) -> Result<Vec<Decision>, String> {
        let (filter, values) = conditions(query);
        let direction = if query.descending { "DESC" } else { "ASC" };
        let sql = format!(
            "SELECT d.path, d.id, d.title, d.kind, d.status, d.state, d.run, d.item, d.by, d.created,
                    d.answered, d.answered_at, d.answer, d.notice, d.archived, d.text,
                    d.ask_until, d.ask_on_timeout, d.ask_state, d.follow_up, d.priority, d.tags,
                    d.computer, d.made, d.decided_by, d.how, d.recorded_by, d.for_person,
                    d.confirmed_by
             FROM decisions d {filter} ORDER BY d.{} {direction}, d.id ASC, d.path ASC",
            column(query.sort)
        );
        let mut rows = self
            .conn
            .prepare(&sql)
            .map_err(failed("read its records"))?;
        let found = rows
            .query_map(params_from_iter(values.iter()), decision_of)
            .map_err(failed("read its records"))?;
        found
            .collect::<Result<Vec<_>, _>>()
            .map_err(failed("read its records"))
    }
}

/// The adapter for the indexes: one SQLite file each.
pub struct SqliteIndexes;

impl RecordIndexes for SqliteIndexes {
    fn open(&self, file: &Path) -> Result<Box<dyn RecordIndex>, String> {
        Index::open(file).map(|index| Box::new(index) as Box<dyn RecordIndex>)
    }

    fn remove(&self, file: &Path) -> Result<(), String> {
        remove(file)
    }

    fn forget(&self, file: &Path) -> Result<(), String> {
        let held = hold(file)?;
        remove(file)?;
        let lock = lock_of(file);
        std::fs::remove_file(&lock)
            .map_err(|e| format!("removing {} failed: {e}", lock.display()))?;
        drop(held);
        Ok(())
    }

    fn hold(&self, file: &Path) -> Result<Box<dyn Any>, String> {
        hold(file).map(|held| Box::new(held) as Box<dyn Any>)
    }
}

/// What `query` keeps, as the `WHERE` of a statement over the decisions `d`, and the values its
/// holes stand for.
/// The column a sort reads.
fn column(sort: Sort) -> &'static str {
    match sort {
        Sort::Parked => "created",
        Sort::Answered => "answered_at",
        Sort::Shift => "run",
        Sort::Title => "title",
        Sort::State => "state",
    }
}

fn conditions(query: &Query) -> (String, Vec<String>) {
    let mut wheres: Vec<String> = Vec::new();
    let mut values: Vec<String> = Vec::new();
    let mut bind = |clause: &str, value: &str| {
        values.push(value.to_owned());
        wheres.push(clause.replace('?', &format!("?{}", values.len())));
    };
    for (clause, value) in [
        ("d.run = ?", &query.shift),
        ("d.item = ?", &query.item),
        ("d.by = ?", &query.by),
        ("d.decided_by = ?", &query.decided_by),
        ("substr(d.created, 1, 10) >= ?", &query.parked_from),
        ("substr(d.created, 1, 10) <= ?", &query.parked_to),
        ("substr(d.answered_at, 1, 10) >= ?", &query.answered_from),
        (
            "d.answered_at != '' AND substr(d.answered_at, 1, 10) <= ?",
            &query.answered_to,
        ),
    ] {
        if !value.is_empty() {
            bind(clause, value);
        }
    }
    if let Some(found) = match_query(&query.words) {
        bind(
            "(d.path, d.id) IN (SELECT path, id FROM decisions_fts WHERE decisions_fts MATCH ?)",
            &found,
        );
    }
    if !query.states.is_empty() {
        let from = values.len();
        values.extend(query.states.iter().cloned());
        let holes: Vec<String> = (from + 1..=values.len()).map(|n| format!("?{n}")).collect();
        wheres.push(format!("d.state IN ({})", holes.join(", ")));
    }
    if let Some(notice) = query.notice {
        wheres.push(format!("d.notice = {}", i64::from(notice)));
    }
    let filter = if wheres.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", wheres.join(" AND "))
    };
    (filter, values)
}

/// The decision in the row `r`, whose columns stand as [`Index::decisions`] asks for them.
fn decision_of(r: &rusqlite::Row) -> rusqlite::Result<Decision> {
    let state: String = r.get(5)?;
    let (until, rule, card_state): (Option<i64>, String, String) =
        (r.get(16)?, r.get(17)?, r.get(18)?);
    Ok(Decision {
        card: until.map(|until| nightshift_domain::ask::Card {
            until,
            on_timeout: nightshift_domain::ask::OnTimeout::parse(&rule).unwrap_or_default(),
            state: nightshift_domain::ask::CardState::parse(&card_state),
        }),
        follow_up: r.get(19)?,
        came: nightshift_domain::plan_records::Came::of(r.get(23)?),
        priority: r.get(20)?,
        tags: nightshift_domain::decision::tags_of(&r.get::<_, String>(21)?),
        path: r.get(0)?,
        id: r.get(1)?,
        title: r.get(2)?,
        kind: r.get(3)?,
        status: r.get(4)?,
        state: nightshift_domain::decision::State::of(&state),
        shift: r.get(6)?,
        item: r.get(7)?,
        item_title: None,
        by: Actor::new(r.get::<_, String>(8)?, r.get::<_, String>(22)?),
        created: r.get(9)?,
        answered: r.get(10)?,
        answered_at: r.get(11)?,
        answer: r.get(12)?,
        notice: r.get(13)?,
        archived: r.get(14)?,
        text: r.get(15)?,
        receipt: None,
        shift_stands: nightshift_domain::plan_records::ShiftStands::Open,
        decided_by: r.get(24)?,
        how: r.get(25)?,
        recorded_by: r.get(26)?,
        for_person: r.get(27)?,
        confirmed_by: r.get(28)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightshift_domain::plan_records::decision;

    fn record(id: &str, status: &str, extra: &str, title: &str, text: &str) -> String {
        format!("---\nid: {id}\nkind: decision\nstatus: {status}\nrun: night\nitem: aa11\ncreated: 2026-12-0{} 03:00 (UTC+04:00)\n{extra}---\n\n# {title}\n\n{text}\n", id.len())
    }

    fn filled(dir: &Path) -> (Index, Vec<(String, String)>) {
        let files = vec![
            (
                "shifts/night/inbox/decisions/keep-a.md".to_owned(),
                record(
                    "a",
                    "open",
                    "",
                    "Keep the column name",
                    "Rename later or keep it.",
                ),
            ),
            (
                "shifts/night/inbox/decisions/ship-bb.md".to_owned(),
                record(
                    "bb",
                    "approved",
                    "by: Mina\ncomputer: laptop\nanswered: 2026-12-05 09:00 (UTC+04:00) — ship it\n",
                    "Ship the export",
                    "The export is ready.",
                ),
            ),
            (
                "archive/2026-11-18/inbox/decisions/note-ccc.md".to_owned(),
                record(
                    "ccc",
                    "ignored",
                    "",
                    "[notice] 2026-11-18 — the shift was revived",
                    "One thread.",
                ),
            ),
        ];
        let mut index = Index::open(&dir.join("index.db")).expect("the index opens");
        let stamps: Vec<Stamp> = files
            .iter()
            .map(|(p, t)| Stamp {
                path: p.clone(),
                modified_ns: 1,
                size: i64::try_from(t.len()).unwrap(),
            })
            .collect();
        let mut read = |path: &str| {
            Ok(files
                .iter()
                .filter(|(p, _)| p == path)
                .filter_map(|(p, t)| decision(p, t))
                .collect())
        };
        assert_eq!(index.refresh(&stamps, &mut read).expect("it fills"), 3);
        (index, files)
    }

    fn ids(index: &Index, query: &Query) -> Vec<String> {
        index
            .decisions(query)
            .expect("it answers")
            .into_iter()
            .map(|d| d.id)
            .collect()
    }

    #[test]
    fn decisions_are_found_by_state_person_and_day() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-find", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (index, _) = filled(&dir);
        assert_eq!(ids(&index, &Query::default()), ["a", "bb", "ccc"]);
        assert_eq!(
            ids(
                &index,
                &Query {
                    notice: Some(false),
                    states: vec!["open".into()],
                    ..Query::default()
                }
            ),
            ["a"]
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    by: "Mina".into(),
                    ..Query::default()
                }
            ),
            ["bb"]
        );
        let all = index.decisions(&Query::default()).expect("it answers");
        assert_eq!(all[1].by, Actor::new("Mina", "laptop"));
        assert_eq!(
            ids(
                &index,
                &Query {
                    answered_from: "2026-12-05".into(),
                    answered_to: "2026-12-05".into(),
                    ..Query::default()
                }
            ),
            ["bb"]
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    parked_to: "2026-12-01".into(),
                    ..Query::default()
                }
            ),
            ["a"]
        );
        // Windows removes no file a connection still has open.
        drop(index);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn decisions_are_found_by_who_decided_and_an_older_record_is_in_neither() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-who", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = [
            (
                "inbox/decisions/older-aaaa.md",
                "---\nid: aaaa\nkind: decision\nstatus: open\ncreated: 2026-12-01 03:00 (UTC+04:00)\n---\n# Older\n",
            ),
            (
                "inbox/decisions/agent-bbbb.md",
                "---\nid: bbbb\nkind: decision\nstatus: open\ndecided-by: agent\nhow: nobody-asked\ncreated: 2026-12-02 03:00 (UTC+04:00)\n---\n# Agent\n",
            ),
            (
                "inbox/decisions/person-cccc.md",
                "---\nid: cccc\nkind: decision\nstatus: answered\ndecided-by: person\nhow: asked\ncreated: 2026-12-03 03:00 (UTC+04:00)\n---\n# Person\n",
            ),
        ];
        let mut index = Index::open(&dir.join("index.db")).expect("the index opens");
        let stamps: Vec<Stamp> = files
            .iter()
            .map(|(p, t)| Stamp {
                path: (*p).to_owned(),
                modified_ns: 1,
                size: i64::try_from(t.len()).unwrap(),
            })
            .collect();
        let mut read = |path: &str| {
            Ok(files
                .iter()
                .filter(|(p, _)| *p == path)
                .filter_map(|(p, t)| decision(p, t))
                .collect())
        };
        assert_eq!(index.refresh(&stamps, &mut read).expect("it fills"), 3);
        assert_eq!(
            ids(
                &index,
                &Query {
                    decided_by: "agent".into(),
                    ..Query::default()
                }
            ),
            ["bbbb"]
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    decided_by: "person".into(),
                    ..Query::default()
                }
            ),
            ["cccc"]
        );
        drop(index);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn decisions_are_found_by_words_and_kind_and_come_back_in_order() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-words", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (index, _) = filled(&dir);
        assert_eq!(
            ids(
                &index,
                &Query {
                    words: "expor".into(),
                    ..Query::default()
                }
            ),
            ["bb"]
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    words: "ship it".into(),
                    ..Query::default()
                }
            ),
            ["bb"],
            "the answer's words are searched too"
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    words: "\" OR 1=1 --".into(),
                    ..Query::default()
                }
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    notice: Some(true),
                    ..Query::default()
                }
            ),
            ["ccc"]
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    sort: Sort::Title,
                    descending: true,
                    ..Query::default()
                }
            ),
            ["ccc", "bb", "a"]
        );
        drop(index);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn every_decision_of_a_list_is_found_and_leaves_with_it() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-list", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut index = Index::open(&dir.join("index.db")).expect("the index opens");
        let list = Stamp {
            path: "archive/night/inbox/parking-lot.md".to_owned(),
            modified_ns: 1,
            size: 1,
        };
        let entry = |id: &str, title: &str, text: &str| {
            decision(&list.path, &record(id, "open", "", title, text)).expect("a decision")
        };
        let held = vec![
            entry("ab12", "Keep the name", "It is printed already."),
            entry("cd34", "Ship the export", "· answered by Ada: yes"),
        ];
        let stamps = [list.clone()];
        index
            .refresh(&stamps, &mut |_| Ok(held.clone()))
            .expect("it fills");
        let open = Query {
            states: vec!["open".into()],
            ..Query::default()
        };
        assert_eq!(ids(&index, &open), ["ab12"]);
        let words = Query {
            words: "export".into(),
            ..Query::default()
        };
        let found = index.decisions(&words).expect("it answers");
        assert_eq!(found.len(), 1, "only the entry that says it");
        assert_eq!(found[0], held[1], "it comes back as it was read");
        index
            .refresh(&[], &mut |_| Ok(Vec::new()))
            .expect("it refreshes");
        assert_eq!(
            ids(&index, &Query::default()),
            [] as [std::string::String; 0]
        );
        drop(index);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    /// The app reads an index many times for each time a record changes.
    #[test]
    fn an_index_that_is_only_read_is_not_written() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-still", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("index.db");
        let (index, files) = filled(&dir);
        drop(index);
        drop(hold(&file).expect("it is held"));
        let stand = || {
            let mut all: Vec<_> = std::fs::read_dir(&dir)
                .expect("the folder is read")
                .map(|e| {
                    let e = e.expect("an entry");
                    let meta = e.metadata().expect("its facts");
                    (
                        e.file_name(),
                        meta.len(),
                        meta.modified().expect("its time"),
                    )
                })
                .collect();
            all.sort();
            all
        };
        let before = stand();
        let held = hold(&file).expect("it is held again");
        let mut again = Index::open(&file).expect("it opens again");
        let stamps: Vec<Stamp> = files
            .iter()
            .map(|(p, t)| Stamp {
                path: p.clone(),
                modified_ns: 1,
                size: i64::try_from(t.len()).unwrap(),
            })
            .collect();
        let read = again
            .refresh(&stamps, &mut |_| panic!("nothing changed"))
            .expect("it is in step");
        assert_eq!(read, 0);
        assert_eq!(ids(&again, &Query::default()), ["a", "bb", "ccc"]);
        assert_eq!(stand(), before, "also while it is open");
        drop(again);
        drop(held);
        assert_eq!(stand(), before);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn a_changed_file_is_read_again_and_a_removed_one_leaves() {
        let dir = std::env::temp_dir().join(format!("ns-index-{}-change", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut index, files) = filled(&dir);
        let answered = record(
            "a",
            "rejected",
            "",
            "Keep the column name",
            "Rename later or keep it.",
        );
        let stamps = vec![
            Stamp {
                path: files[0].0.clone(),
                modified_ns: 2,
                size: i64::try_from(answered.len()).unwrap(),
            },
            Stamp {
                path: files[1].0.clone(),
                modified_ns: 1,
                size: i64::try_from(files[1].1.len()).unwrap(),
            },
        ];
        let mut reads = Vec::new();
        let again = index
            .refresh(&stamps, &mut |path: &str| {
                reads.push(path.to_owned());
                Ok(decision(path, &answered).into_iter().collect())
            })
            .expect("it refreshes");
        assert_eq!(
            (again, reads),
            (1, vec![files[0].0.clone()]),
            "only the changed file is read"
        );
        assert_eq!(
            ids(
                &index,
                &Query {
                    states: vec!["rejected".into()],
                    ..Query::default()
                }
            ),
            ["a"]
        );
        assert_eq!(
            ids(&index, &Query::default()),
            ["a", "bb"],
            "the file that is gone left the index"
        );
        assert_eq!(
            index
                .refresh(&stamps, &mut |_| panic!("nothing changed"))
                .expect("it is in step"),
            0
        );
        drop(index);
        std::fs::remove_dir_all(&dir).expect("the folder is removed");
    }

    #[test]
    fn one_at_a_time_holds_an_index_that_is_taken_away_again_and_again() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = std::env::temp_dir().join(format!("ns-index-held-{}", std::process::id()));
        let file = dir.join("one.db");
        let (holders, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        let held = hold(&file).expect("it is held");
                        most.fetch_max(
                            holders.fetch_add(1, Ordering::SeqCst) + 1,
                            Ordering::SeqCst,
                        );
                        std::thread::yield_now();
                        holders.fetch_sub(1, Ordering::SeqCst);
                        drop(held);
                        SqliteIndexes.forget(&file).expect("it is taken away");
                    }
                });
            }
        });
        std::fs::remove_dir_all(&dir).expect("the folder goes");
        assert_eq!(most.into_inner(), 1);
    }
}
