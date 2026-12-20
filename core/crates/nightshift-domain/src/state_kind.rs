//! What a workspace's `state-version` marker says about its state folder, and the refusal a
//! command gives when it cannot act on it.

use crate::layout::LAYOUT_VERSION;

/// How a state folder stands against the version this runtime supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    /// No state folder.
    Absent,
    /// No marker, or an older version.
    Legacy,
    /// The version this runtime writes.
    Current,
    /// A version newer than this runtime knows.
    Future,
    /// A marker that is not one plain decimal line.
    Malformed,
}

impl StateKind {
    /// The kind's name, as status lines and the support bundle print it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            StateKind::Absent => "absent",
            StateKind::Legacy => "legacy",
            StateKind::Current => "current",
            StateKind::Future => "future",
            StateKind::Malformed => "malformed",
        }
    }
}

/// The kind a marker gives: `None` when there is no marker, `Some(None)` when something other
/// than a readable plain file stands there, else its text.
#[must_use]
pub fn classify(marker: Option<Option<&str>>) -> StateKind {
    let Some(marker) = marker else {
        return StateKind::Legacy;
    };
    let Some(text) = marker else {
        return StateKind::Malformed;
    };
    let raw: String = text
        .split('\n')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| *c != '\r')
        .collect();
    let lines = text.split_terminator('\n').count();
    let digits = !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit());
    if !digits || (raw.len() > 1 && raw.starts_with('0')) || raw.len() > 8 || lines > 1 {
        return StateKind::Malformed;
    }
    let v: u32 = raw.parse().unwrap_or(0);
    match v.cmp(&LAYOUT_VERSION) {
        std::cmp::Ordering::Greater => StateKind::Future,
        std::cmp::Ordering::Equal => StateKind::Current,
        std::cmp::Ordering::Less => StateKind::Legacy,
    }
}

/// The diagnostic for a state folder a command will not act on; no paths, no guesses.
#[must_use]
pub fn refuse_message(kind: StateKind) -> String {
    match kind {
        StateKind::Future => format!(
            "Nightshift state-version is newer than this plugin supports (supported: {LAYOUT_VERSION}). Upgrade Nightshift; never rewrite or downgrade the marker."
        ),
        StateKind::Malformed => {
            "Nightshift state-version is malformed. Inspect it only while unarmed; never guess a version.".to_owned()
        }
        _ => "Nightshift state-version is unsupported.".to_owned(),
    }
}

/// What an older layout version keeps where, as Doctor and Start describe it.
#[must_use]
pub fn layout_note(version: &str) -> &'static str {
    match version {
        "0" | "1" => "keeps every state file at the top of .nightshift/",
        "3" => "keeps its shifts under runs/ and its plans as files under staging/plans/",
        _ => "keeps the shift's own files beside the shared ones, not in a shift folder",
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, StateKind};

    #[test]
    fn markers_classify_as_the_shell_classifies_them() {
        for (marker, kind) in [
            (None, StateKind::Legacy),
            (Some(None), StateKind::Malformed),
            (Some(Some("4\n")), StateKind::Current),
            (Some(Some("4\r\n")), StateKind::Current),
            (Some(Some("3\n")), StateKind::Legacy),
            (Some(Some("2\n")), StateKind::Legacy),
            (Some(Some("0\n")), StateKind::Legacy),
            (Some(Some("9\n")), StateKind::Future),
            (Some(Some("04\n")), StateKind::Malformed),
            (Some(Some("4\n\n")), StateKind::Malformed),
            (Some(Some("")), StateKind::Malformed),
            (Some(Some("x\n")), StateKind::Malformed),
            (Some(Some("123456789\n")), StateKind::Malformed),
        ] {
            assert_eq!(classify(marker), kind, "{marker:?}");
        }
    }
}
