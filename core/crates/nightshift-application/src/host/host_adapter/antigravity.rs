//! Antigravity at hook time.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::allowance::{self as said, Reading};
use nightshift_domain::control_room::Conversation;

use super::{cli, Held, HostAdapter, Places};
use crate::crew::worker::{Ask, Refused};
use crate::host::accounts::Settings;
use crate::project::site::Site;
use crate::rules::verdicts::Verdicts;

/// The folder the CLI keeps its conversations in.
const CONVERSATIONS: &str = "conversations";

/// Antigravity.
pub struct Antigravity;

impl HostAdapter for Antigravity {
    fn name(&self) -> &'static str {
        "antigravity"
    }

    /// The one folder Antigravity installs a plugin into, under its plugins folder.
    fn install_places(&self, at: &Settings) -> Places {
        let base = at
            .home
            .join(crate::host::hosts::field(self.name(), "PLUGIN_DIR").unwrap_or_default());
        Places {
            candidates: vec![base.join("nightshift")],
            inspected: base.holds_folder() || crate::host::cli::found(self.name()).path.is_none(),
            verify: "Run `agy plugin list` and look for nightshift.".to_owned(),
        }
    }

    /// The CLI keeps the conversation it holds open, in a file named by it.
    fn held_by(&self, _at: &Settings, agent: &Held<'_>) -> Vec<Conversation> {
        let named = |path: &Path| {
            let is_kept = path.parent()?.file_name()? == CONVERSATIONS;
            let id = path.file_stem()?.to_str()?;
            (is_kept && path.extension()? == "db").then(|| id.to_owned())
        };
        agent
            .open_records(named)
            .into_iter()
            .map(|(id, record)| agent.conversation(self.name(), id, record))
            .collect()
    }

    fn worker_command(&self, _site: &Site, ask: &Ask) -> Result<(Vec<String>, String), Refused> {
        if ask.scope != "host-default" {
            return Err(Refused::NoCommand(String::new()));
        }
        // With a prompt on its standard input and no flag that names one, `agy` answers it and exits.
        let argv = vec![
            cli(self.name()),
            "--add-dir".to_owned(),
            ask.project.display().to_string(),
        ];
        Ok((argv, String::new()))
    }

    fn permissions(&self, _site: &Site, _target: &Path, v: &mut Verdicts) -> bool {
        v.warn("permissions Antigravity asks before tools its policy does not allow; a prompt mid-shift waits for the owner, and a headless revival (agy -p) answers none - allow the commands the shift needs in Antigravity's settings");
        true
    }

    /// Antigravity prints a refusal as its last words, and nothing while it is served. It names
    /// the account only by email, so the account stays unknown.
    fn allowance(&self, record: &Path, _limited: &[Reading]) -> Vec<Reading> {
        crate::host::allowance::last_line(record)
            .and_then(|(line, at)| said::antigravity(&line, at))
            .into_iter()
            .collect()
    }

    /// Cancelling the turn in the agent panel sends `USER_CANCELED`.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "USER_CANCELED"
    }
}
