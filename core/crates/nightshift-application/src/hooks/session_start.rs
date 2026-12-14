//! The session-start hook, for a host that fires one with a `source` (Claude Code's
//! `SessionStart`). Only `compact` and `resume` act, and only in the conversation that owns the
//! shift: a `.context-reset` marker for the next clock-out block, so it carries the whole contract
//! again, and one line telling the model to reload the skill, the contract and its receipt.

use std::fmt::Write as _;

use nightshift_domain::state_kind::StateKind;
use nightshift_infra::{active, hook_io, receipts, shift_records, state_dir};

use super::Hook;

pub fn run(hook: &Hook) -> u8 {
    let Some(workspace) = hook.workspace() else {
        return 0;
    };
    if !super::revival() && !super::live_or_planning(&workspace) {
        return 0;
    }
    if matches!(
        state_dir::kind(&workspace),
        StateKind::Malformed | StateKind::Future
    ) {
        return 0;
    }
    let Some(site) = hook.site(&workspace) else {
        return 0;
    };
    if !site.path("armed").is_some_and(|a| a.is_file()) {
        return 0;
    }
    if !matches!(hook.input.source.as_str(), "compact" | "resume") {
        return 0;
    }
    let session = &hook.input.session_id;
    let record = shift_records::session_line(&site, 1);
    if record.is_empty() || session.is_empty() || *session != record {
        return 0;
    }
    if let Some(reset) = site.path("context-reset") {
        if std::fs::symlink_metadata(&reset).is_ok_and(|m| m.file_type().is_symlink()) {
            // A link left in its place would carry the write to wherever it points.
            if let Err(e) = std::fs::remove_file(&reset) {
                eprintln!(
                    "nightshift: the link {} was not removed, so it was not written: {e}",
                    reset.display()
                );
                return 0;
            }
        }
        if let Err(e) = std::fs::write(&reset, "") {
            eprintln!("nightshift: {} was not written: {e}", reset.display());
        }
    }
    let mut line = String::from(
        "nightshift: context was compacted — reload the nightshift skill, the contract in punch-list.md, and the active receipt under receipts/ before continuing.",
    );
    if let Some(item) = active::item(&site) {
        nightshift_domain::put!(
            line,
            " Receipts: one file per item under {}/; the current item is {item} → {}.md.",
            site.name("receipts"),
            receipts::base(&site, &item, None)
        );
    }
    Hook::say(&hook_io::context(hook.host, "SessionStart", &line));
    0
}
