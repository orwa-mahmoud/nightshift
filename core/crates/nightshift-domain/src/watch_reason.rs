//! Why the watchman last stood down or stood by: the codes it records and what each means.

/// Every code the watchman records, with the words a reader sees.
pub const REASONS: &[(&str, &str)] = &[
    ("completed", "shift completed"),
    ("owner-stop", "owner stop-work order"),
    ("owner-disarm", "shift disarmed - the armed marker is gone"),
    ("stale-pid", "recorded process is stale"),
    (
        "invalid-session",
        "session identity is missing or unreadable",
    ),
    ("exhausted-retry", "revival retries exhausted this wake"),
    (
        "unknown-wedge",
        "session looks wedged without a verified error signature",
    ),
    ("revived", "session revived into its own conversation"),
    ("stand-down", "watchman stood down"),
    (
        "wrong-host",
        "watchman stood down - shift belongs to another host",
    ),
    ("deadline", "quitting time passed"),
    ("clean-session-end", "owner closed the session"),
    (
        "esc-standby",
        "standing by - owner interrupt in the transcript",
    ),
    ("silent-standby", "standing by - session alive and quiet"),
    (
        "non-resumable-session",
        "recorded Codex identity cannot be resumed",
    ),
    ("unreadable-rules", "rules file missing or incomplete"),
    (
        "fresh-fallback",
        "fresh session - punch list is the handover",
    ),
    (
        "unsupported-state",
        "workspace state-version is unsupported",
    ),
    (
        "process-evidence-unavailable",
        "process evidence is unavailable",
    ),
    (
        "clock-out-failed",
        "terminal clock-out failed without releasing the shift",
    ),
    (
        "recovery-scope-unavailable",
        "recorded launch scope cannot be requested on this host",
    ),
    ("api-error", "session stopped on an API error - reviving"),
    ("usage-limit", "waiting for the usage limit to reset"),
    ("signed-out", "waiting for the agent to be signed in again"),
    ("idle-after-limit", "conversation idle after a usage limit"),
    (
        "install-pending",
        "plugin install missing — confirming on the next wake",
    ),
    (
        "core-missing",
        "the updated plugin's core could not be installed - trying again",
    ),
    (
        "install-removed",
        "watchman stood down — no current plugin install",
    ),
    (
        "install-mismatch",
        "watchman stood down — the hooks copy of the plugin cannot be used",
    ),
    (
        "recovery-stuck",
        "unattended revival is stuck — recorded scope cannot be restored",
    ),
    (
        "idle-stuck",
        "idle worker revival is stuck — two recoveries failed",
    ),
];

/// Whether the watchman records `code`.
#[must_use]
pub fn known(code: &str) -> bool {
    REASONS.iter().any(|(c, _)| *c == code)
}

/// What `code` means to a reader.
#[must_use]
pub fn label(code: &str) -> &'static str {
    REASONS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("unknown watchman outcome", |(_, l)| l)
}
