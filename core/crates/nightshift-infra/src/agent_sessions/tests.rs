//! What each agent's adapter reads of a made-up home, in the shapes the agents write.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Tie, Words};
use ruzstd::encoding::{compress_to_vec, CompressionLevel};
use serde_json::json;

use super::{antigravity::Antigravity, claude::Claude, codex::Codex, cursor::Cursor};

const ID: &str = "0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
const OTHER: &str = "11111111-2222-4333-8444-555555555555";

/// A made-up home, removed afterwards.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ns-sessions-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("an earlier home is removed");
        }
        std::fs::create_dir_all(&root).expect("the home is made");
        Self(root)
    }

    /// A file at `path` that holds `text`, packed when its name says so.
    fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("the folders are made");
        let holds = if file.extension().is_some_and(|ending| ending == "zst") {
            compress_to_vec(text.as_bytes(), CompressionLevel::Fastest)
        } else {
            text.into()
        };
        std::fs::write(&file, holds).expect("the file is written");
        file
    }

    /// A database at `path` in the write-ahead mode agents use, made by `script`.
    fn database(&self, path: &str, script: &str) -> PathBuf {
        let file = self.write(path, "");
        let open = rusqlite::Connection::open(&file).expect("the database opens");
        open.pragma_update(None, "journal_mode", "WAL")
            .expect("it keeps a log of writes");
        open.execute_batch(script).expect("the script runs");
        file
    }

    /// The places of an agent whose settings are in `settings` of this home.
    fn places(&self, settings: &str) -> Places {
        Places {
            home: self.0.clone(),
            settings: vec![self.0.join(settings)],
            applications: Some(self.0.join("applications")),
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{} was not removed: {e}", self.0.display());
        }
    }
}

fn found(agent: &dyn AgentSessions, places: &Places) -> Found {
    agent
        .find(places)
        .expect("the folders are read")
        .expect("the agent is installed")
}

fn session<'a>(found: &'a Found, id: &str) -> &'a Session {
    found
        .sessions
        .iter()
        .find(|session| session.id == id)
        .unwrap_or_else(|| panic!("{id} is not in {found:?}"))
}

/// What is known of a session: what its index says, then its own record.
fn words(agent: &dyn AgentSessions, session: &Session) -> Words {
    session
        .told
        .clone()
        .or(agent.words(session).expect("the record is read"))
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder is read")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn an_agent_that_is_not_there_is_not_installed() {
    let home = Home::new("none");
    for agent in super::all() {
        let found = agent.find(&home.places(".none")).expect("nothing is read");
        assert_eq!(found, None, "{}", agent.agent());
    }
}

#[test]
fn a_claude_session_has_its_transcript_its_folder_and_what_is_beside_them() {
    let home = Home::new("claude");
    let asked = json!({ "type": "user", "cwd": "/w/lamp", "message": { "content": "Fix the lamp\nin the hall" } });
    home.write(
        &format!(".claude/projects/-w-lamp/{ID}.jsonl"),
        &format!("{asked}\n"),
    );
    home.write(
        &format!(".claude/projects/-w-lamp/{ID}/tool-results/a.txt"),
        "out",
    );
    home.write(&format!(".claude/file-history/{ID}/a@v1"), "before");
    home.write(
        &format!(".claude/file-history/{OTHER}/a@v1"),
        "of a session that is gone",
    );
    home.write(
        &format!(".claude/sessions/{}.json", 42),
        &json!({ "pid": 42, "sessionId": ID, "procStart": "then" }).to_string(),
    );
    let places = home.places(".claude");
    let found = found(&Claude, &places);
    assert_eq!(found.sessions.len(), 1, "{found:?}");
    let one = session(&found, ID);
    assert_eq!(one.paths.len(), 3, "{one:?}");
    let said = words(&Claude, one);
    assert_eq!(said.title.as_deref(), Some("Fix the lamp in the hall"));
    assert_eq!(said.folder.as_deref(), Some("/w/lamp"));
    let workers = Claude.workers(&places).expect("Claude notes its processes");
    assert_eq!(
        (workers[0].session.as_str(), workers[0].pid.as_str()),
        (ID, "42")
    );
}

#[test]
fn a_note_that_outlives_its_claude_session_is_no_session() {
    let home = Home::new("claude-note");
    home.write(
        &format!(".claude/projects/-w-lamp/{ID}.desktop-released.json"),
        "{}",
    );
    assert_eq!(found(&Claude, &home.places(".claude")).sessions, []);
}

#[test]
fn a_title_claude_gave_later_comes_before_the_first_words() {
    let home = Home::new("claude-title");
    let asked = json!({ "type": "user", "cwd": "/w/lamp", "message": { "content": "hi" } });
    let titled = json!({ "type": "ai-title", "aiTitle": "The lamp in the hall", "sessionId": ID });
    home.write(
        &format!(".claude/projects/-w-lamp/{ID}.jsonl"),
        &format!("{asked}\n{titled}\n"),
    );
    let found = found(&Claude, &home.places(".claude"));
    assert_eq!(
        words(&Claude, session(&found, ID)).title.as_deref(),
        Some("The lamp in the hall")
    );
}

const THREADS: &str = "CREATE TABLE threads (id TEXT, cwd TEXT, name TEXT, title TEXT);";

#[test]
fn a_compressed_codex_session_is_named_by_the_list_codex_keeps() {
    let home = Home::new("codex");
    let meta = json!({ "type": "session_meta", "payload": { "cwd": "/w/hall" } });
    let asked = json!({ "type": "response_item", "payload": { "type": "message", "role": "user", "content": [{ "text": "Sweep the hall" }] } });
    home.write(
        &format!(".codex/sessions/2027/01/02/rollout-2027-01-02T03-04-05-{ID}.jsonl"),
        &format!("{meta}\n{asked}\n"),
    );
    home.write(
        &format!(".codex/sessions/2026/12/02/rollout-2026-12-02T03-04-05-{OTHER}.jsonl.zst"),
        "packed",
    );
    home.database(
        ".codex/state_5.sqlite",
        &format!(
            "{THREADS} INSERT INTO threads VALUES ('{OTHER}', '/w/lamp', NULL, 'Fix the lamp');"
        ),
    );
    let found = found(&Codex, &home.places(".codex"));
    assert_eq!(
        (found.sessions.len(), found.missed.len()),
        (2, 0),
        "{found:?}"
    );
    assert_eq!(found.stores.len(), 1);
    let plain = words(&Codex, session(&found, ID));
    assert_eq!(
        (plain.title.as_deref(), plain.folder.as_deref()),
        (Some("Sweep the hall"), Some("/w/hall"))
    );
    let packed = words(&Codex, session(&found, OTHER));
    assert_eq!(
        (packed.title.as_deref(), packed.folder.as_deref()),
        (Some("Fix the lamp"), Some("/w/lamp"))
    );
}

#[test]
fn a_compressed_codex_session_that_no_list_names_says_itself_what_it_is_about() {
    let home = Home::new("codex-unlisted");
    let meta = json!({ "type": "session_meta", "payload": { "cwd": "/w/hall" } });
    let asked = json!({ "type": "response_item", "payload": { "type": "message", "role": "user", "content": [{ "text": "Sweep the hall" }] } });
    let record = home.write(
        &format!(".codex/archived_sessions/rollout-2026-12-02T03-04-05-{ID}.jsonl.zst"),
        &format!("{meta}\n{asked}\n"),
    );
    let found = found(&Codex, &home.places(".codex"));
    let one = session(&found, ID);
    let said = words(&Codex, one);
    assert_eq!(
        (said.title.as_deref(), said.folder.as_deref()),
        (Some("Sweep the hall"), Some("/w/hall"))
    );
    assert_eq!(Codex.transcript(one), Some(record));
}

#[test]
fn a_codex_session_in_both_forms_is_one_that_is_read_from_the_plain_one() {
    let home = Home::new("codex-both");
    let at = format!(".codex/sessions/2026/12/02/rollout-2026-12-02T03-04-05-{ID}.jsonl");
    let plain = home.write(&at, "{}\n");
    home.write(&format!("{at}.zst"), "{}\n");
    let found = found(&Codex, &home.places(".codex"));
    let one = session(&found, ID);
    assert_eq!((found.sessions.len(), one.paths.len()), (1, 2));
    assert_eq!(one.record, Some(plain));
}

#[test]
fn reading_an_agents_database_leaves_nothing_beside_it() {
    let home = Home::new("untouched");
    let file = home.database(
        ".codex/state_5.sqlite",
        &format!("{THREADS} INSERT INTO threads VALUES ('{ID}', '/w', NULL, 'One');"),
    );
    let folder = file.parent().expect("a parent");
    assert_eq!(names_in(folder), ["state_5.sqlite"]);
    let before = std::fs::metadata(&file)
        .and_then(|of| of.modified())
        .expect("a time");
    found(&Codex, &home.places(".codex"));
    assert_eq!(names_in(folder), ["state_5.sqlite"]);
    let after = std::fs::metadata(&file)
        .and_then(|of| of.modified())
        .expect("a time");
    assert_eq!(before, after);
}

#[test]
fn a_list_in_another_shape_is_told_and_the_sessions_stay() {
    let home = Home::new("codex-changed");
    home.write(
        &format!(".codex/sessions/2027/01/02/rollout-2027-01-02T03-04-05-{ID}.jsonl.zst"),
        "packed",
    );
    home.database(
        ".codex/state_6.sqlite",
        "CREATE TABLE conversations (key TEXT);",
    );
    let found = found(&Codex, &home.places(".codex"));
    assert_eq!(
        (found.sessions.len(), found.missed.len()),
        (1, 1),
        "{found:?}"
    );
}

const FORK: &str = "22222222-2222-4333-8444-555555555555";

/// A home of Codex with a session, one forked from it, and one that is neither, a day each.
fn forked(name: &str, ending: &str) -> Home {
    let home = Home::new(name);
    let goes_on = json!({ "history_base": { "thread_id": ID, "end_ordinal_exclusive": 9 } });
    for (day, id, about) in [
        ("01", ID, json!({})),
        ("02", FORK, goes_on),
        ("03", OTHER, json!({})),
    ] {
        let ending = if id == FORK { ending } else { "jsonl" };
        let line = json!({ "type": "session_meta", "payload": about });
        let at =
            format!(".codex/sessions/2027/01/{day}/rollout-2027-01-{day}T03-04-05-{id}.{ending}");
        home.write(&at, &format!("{line}\n"));
    }
    home
}

fn ties(home: &Home) -> [Option<Tie>; 3] {
    let found = found(&Codex, &home.places(".codex"));
    [ID, FORK, OTHER].map(|id| session(&found, id).tie)
}

const SAID: &str = "CREATE TABLE thread_turns (thread_id TEXT, rollout_ordinal INTEGER);
    CREATE TABLE thread_history_projection_state (thread_id TEXT, next_rollout_ordinal INTEGER);";

#[test]
fn a_codex_session_that_another_goes_on_from_is_tied_to_it() {
    let home = forked("codex-fork", "jsonl");
    home.database(".codex/thread_history_1.sqlite", SAID);
    assert_eq!(ties(&home), [Some(Tie::Continued), None, None]);
}

#[test]
fn a_compressed_codex_session_that_another_goes_on_from_is_tied_to_it_and_asked_of_codex() {
    let home = forked("codex-fork-packed", "jsonl.zst");
    home.database(".codex/thread_history_1.sqlite", SAID);
    assert_eq!(ties(&home), [Some(Tie::Continued), None, None]);
    let found = found(&Codex, &home.places(".codex"));
    assert_eq!(Codex.transcript(session(&found, FORK)), None);
}

#[test]
fn a_damaged_codex_session_that_may_go_on_from_another_ties_the_older_ones() {
    let home = forked("codex-damaged", "jsonl.zst");
    let packed = format!(".codex/sessions/2027/01/02/rollout-2027-01-02T03-04-05-{FORK}.jsonl.zst");
    std::fs::write(home.0.join(packed), "damaged").expect("the file is written");
    let first_turn = |at: u32| format!("{SAID} INSERT INTO thread_turns VALUES ('{FORK}', {at});");
    home.database(".codex/thread_history_1.sqlite", &first_turn(9));
    assert_eq!(ties(&home), [Some(Tie::Untold), None, None]);
    home.database(".codex/thread_history_2.sqlite", &first_turn(1));
    assert_eq!(ties(&home), [None; 3]);
}

#[test]
fn files_with_names_of_another_kind_are_counted_as_unknown() {
    let home = Home::new("renamed");
    home.write(".codex/sessions/2027/01/02/conversation-7.bin", "new");
    home.write(".claude/projects/-w-lamp/seven.jsonl", "{}");
    for (agent, settings) in [
        (&Codex as &dyn AgentSessions, ".codex"),
        (&Claude, ".claude"),
    ] {
        let found = found(agent, &home.places(settings));
        assert_eq!((found.sessions.len(), found.unknown), (0, 1), "{found:?}");
    }
}

#[test]
fn cursor_has_the_sessions_of_its_command_line_and_of_its_editor() {
    let home = Home::new("cursor");
    let chat = format!(".cursor/chats/abc/{ID}");
    home.write(
        &format!("{chat}/meta.json"),
        &json!({ "cwd": "/w/lamp", "updatedAtMs": 1_700_000_000_000_i64 }).to_string(),
    );
    let about = json!({ "name": "Fix the lamp" }).to_string();
    let about = about.bytes().fold(String::new(), |mut digits, byte| {
        write!(digits, "{byte:02x}").expect("text takes more text");
        digits
    });
    home.database(
        &format!("{chat}/store.db"),
        &format!(
            "CREATE TABLE meta (key TEXT, value TEXT); INSERT INTO meta VALUES ('0', '{about}');"
        ),
    );
    home.write(
        &format!(".cursor/projects/w-lamp/agent-transcripts/{ID}/{ID}.txt"),
        "said",
    );
    let listed = json!({ "name": "Sweep the hall", "workspaceIdentifier": { "uri": { "fsPath": "/w/hall" } } });
    let draft = json!({ "isDraft": true });
    let transcript = |id: &str| format!(".cursor/projects/w-hall/agent-transcripts/{id}/{id}.txt");
    home.write(&transcript(FORK), "said to the editor");
    home.database(
        "applications/Cursor/User/globalStorage/state.vscdb",
        &format!("CREATE TABLE composerHeaders (composerId TEXT, lastUpdatedAt INTEGER, value TEXT, isSubagent INTEGER);
            INSERT INTO composerHeaders VALUES ('{OTHER}', 1700000000001, '{listed}', 0);
            INSERT INTO composerHeaders VALUES ('{FORK}', 1, '{listed}', 1);
            INSERT INTO composerHeaders VALUES ('99999999-2222-4333-8444-555555555555', 1, '{draft}', 0);"),
    );
    let found = found(&Cursor, &home.places(".cursor"));
    assert_eq!(
        (found.sessions.len(), found.missed.len()),
        (3, 0),
        "{found:?}"
    );
    assert_eq!(
        [ID, OTHER, FORK].map(|id| session(&found, id).tie),
        [None, Some(Tie::Shared), Some(Tie::Shared)],
        "what the editor has in its database is not in files of its own alone"
    );
    let one = session(&found, ID);
    assert_eq!(one.paths.len(), 2);
    let said = words(&Cursor, one);
    assert_eq!(
        (said.title.as_deref(), said.folder.as_deref()),
        (Some("Fix the lamp"), Some("/w/lamp"))
    );
    let of_editor = session(&found, OTHER);
    assert_eq!(of_editor.paths, Vec::<PathBuf>::new());
    assert_eq!(of_editor.told.title.as_deref(), Some("Sweep the hall"));
    assert_eq!((found.stores.len(), found.stores[0].sessions), (1, 1));
}

#[test]
fn an_antigravity_conversation_has_its_database_and_what_its_agent_wrote() {
    let home = Home::new("antigravity");
    let at = ".gemini/antigravity-cli";
    home.write(&format!("{at}/conversations/{ID}.db"), "said");
    home.write(&format!("{at}/conversations/{OTHER}.db"), "said");
    let asked = json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>\nSweep the hall\n</USER_REQUEST>" });
    home.write(
        &format!("{at}/brain/{OTHER}/.system_generated/logs/transcript.jsonl"),
        &format!("{asked}\n"),
    );
    let list = json!({ "conversations": { ID: { "summary": { "Title": "Fix the lamp", "WorkspaceURIs": ["file:///w/the%20lamp"] } } } });
    home.write(
        &format!("{at}/cache/conversation_metadata.json"),
        &list.to_string(),
    );
    let found = found(&Antigravity, &home.places(".gemini"));
    assert_eq!(found.sessions.len(), 2, "{found:?}");
    let listed = words(&Antigravity, session(&found, ID));
    assert_eq!(
        (listed.title.as_deref(), listed.folder.as_deref()),
        (Some("Fix the lamp"), Some("/w/the lamp"))
    );
    let other = session(&found, OTHER);
    assert_eq!(other.paths.len(), 2);
    assert_eq!(
        words(&Antigravity, other).title.as_deref(),
        Some("Sweep the hall")
    );
}
