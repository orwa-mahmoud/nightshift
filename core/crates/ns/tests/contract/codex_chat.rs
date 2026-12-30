//! The watchman of a shift worked in Codex: the owner's own chat is woken where it is open, resumed
//! where it is closed, and only when neither brings it back does another session go on with the
//! shift, which the owner is told, in the log, in a notice, and in their chat when they write there.

#![cfg(unix)]

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::{symlink, PermissionsExt as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use nightshift_application::system::clock::epoch_now;

use crate::support::{
    copy_tree, native_hook, native_watchman, plugin_root, set_modified, Fixture, HookCall,
    WatchCall,
};

const CHAT: &str = "0e6b6f0e-1111-4222-8333-444455556666";
const OTHER: &str = "0e6b6f0e-7777-4222-8333-444455556666";
const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix it.** <!-- id: aa11 -->\n- [ ] **2. Then this.** <!-- id: bb22 -->\n";

/// Codex: a message queued for a chat begins a turn that uses a tool while `$HOME/answers` is there,
/// and waits otherwise; the app server lists and deletes what waits; a chat with `$HOME/held` is
/// refused to `exec resume`, a launch with `$HOME/limited` meets the usage limit, and any other works
/// off the first item in a session it names.
const CODEX: &str = r#"#!/bin/sh
echo "$*" | cut -c1-200 | head -1 >> "$HOME/calls"
worked() {
  printf '%s\n' '{"payload":{"type":"task_started"}}' '{"payload":{"type":"function_call_output"}}' >> "$1"
}
case "$1" in
  queue)
    printf '%s' "$5" > "$HOME/said"
    if [ -e "$HOME/answers" ]; then worked "$CODEX_HOME/sessions/rollout-1-$3.jsonl"
    else printf '%s' "$5" > "$HOME/waiting"; fi ;;
  app-server)
    while read -r line; do
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      case "$line" in
        *queue/list*)
          data=
          if [ -e "$HOME/waiting" ]; then
            text=$(sed 's/\\/\\\\/g; s/"/\\"/g' "$HOME/waiting")
            data="{\"id\":\"q1\",\"input\":[{\"type\":\"text\",\"text\":\"$text\"}]}"
          fi
          echo "{\"id\":$id,\"result\":{\"data\":[$data],\"nextCursor\":null}}" ;;
        *queue/delete*) rm "$HOME/waiting"; echo "{\"id\":$id,\"result\":{\"deleted\":true}}" ;;
        *'"id"'*) echo "{\"id\":$id,\"result\":{}}" ;;
      esac
    done ;;
  exec)
    cat > /dev/null
    if [ "$2" = resume ] && [ -e "$HOME/held" ]; then
      echo "Error: thread/resume failed: the thread already has an active writer" >&2
      exit 1
    fi
    if [ -e "$HOME/limited" ]; then
      echo "ERROR: You’ve hit your usage limit. Try again at 9:45 PM." >&2
      printf 'tokens used\n37,705\n' >&2
      exit 1
    fi
    new=0e6b6f0e-7777-4222-8333-444455556666
    [ "$2" = resume ] && new=0e6b6f0e-1111-4222-8333-444455556666
    echo "session id: $new"
    worked "$CODEX_HOME/sessions/rollout-1-$new.jsonl"
    sed -i.old 's/^- \[ \]\(.*aa11\)/- [x]\1/' "$LIST" ;;
esac
"#;

fn write(at: &std::path::Path, text: &str) {
    fs::create_dir_all(at.parent().expect("its folder")).expect("the folder is made");
    crate::support::write_record(at, text).expect("the file is written");
}

/// A project whose armed shift `night` is worked in the Codex chat [`CHAT`], which ended its turn.
struct Night {
    f: Fixture,
    /// The lock Codex holds while the chat is open in it.
    _open: Option<File>,
}

impl Night {
    fn new(name: &str, is_open: bool) -> Self {
        let f = Fixture::new(name);
        let ended = epoch_now() - 3600;
        f.file("state-version", "5\n");
        f.file("rules.json", RULES);
        f.file("runtime/work-mode", "artifact\n");
        f.file("shifts/night/punch-list.md", LIST);
        f.file("shifts/night/runtime/.shift-armed", "");
        let n = Self { f, _open: None };
        let rollout = n.home(&format!(".codex/sessions/rollout-1-{CHAT}.jsonl"));
        write(
            &rollout,
            &format!(
                "{{\"payload\":{{\"type\":\"task_started\"}}}}\n{{\"payload\":{{\"type\":\"task_complete\",\"error\":null,\"completed_at\":{ended}}}}}\n"
            ),
        );
        n.f.file(
            "shifts/night/runtime/.shift-session",
            &format!("{CHAT}\n{}\n\n\ncodex\n", rollout.display()),
        );
        n.f.file(
            "shifts/night/runtime/.shift-pulse",
            &format!("1000000000 {CHAT}\n"),
        );
        let program = n.home("bin/codex");
        write(&program, CODEX);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("it runs");
        let lock = n.home(&format!(".codex/thread-writer-locks/{CHAT}.lock"));
        write(&lock, "");
        let open = is_open.then(|| {
            let held = File::open(&lock).expect("the lock file opens");
            held.lock().expect("Codex holds it");
            held
        });
        Self { _open: open, ..n }
    }

    fn home(&self, rel: &str) -> PathBuf {
        self.f.project.join(".home").join(rel)
    }

    fn text(&self, rel: &str) -> String {
        crate::support::read_record(self.f.project.join(".nightshift/shifts/night").join(rel))
            .unwrap_or_default()
    }

    fn log(&self) -> String {
        self.text("runtime/shift-log.md")
    }

    fn calls(&self) -> String {
        crate::support::read_record(self.home("calls")).unwrap_or_default()
    }

    fn session(&self) -> Vec<String> {
        let record = self.text("runtime/.shift-session");
        record.lines().map(str::to_owned).collect()
    }

    fn env(&self) -> Vec<(String, String)> {
        let path = std::env::var("PATH").unwrap_or_default();
        [
            ("PATH", format!("{}:{path}", self.home("bin").display())),
            ("HOME", self.home("").display().to_string()),
            ("CODEX_HOME", self.home(".codex").display().to_string()),
            ("NIGHTSHIFT_WAKE_WITHIN", "2".to_owned()),
            (
                "LIST",
                self.f
                    .project
                    .join(".nightshift/shifts/night/items/01-fix-it-aa11.md")
                    .display()
                    .to_string(),
            ),
        ]
        .map(|(k, v)| (k.to_owned(), v))
        .to_vec()
    }

    /// One look of the watchman.
    fn watch(&self) {
        let inbox = self.f.project.join(".nightshift/shifts/night/inbox");
        fs::create_dir_all(inbox).expect("the inbox is made");
        let env = self.env();
        let call = WatchCall {
            host: "codex",
            args: &["--shift", "night", "--max-wakes", "1"],
            env: &env,
        };
        let (_, err, code) = native_watchman(&self.f, &call);
        assert_eq!(code, 7, "{err}\n{}", self.log());
    }

    /// What Codex hands a message in the owner's chat besides.
    fn told(&self, prompt: &str) -> String {
        let payload = format!(
            r#"{{"session_id":"{CHAT}","hook_event_name":"UserPromptSubmit","prompt":"{prompt}","cwd":"<project>"}}"#
        );
        let call = HookCall {
            host: "codex",
            hook: "prompt-submit",
            payload: &payload,
            env: &|_| self.env(),
        };
        native_hook(&self.f, &call).0
    }
}

#[test]
fn a_shift_whose_chat_is_open_goes_on_in_that_chat() {
    let n = Night::new("codex-open", true);
    write(&n.home("answers"), "");
    n.watch();
    assert!(!n.calls().contains("exec"), "{}", n.calls());
    assert!(
        n.log().contains("its chat was woken in Codex and goes on"),
        "{}",
        n.log()
    );
    assert_eq!(n.session()[0], CHAT);
}

#[test]
fn a_shift_whose_chat_is_closed_is_resumed_in_that_chat() {
    let n = Night::new("codex-closed", false);
    n.watch();
    assert!(!n.calls().contains("queue"), "{}", n.calls());
    assert!(n.calls().contains("exec resume"), "{}", n.calls());
    assert!(
        n.log().contains(&format!("codex resume {CHAT}")),
        "{}",
        n.log()
    );
    assert_eq!(n.session()[0], CHAT);
}

#[test]
fn a_usage_limit_is_told_as_the_reason_a_chat_could_not_be_resumed() {
    let n = Night::new("codex-limited", false);
    write(&n.home("limited"), "");
    n.watch();
    let log = n.log();
    assert!(
        log.contains(&format!(
            "the chat {CHAT} could not be resumed: a usage limit"
        )),
        "{log}"
    );
    assert!(!log.contains("37,705"), "{log}");
}

/// A `codex` that works in the project with `command` as its command until it is stopped.
fn codex_in_project(n: &Night, command: &str) -> Child {
    let program = n.home("running/codex");
    fs::create_dir_all(n.home("running")).expect("its folder");
    symlink("/bin/sh", &program).expect("a program named codex");
    let mut running = Command::new(&program)
        .args(["-c", "echo;read\tline", command])
        .current_dir(&n.f.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("it starts");
    let said = running.stdout.take().expect("what it prints");
    BufReader::new(said)
        .read_line(&mut String::new())
        .expect("it runs");
    running
}

#[test]
fn a_codex_service_in_the_project_does_not_keep_the_shift_from_going_on() {
    for (command, goes_on) in [("app-server", true), ("exec-server", true), ("exec", false)] {
        let n = Night::new(&format!("codex-beside-{command}"), false);
        let mut running = codex_in_project(&n, command);
        n.watch();
        running.kill().expect("it is stopped");
        running.wait().expect("it ended");
        assert_eq!(n.calls().contains("exec resume"), goes_on, "{}", n.log());
    }
}

#[test]
fn a_chat_that_cannot_be_brought_back_gives_the_shift_to_another_session_and_the_owner_is_told() {
    let n = Night::new("codex-silent", true);
    write(&n.home("held"), "");
    n.watch();
    // Nothing waits in the chat to start a second worker later.
    assert!(n.calls().contains("queue"), "{}", n.calls());
    assert!(!n.home("waiting").exists());
    let log = n.log();
    assert!(log.contains("already has an active writer"), "{log}");
    assert!(log.contains(&format!("codex resume {OTHER}")), "{log}");
    assert!(!log.contains(&format!("codex resume {CHAT}")), "{log}");
    let notice = n.text("inbox/parking-lot.md");
    assert!(
        notice.contains(&format!("codex resume {OTHER}")),
        "{notice}"
    );
    assert!(notice.contains("already has an active writer"), "{notice}");
    let session = n.session();
    assert_eq!((session[0].as_str(), session[5].as_str()), (OTHER, CHAT));

    let told = n.told("how is it going?");
    assert!(told.contains(OTHER), "{told}");
    assert_eq!(n.session()[0], OTHER, "the other session keeps the shift");

    // The session stops too: the owner's own chat, which answers again, comes first.
    fs::remove_file(n.home("calls")).expect("the calls so far");
    write(&n.home("answers"), "");
    let rollout = n.home(&format!(".codex/sessions/rollout-1-{OTHER}.jsonl"));
    set_modified(&rollout, std::time::SystemTime::UNIX_EPOCH);
    n.watch();
    assert!(!n.calls().contains("exec"), "{}", n.calls());
    assert_eq!(n.session()[0], CHAT);
    assert_eq!(n.told("and now?"), "", "the chat has the shift again");
}

#[test]
fn an_agent_that_ends_wakes_the_chat_that_waited_for_it() {
    let n = Night::new("codex-agent-ends", true);
    write(&n.home("answers"), "");
    // The chat's last call was a moment ago: it is no dead session.
    n.f.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("{} {CHAT}\n", epoch_now()),
    );
    let agent = "shifts/night/agents/builder-aa11/runtime";
    n.f.file(&format!("{agent}/agent"), "parent=night\nitem=aa11\n");
    let result = format!("{agent}/worker-result");
    n.f.file(
        &result,
        "host=cursor\nstarted=2026-12-26 00:31:20 (UTC+04:00)\nexit=0\n",
    );
    let a_minute_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    set_modified(&n.f.project.join(".nightshift").join(result), a_minute_ago);
    n.watch();
    let said = crate::support::read_record(n.home("said")).unwrap_or_default();
    assert!(said.contains("Builder of item aa11 finished"), "{said}");
    assert!(!n.calls().contains("exec"), "{}", n.calls());
    assert!(n.log().contains("goes on"), "{}", n.log());

    // The chat ends its turn: it has heard of that end.
    let rollout = n.home(&format!(".codex/sessions/rollout-1-{CHAT}.jsonl"));
    let turns = crate::support::read_record(&rollout).expect("the rollout");
    let ended = epoch_now();
    write(
        &rollout,
        &format!("{turns}{{\"payload\":{{\"type\":\"task_complete\",\"error\":null,\"completed_at\":{ended}}}}}\n"),
    );
    fs::remove_file(n.home("said")).expect("what was said");
    n.watch();
    assert!(!n.home("said").exists(), "{}", n.calls());
}

/// Codex runs a plugin's hooks only while its files are the ones the owner trusted, so a session the
/// watchman starts after an update works without them until the owner trusts them again.
#[test]
fn the_owner_is_told_that_codex_holds_the_hooks_of_an_updated_plugin() {
    let n = Night::new("codex-held", false);
    let copy = n.home(".codex/plugins/cache/nightshift/nightshift/new");
    copy_tree(&plugin_root(), &copy, &|_| false);
    write(
        &copy.join("runtime/core-locations"),
        concat!(env!("CARGO_BIN_EXE_ns"), "\n"),
    );
    write(
        &n.home(".codex/config.toml"),
        "[plugins.\"nightshift@nightshift\"]\nenabled = true\n[hooks.state.\"nightshift@nightshift:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_content_hash = \"sha256:before\"\n",
    );
    n.watch();
    n.watch();
    let notices = fs::read_dir(n.f.project.join(".nightshift/shifts/night/inbox/decisions"))
        .expect("the notices")
        .filter_map(|e| crate::support::read_record(e.ok()?.path()).ok())
        .filter(|t| t.contains("The plugin changed since its hooks were last allowed"))
        .count();
    assert_eq!(notices, 1, "{}", n.log());
}
