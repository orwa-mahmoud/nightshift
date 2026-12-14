//! The Claude Code connector: its stream-json conversation over the agent's pipes.

use std::sync::Arc;

use nightshift_domain::attachment::Outgoing;
use nightshift_infra::chat_wire::claude;

use super::{with_env, Agent, Hooks, Launch, Proc, Spawner};

pub(super) struct Claude {
    proc: Arc<Proc>,
}

impl Claude {
    pub(super) fn launch(
        spawner: &Spawner,
        l: &Launch,
        hooks: &Arc<Hooks>,
    ) -> Result<Arc<dyn Agent>, String> {
        let args = claude::arguments(&claude::Launch {
            server: &l.server,
            mcp_url: &l.mcp_url,
            token: &l.token,
            permission_tool: &l.permission_tool,
            wait_ms: l.wait_ms,
            instructions: &l.instructions,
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
        proc.run(
            stdout,
            hooks,
            move |line| {
                let (id, events) = claude::parse_line(line);
                if let Some(id) = id {
                    (h.host_session)(id);
                }
                for e in events {
                    (h.event)(e);
                }
            },
            || {},
        );
        Ok(Arc::new(Self { proc }))
    }
}

impl Agent for Claude {
    fn send(&self, message: &Outgoing) {
        self.proc.write_text(&claude::user_message(message));
    }

    /// Claude Code reads its input as a stream: a message written while a turn runs joins it.
    fn redirects(&self) -> bool {
        true
    }

    fn stop(&self) {
        self.proc.stop();
    }
}
