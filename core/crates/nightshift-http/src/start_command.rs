//! The command that starts this app again, which its page shows a person once the app has stopped.

use nightshift_application::installed::plugin;

use crate::{Own, DEFAULT_PORT};

/// The variable by which a program that starts `ns ui` for a person, such as the npm package's
/// command, says what they type to run it.
const STARTED_BY_ENV: &str = "NIGHTSHIFT_APP_START_COMMAND";

/// What a person types to start this app again, on the port its open pages wait at.
pub fn again(server: Own, port: u16) -> String {
    let started_by = nightshift_application::system::env::var(STARTED_BY_ENV)
        .ok()
        .filter(|c| !c.trim().is_empty());
    let program = started_by
        .unwrap_or_else(|| format!("{} ui", plugin::ns_command(plugin::root().as_deref())));
    command(&program, server, port)
}

fn command(program: &str, server: Own, port: u16) -> String {
    let own = match server {
        Own::Shared => "",
        Own::Isolated => " --isolated",
        Own::IsolatedWithSchedules => " --schedules",
    };
    let at = if port == DEFAULT_PORT {
        String::new()
    } else {
        format!(" --port {port}")
    };
    format!("{program}{own}{at}")
}

#[cfg(test)]
mod tests {
    use super::command;
    use crate::{Own, DEFAULT_PORT};

    #[test]
    fn the_command_brings_the_same_app_back_where_its_pages_wait() {
        assert_eq!(
            command("npx nightshift-agents", Own::Shared, DEFAULT_PORT),
            "npx nightshift-agents"
        );
        assert_eq!(command("ns ui", Own::Shared, 4107), "ns ui --port 4107");
        assert_eq!(
            command("ns ui", Own::Isolated, 4177),
            "ns ui --isolated --port 4177"
        );
    }
}
