//! The Claude Code connector: its stream-json conversation over the agent's pipes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::Event;
use nightshift_infra::chat_wire::claude;

use super::{with_env, Agent, Hooks, Launch, Proc, Spawner};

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
        std::fs::write(&l.instructions_file, &l.instructions).map_err(|e| {
            format!(
                "the session's instructions could not be written to {}: {e}",
                l.instructions_file.display()
            )
        })?;
        let instructions_file = l.instructions_file.display().to_string();
        let args = claude::arguments(&claude::Launch {
            server: &l.server,
            mcp_url: &l.mcp_url,
            token: &l.token,
            permission_tool: &l.permission_tool,
            wait_ms: l.wait_ms,
            instructions_file: &instructions_file,
            model: l.model.as_deref(),
            effort: l.effort.as_deref(),
            resume: l.resume.as_deref(),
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
        proc.run(
            stdout,
            hooks,
            move |line| {
                if claude::conversation_gone(line) {
                    (h.gone)();
                    return;
                }
                let (id, events) = claude::parse_line(line);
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

    fn stop(&self) {
        if self.in_turn.load(Ordering::SeqCst) {
            self.proc.stop_turn(&claude::interrupt());
        } else {
            self.proc.stop();
        }
    }
}
