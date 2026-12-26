//! The Claude Code connector: its stream-json conversation over the agent's pipes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::Event;
use nightshift_infra::chat_wire::claude;
use nightshift_infra::clock::epoch_now;
use nightshift_infra::{allowance, host_adapter};

use super::{lock, with_env, Agent, Hooks, Launch, Proc, Spawner};

/// What the conversation's stream says is left of the subscription, kept for the shift the
/// conversation works. A statement printed before it works one is recorded once it does.
struct Limits {
    cwd: PathBuf,
    /// The last statement no shift took yet, and when it was printed.
    waiting: Mutex<Option<(String, i64)>>,
}

impl Limits {
    fn new(cwd: &Path) -> Self {
        Self {
            cwd: cwd.to_path_buf(),
            waiting: Mutex::new(None),
        }
    }

    fn read(&self, line: &str, session: Option<&str>) {
        let mut waiting = lock(&self.waiting);
        if line.contains(claude::RATE_LIMIT_EVENT) && claude::is_rate_limit(line) {
            *waiting = Some((line.to_owned(), epoch_now()));
        }
        // A reply streams in many small pieces; its whole message comes after them.
        let (Some((said, at)), Some(session)) = (waiting.as_ref(), session) else {
            return;
        };
        if line.contains(claude::PIECE) {
            return;
        }
        let kept = host_adapter::for_host("claude").map_or(Ok(false), |adapter| {
            allowance::observe_chat(&self.cwd, adapter, session, said, *at)
        });
        match kept {
            Ok(true) => *waiting = None,
            Ok(false) => {}
            Err(e) => {
                eprintln!("ns ui: the allowance of chat session {session} was not recorded: {e}");
                *waiting = None;
            }
        }
    }
}

pub(super) struct Claude {
    proc: Arc<Proc>,
    /// A turn is running: a message went in and its result has not come out.
    in_turn: Arc<AtomicBool>,
}

impl Claude {
    pub(super) fn launch(
        spawner: &Spawner,
        l: &Launch,
        hooks: &Arc<Hooks>,
    ) -> Result<Arc<dyn Agent>, String> {
        if let Some(folder) = l.instructions_file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| {
                format!(
                    "the folder for the session's instructions, {}, could not be made: {e}",
                    folder.display()
                )
            })?;
        }
        let private = |what: &str, file: &std::path::Path, text: &str| {
            nightshift_infra::write::replace_private(file, text)
                .map(|()| file.display().to_string())
                .map_err(|e| {
                    format!(
                        "the session's {what} could not be written to {}: {e}",
                        file.display()
                    )
                })
        };
        let instructions_file = private("instructions", &l.instructions_file, &l.instructions)?;
        let tools = claude::Tools {
            server: &l.server,
            url: &l.mcp_url,
            token: &l.token,
            wait_ms: l.wait_ms,
        };
        let mcp_config_file = private(
            "tools",
            &l.instructions_file.with_extension("tools.json"),
            &tools.config(),
        )?;
        let args = claude::arguments(&claude::Launch {
            server: &l.server,
            permission_tool: &l.permission_tool,
            mcp_config_file: &mcp_config_file,
            instructions_file: &instructions_file,
            model: l.model.as_deref(),
            effort: l.effort.as_deref(),
            resume: l.resume.as_deref(),
            plan_mode: l.plan_mode,
            add_dirs: &l
                .read_dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>(),
        });
        let env = with_env(
            l,
            &[(claude::TOOL_IDLE_ENV.to_owned(), l.wait_ms.to_string())],
        );
        let (proc, stdout) = Proc::new(spawner(&l.command, &args, &l.cwd, &env)?);
        let h = Arc::clone(hooks);
        let in_turn = Arc::new(AtomicBool::new(false));
        let (agent, turn) = (Arc::clone(&proc), Arc::clone(&in_turn));
        let limits = Limits::new(&l.cwd);
        proc.run(
            stdout,
            hooks,
            move |line| {
                if claude::conversation_gone(line) {
                    (h.gone)();
                    return;
                }
                if let Some(on) = claude::plan_mode(line) {
                    (h.plan_mode)(on);
                }
                let (id, events) = claude::parse_line(line);
                limits.read(line, id.as_deref());
                if let Some(id) = id {
                    (h.host_session)(id);
                }
                for e in events {
                    if matches!(e, Event::TurnEnd { .. }) {
                        turn.store(false, Ordering::SeqCst);
                        if agent.turn_stopped() {
                            break;
                        }
                    }
                    (h.event)(e);
                }
            },
            || {},
        );
        Ok(Arc::new(Self { proc, in_turn }))
    }
}

impl Agent for Claude {
    fn send(&self, message: &Outgoing) {
        self.in_turn.store(true, Ordering::SeqCst);
        self.proc.write_text(&claude::user_message(message));
    }

    /// Claude Code reads its input as a stream: a message written while a turn runs joins it.
    fn redirects(&self) -> bool {
        true
    }

    fn set_plan_mode(&self, on: bool) {
        self.proc.write(&claude::set_plan_mode(on));
    }

    fn stop(&self) {
        if self.in_turn.load(Ordering::SeqCst) {
            self.proc.stop_turn(&claude::interrupt());
        } else {
            self.proc.stop();
        }
    }
}
