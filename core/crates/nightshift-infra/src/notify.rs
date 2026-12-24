//! The owner's own command that tells them about a shift: that it ended, or that it needs them.

use std::process::Stdio;
use std::sync::mpsc;
use std::time::Duration;

/// How long the shift waits to learn how the command ended.
const WAIT: Duration = Duration::from_secs(20);

/// Run the owner's notify `command` with `summary`, and say in one line what went wrong with it.
/// Its output stays discarded, since it may carry a token; its status is the record. One that does
/// not end, such as a dialog that waits for a click, goes on by itself and holds nothing up.
#[must_use]
pub fn ring(command: &str, summary: &str) -> Option<String> {
    ring_within(command, summary, WAIT)
}

fn ring_within(command: &str, summary: &str, limit: Duration) -> Option<String> {
    let started = crate::process::owner_command(command, &[summary])
        .env("NIGHTSHIFT_SUMMARY", summary)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(e) => return Some(format!("notifyCommand did not run: {e}")),
    };
    let (tell, ended) = mpsc::channel();
    std::thread::spawn(move || {
        // Nobody listens any more once the wait is over.
        let _ = tell.send(child.wait());
    });
    match ended.recv_timeout(limit) {
        Ok(Ok(status)) if status.success() => None,
        Ok(Ok(status)) => Some(format!(
            "notifyCommand exited {}",
            status.code().unwrap_or(-1)
        )),
        Ok(Err(e)) => Some(format!("notifyCommand did not run: {e}")),
        Err(_) => Some(format!(
            "notifyCommand still runs after {}s, and nothing waits for it",
            limit.as_secs()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::ring_within;
    use std::time::{Duration, Instant};

    #[test]
    fn a_command_that_does_not_end_holds_nothing_up() {
        let asked = Instant::now();
        let said = ring_within("sleep 30", "the shift ended", Duration::from_secs(1));
        assert!(asked.elapsed() < Duration::from_secs(20));
        assert!(said.is_some_and(|line| line.contains("still runs")));
    }
}
