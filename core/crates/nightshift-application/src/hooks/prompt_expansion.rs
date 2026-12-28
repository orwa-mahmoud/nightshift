//! The typed-command hook, for a host that fires an event when the owner types a command, before
//! it expands, with the command's name in `command_name` (Claude Code's `UserPromptExpansion`).
//! The owner's own `/nightshift:plan-exit` or `/nightshift:start` closes the plan room; a command
//! the model runs through a tool never reaches it. What the owner typed after the command is their message, kept as the prompt hook
//! keeps one. The command always expands.

use crate::host::hook_io;
use crate::planning::plan_room;

use super::{plan_room_exit_word, plan_room_left_context, Hook};

pub fn run(hook: &Hook) -> u8 {
    if let Some(site) = hook.workspace().and_then(|w| hook.site(&w)) {
        let said = format!("/{} {}", hook.input.command_name, hook.input.command_args);
        super::hear(hook, &site, "prompt-expansion", &said);
    }
    let Some(word) = plan_room_exit_word(&format!("/{}", hook.input.command_name)) else {
        return 0;
    };
    let Some(site) = hook.workspace().and_then(|w| hook.site(&w)) else {
        return 0;
    };
    let whose = plan_room::Whose::Conversation(&hook.input.session_id);
    if plan_room::leave(&site, whose, &format!("typed the {word} command")).is_err() {
        return 0;
    }
    Hook::say(&hook_io::context(
        hook.host,
        "UserPromptExpansion",
        plan_room_left_context(word),
    ));
    0
}
