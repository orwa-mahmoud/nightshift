//! Where a host keeps the record of the conversation a shell call runs in, and how big that record
//! says the conversation has grown. A shell call gets no hook payload, so the record is found from
//! the conversation's id, which the host puts in the shell's environment. A shift keeps how big the
//! conversation was when Start checked it, for its morning page.

use crate::system::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::codex_rollout::{is_of, KEEPS};
use nightshift_domain::conversation_size::{self as domain, ConversationSize};

use crate::host::observed;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::growing_file;
use crate::shift::shift_records;
use crate::system::agent_records;

/// The file in a shift's usage folder that keeps what the conversation held when Start checked the
/// shift: its tokens, a tab, and the conversation's id.
pub(crate) const AT_START: &str = "conversation-at-start";

/// Keep that the conversation `session` held `tokens` tokens when Start checked the shift of `site`.
///
/// # Errors
/// The layout has no usage folder, or the file could not be written.
pub fn keep_at_start(site: &Site, session: &str, tokens: u64) -> io::Result<()> {
    let dir = usage::dir(site).ok_or_else(|| io::Error::other("no usage folder"))?;
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(AT_START), format!("{tokens}\t{session}\n"))
}

/// Whether the size kept at start is all that the usage folder `folder` holds. Start keeps it before
/// the shift takes any reading, so such a folder holds no readings yet.
#[must_use]
pub fn is_alone_in(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|entries| {
        let names: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        matches!(names.as_slice(), [only] if only == AT_START)
    })
}

/// The tokens and the conversation kept in the usage folder `usage` when Start checked the shift.
fn kept_at_start(usage: &Path) -> Option<(String, String)> {
    let kept = fs::read_to_string(usage.join(AT_START)).ok()?;
    let (tokens, session) = kept.trim_end().split_once('\t')?;
    (!session.is_empty()).then(|| (tokens.to_owned(), session.to_owned()))
}

/// How many tokens the conversation that works the shift of `site` held when Start checked it.
/// `None` when nothing was kept, or a session of its own works the shift.
#[must_use]
pub fn at_start(site: &Site) -> Option<u64> {
    let (tokens, session) = kept_at_start(&usage::dir(site)?)?;
    let tokens = tokens.parse().ok()?;
    (session == shift_records::session_line(site, 1)).then_some(tokens)
}

/// The conversation whose size the usage folder `usage` kept when Start checked the shift.
#[must_use]
pub fn kept_session(usage: &Path) -> Option<String> {
    kept_at_start(usage).map(|(_, session)| session)
}

/// The size of the Claude Code conversation `session`, from its transcript in one of the project
/// folders under the configuration folder `config`. A conversation that moved between folders
/// leaves a copy in each, and the host writes only one: the one modified last is read. `None`
/// when no transcript of it is there, no call in it counted what it read, or none did since the host
/// last compacted the conversation.
#[must_use]
pub fn claude(config: &Path, session: &str) -> Option<ConversationSize> {
    let transcript = claude_transcript(config, session)?;
    growing_file::last_to_first(&transcript, |lines| domain::claude(lines)).ok()?
}

/// Where Claude Code, whose configuration folder is `config`, records the conversation `session`:
/// the copy written last, when it moved between folders.
pub(crate) fn claude_transcript(config: &Path, session: &str) -> Option<PathBuf> {
    if !observed::named(session) {
        return None;
    }
    let name = format!("{session}.jsonl");
    fs::read_dir(config.join("projects"))
        .ok()?
        .filter_map(Result::ok)
        .map(|folder| folder.path().join(&name))
        .filter(|path| is_plain_file(path))
        .max_by_key(|path| fs::metadata(path).and_then(|m| m.modified()).ok())
}

/// The size of the Codex conversation `thread`, from its rollout under the Codex home `home`.
/// `None` when no rollout of it is there, none of its lines carries a call's usage, or its last
/// count is one the host made up.
#[must_use]
pub fn codex(home: &Path, thread: &str) -> Option<ConversationSize> {
    let rollout = codex_rollout(home, thread)?;
    growing_file::first_to_last(&rollout, |lines| domain::codex(lines)).unwrap_or_else(|e| {
        eprintln!("ns: {} cannot be read: {e}", rollout.display());
        None
    })
}

/// Where Codex, whose folder is `home`, records the conversation `thread`, packed or not.
pub(crate) fn codex_rollout(home: &Path, thread: &str) -> Option<PathBuf> {
    if !observed::named(thread) {
        return None;
    }
    KEEPS
        .iter()
        .find_map(|folder| rollout_of(&home.join(folder), thread))
}

/// The rollout of `thread` under `dir`, in whatever day folder it is; a link is not one.
fn rollout_of(dir: &Path, thread: &str) -> Option<PathBuf> {
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_named_rollout = is_of(&name, thread);
            if entry
                .file_type()
                .is_ok_and(nightshift_domain::ports::files::Kind::is_dir)
            {
                folders.push(path);
            } else if is_named_rollout && is_plain_file(&path) {
                return Some(agent_records::kept(&path));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use nightshift_domain::conversation_size::ConversationSize;
    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::{claude, codex};

    const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";

    /// One of the repository's own host records, from its fixture folder `folder`: `conversation`
    /// holds the conversations these tests read, `usage` the shared usage readings.
    fn record(folder: &str, name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures")
            .join(folder)
            .join(name);
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()))
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ns-conversation-size-{}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("a folder");
        dir
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("its folder");
        fs::write(path, text).expect("the record is written");
    }

    #[test]
    fn a_claude_conversation_is_read_from_its_transcript_in_any_project_folder() {
        let config = folder("claude");
        let conversations = [
            ("-w-aa-payroll", "4444"),
            ("-w-bank-import", SESSION),
            ("-w-zz-audit", "3333"),
        ];
        for (project, session) in conversations {
            put(
                &config.join(format!("projects/{project}/{session}.jsonl")),
                &record("conversation", "claude-conversation.jsonl"),
            );
        }
        for (project, session) in conversations {
            assert_eq!(
                claude(&config, session).map(|size| size.tokens),
                Some(195_478),
                "the conversation in {project} is found, whichever folder the listing gives first"
            );
        }
        assert_eq!(
            claude(&config, SESSION),
            Some(ConversationSize {
                tokens: 195_478,
                model: "claude-opus-5-5".to_owned(),
                effort: "high".to_owned(),
            }),
            "the last call of the fixture: input 2 + cache written 560 + cache read 194916"
        );
        assert_eq!(
            claude(&config, "2222"),
            None,
            "a session with no transcript"
        );
        assert_eq!(
            claude(&config, "../-w-aa-payroll/4444"),
            None,
            "an id that is not a file name names no record, though the path it spells holds one"
        );
        assert_eq!(claude(&config, ""), None, "no session, no record");
    }

    /// A transcript that is a link to a file elsewhere is not read.
    #[cfg(unix)]
    #[test]
    fn a_linked_transcript_is_not_read() {
        let config = folder("claude-linked");
        let elsewhere = config.join("elsewhere.jsonl");
        put(
            &elsewhere,
            &record("conversation", "claude-conversation.jsonl"),
        );
        let linked = config.join(format!("projects/-w-bank-import/{SESSION}.jsonl"));
        fs::create_dir_all(linked.parent().expect("a file has a folder")).expect("its folder");
        std::os::unix::fs::symlink(&elsewhere, &linked).expect("the link");
        assert_eq!(claude(&config, SESSION), None, "a link names no record");
    }

    /// A rollout that is a link to a file elsewhere is not read, as a linked transcript is not.
    #[cfg(unix)]
    #[test]
    fn a_linked_rollout_is_not_read() {
        let home = folder("codex-linked");
        let thread = "019b2c3d-4e5f-7a8b-9c0d-1e2f3a4b5c6d";
        let elsewhere = home.join("elsewhere.jsonl");
        put(
            &elsewhere,
            &record("conversation", "codex-conversation.jsonl"),
        );
        let linked = home.join(format!(
            "sessions/2026/12/20/rollout-2026-12-20T09-00-00-{thread}.jsonl"
        ));
        fs::create_dir_all(linked.parent().expect("a file has a folder")).expect("its folder");
        std::os::unix::fs::symlink(&elsewhere, &linked).expect("the link");
        assert_eq!(codex(&home, thread), None, "a link names no record");
    }

    /// A conversation that moved between project folders leaves a copy of its transcript in each;
    /// the host goes on writing only one of them.
    #[test]
    fn a_conversation_with_a_copy_in_two_project_folders_is_read_from_the_one_written_last() {
        let whole = record("conversation", "claude-conversation.jsonl");
        // The copy left behind ends at the conversation's first call: 3 + 1200 + 150000 tokens.
        let left_behind = whole.lines().take(2).collect::<Vec<_>>().join("\n") + "\n";
        let now = std::time::SystemTime::now();
        let hour_ago = now - std::time::Duration::from_secs(3_600);
        for (name, written_last) in [("claude-copies-a", "-w-aa"), ("claude-copies-z", "-w-zz")] {
            let config = folder(name);
            for project in ["-w-aa", "-w-zz"] {
                let copy = config.join(format!("projects/{project}/{SESSION}.jsonl"));
                let (text, when) = if project == written_last {
                    (whole.as_str(), now)
                } else {
                    (left_behind.as_str(), hour_ago)
                };
                put(&copy, text);
                fs::File::options()
                    .write(true)
                    .open(&copy)
                    .and_then(|f| f.set_modified(when))
                    .expect("the copy's time is set");
            }
            assert_eq!(
                claude(&config, SESSION).map(|size| size.tokens),
                Some(195_478),
                "the copy in {written_last}, written last, is the conversation as it is now"
            );
        }
    }

    #[test]
    fn a_codex_conversation_is_read_from_its_rollout_in_any_day_folder() {
        let home = folder("codex");
        let thread = "019b2c3d-4e5f-7a8b-9c0d-1e2f3a4b5c6d";
        // A rollout of the shared usage fixtures' shape: a running total alone.
        put(
            &home.join("sessions/2026/12/19/rollout-2026-12-19T08-00-00-1111.jsonl"),
            &record("usage", "codex-turn-model.jsonl"),
        );
        // Hand-written to the shape of upstream Codex's `TokenUsageInfo`: each of its counts
        // records the last call's own usage beside the running total.
        put(
            &home.join(format!(
                "sessions/2026/12/20/rollout-2026-12-20T09-00-00-{thread}.jsonl"
            )),
            &record("conversation", "codex-conversation.jsonl"),
        );
        assert_eq!(
            codex(&home, thread),
            Some(ConversationSize {
                tokens: 12_500,
                model: "gpt-5.5".to_owned(),
                effort: "high".to_owned(),
            }),
            "the fixture's last call: input 12500, which holds the cache it read and wrote"
        );
        assert_eq!(
            codex(&home, "1111"),
            None,
            "a rollout that records no last call gives no reading"
        );
        assert_eq!(codex(&home, "2222"), None, "a thread with no rollout");
        put(
            &home.join("sessions/2026/12/20/rollout-2026-12-20T10-00-00-.jsonl"),
            &record("conversation", "codex-conversation.jsonl"),
        );
        assert_eq!(
            codex(&home, ""),
            None,
            "no thread, no record, though a rollout's name ends as an empty id's would"
        );
    }

    /// Codex packs an old rollout, in the folder it is in or among the archived ones, and unpacks it
    /// when the conversation goes on.
    #[test]
    fn a_packed_codex_conversation_is_read_until_it_goes_on_in_its_plain_form() {
        let home = folder("codex-packed");
        let thread = "019b2c3d-4e5f-7a8b-9c0d-1e2f3a4b5c6d";
        let whole = record("conversation", "codex-conversation.jsonl");
        let plain = home.join(format!(
            "archived_sessions/rollout-2026-12-20T09-00-00-{thread}.jsonl"
        ));
        let packed = plain.with_extension("jsonl.zst");
        put(&packed, "");
        fs::write(
            &packed,
            compress_to_vec(whole.as_bytes(), CompressionLevel::Fastest),
        )
        .expect("the packed record is written");
        let tokens = || codex(&home, thread).map(|size| size.tokens);
        assert_eq!(tokens(), Some(12_500));
        put(&plain, &whole.replace("12500", "13500"));
        assert_eq!(tokens(), Some(13_500), "the plain one is newer");
    }
}
