//! The prompt hook. The owner's own exit command closes the plan room: a prompt whose first word
//! is `nightshift:plan-exit` or `nightshift:start` (after `/` or `$`). While the room binds this
//! conversation, every other owner message carries one line reminding the model that it is
//! planning, not building. The owner's latest message is kept for an hour as the proof of a change of
//! an armed shift they ask for. When signing is on, a yes to a shown act is heard here too, with no
//! shift armed. When a background process works the shift in this conversation, the
//! message hands the shift to the person and ends that process. A prompt begins a turn, so no call of the last one is under way. On a host whose adapter knows conversations the shift moved away from,
//! the first typed message there is turned back with a pointer, unless it asks the shift to stop.

use std::path::Path;

use crate::host::hook_io;
use crate::host::hosts;
use crate::host::open_calls::Over;
use crate::host::pulse;
use crate::host::turn;
use crate::planning::plan_room;
use crate::planning::plan_room::Whose;
use crate::project::site::Site;
use crate::project::state_dir;
use crate::shift::closing;
use crate::shift::handover::{self, HandedOver};
use crate::shift::punch_file;
use crate::system::fs::OnDisk as _;
use crate::verbs::stop_shift;

use super::{plan_room_exit_word, plan_room_left_context, Hook};

/// The line each owner message carries while the room binds the conversation.
fn reminder(host: &str, site: &crate::project::site::Site) -> String {
    format!(
        "nightshift: the plan room is open in this conversation. Explore, research and plan freely; write only the plan, into {}. Build nothing: no edits to the project and no commits. The owner leaves with {}, or approves the plan and types {}.",
        plan_room::place_name(site),
        hosts::typed_skill(host, "plan-exit"),
        hosts::typed_skill(host, "start")
    )
}

/// What the conversation is told when a person's message takes the shift back from the process that
/// worked it in the background: the person first, then what that process left.
fn handed_over(site: &crate::project::site::Site, over: &HandedOver) -> String {
    let what = if over.revived {
        "the watchman had brought this conversation back in the background after it stopped, and it was at work on the shift"
    } else {
        "this shift was at work in the background, in this same conversation"
    };
    let now = if over.ended {
        "That background session has ended, and the shift is yours again"
    } else {
        "The shift is yours again; that background session did not end, and its tools are refused"
    };
    format!(
        "nightshift: {what} when this message was written. {now}. Begin your answer by telling the owner so in one line, in their language. What it did since is not in the view above: read the end of {}, the receipt of the item in hand and git status before you go on, and keep what it left.",
        site.name("shift-log")
    )
}

/// What the owner's own chat is told when they write in it and the shift goes on in the session `now`.
fn moved_on(hook: &Hook, site: &crate::project::site::Site, now: &str) -> String {
    let project = site.workspace();
    let open = hosts::resume_command(hook.host, now, project);
    let open = if open.is_empty() {
        String::new()
    } else {
        format!(" `{open}` opens it once it has stopped.")
    };
    let state = if handover::in_background(site).is_some() {
        "is at work on it now"
    } else {
        "has it, and stands still at the moment"
    };
    format!(
        "nightshift: this shift no longer runs in this conversation. It went on in another session, {now}, which {state}.{open} Begin your answer by telling the owner so in one line, in their language. Do no work of the shift here, so that no two sessions work it at once: change none of its files or records. When the owner wants the shift back in this conversation, it is stopped first, on its page in the app or with `ns stop-shift` in a terminal, and then started here. {} says why it moved.",
        site.name("shift-log")
    )
}

pub fn run(hook: &Hook) -> u8 {
    let signing = crate::project::person::signing_on();
    let Some(workspace) = hook.workspace() else {
        return 0;
    };
    // With no shift armed, a message that starts one may ask for a change of its rules.
    let heard = nightshift_domain::owner_request::after_start(&hook.input.prompt).is_some()
        || super::live_or_planning(&workspace);
    if !signing && !heard {
        return 0;
    }
    let Some(site) = hook.site(&workspace) else {
        return 0;
    };
    let session = crate::verbs::fresh_offer::hook_conversation(hook.host, &hook.input.session_id);
    if let Some(offer) =
        crate::verbs::fresh_offer::typed_start(hook.host, &site, &session, &hook.input.prompt)
    {
        let block = hook_io::prompt_block(hook.host, &offer);
        if !block.is_empty() {
            Hook::say(&block);
            return 0;
        }
    }
    if signing {
        if let Some(told) = crate::attestation::on_prompt(
            &site,
            hook.host,
            "prompt-submit",
            &hook.input.session_id,
            &hook.input.transcript,
            &hook.input.prompt,
        ) {
            Hook::say(&told);
        }
    }
    if !heard {
        return 0;
    }
    super::note_copy(hook, &site);
    super::hear(hook, &site, "prompt-submit", &hook.input.prompt);
    keep_plan_room(hook, &site);
    if is_worked(&site) {
        go_on(hook, &site, &workspace);
    }
    0
}

/// Whether the shift of `site` is armed with work left.
fn is_worked(site: &Site) -> bool {
    let (Some(punch), Some(armed), Some(ended)) = (
        site.path("punch-list"),
        site.path("armed"),
        site.path("ended"),
    ) else {
        return false;
    };
    if !armed.holds_file() || !punch.holds_file() || state_dir::is_plain_file(&ended) {
        return false;
    }
    // A done shift that lacks what the clock-out gate holds it for is still worked, as open work
    // is.
    punch_file::count(&punch, ' ').unwrap_or(1) != 0 || closing::done_shift_held(site)
}

/// What a person's message means to the shift this conversation works, or worked.
fn go_on(hook: &Hook, site: &Site, workspace: &Path) {
    let session = &hook.input.session_id;
    if let Some(now) = handover::left_for(site, session) {
        Hook::say(&hook_io::context(
            hook.host,
            "UserPromptSubmit",
            &moved_on(hook, site, &now),
        ));
        return;
    }
    if let Some(over) = handover::to_person(site, &super::caller(hook, site)) {
        Hook::say(&hook_io::context(
            hook.host,
            "UserPromptSubmit",
            &handed_over(site, &over),
        ));
    }
    if pulse::holds(site, session) {
        super::cut_calls(hook, site, Over::Prompt);
        // The turn that had to leave is over: the conversation is the person's own again.
        if site.path("stop").is_some_and(|stop| stop.holds_file()) {
            if !stop_shift::end_unattended(site) {
                eprintln!("nightshift: the stopped shift could not be clocked out");
            }
            return;
        }
        if let Err(e) = turn::began(site) {
            eprintln!("nightshift: the end of the last turn still stands on record: {e}");
        }
    }
    if hook.adapter.stale_origin(site, session)
        && !hook
            .adapter
            .prompt_allowed_at_stale_origin(&hook.input.prompt)
    {
        if let Some(message) = hook.adapter.stale_origin_message(site, workspace) {
            Hook::say(&hook_io::prompt_block(hook.host, &message));
        }
    }
}

/// Close the plan room of this conversation when the prompt leaves it, or remind it that it is open.
fn keep_plan_room(hook: &Hook, site: &crate::project::site::Site) {
    if let Some(word) = plan_room_exit_word(&hook.input.prompt) {
        // A host that fires the expansion event closes the room there, from the command it ran.
        if !hook_io::listed(hook.host, "CONTEXT_EVENTS", "UserPromptExpansion")
            && plan_room::leave(
                site,
                Whose::Conversation(&hook.input.session_id),
                &format!("typed the {word} command"),
            )
            .is_ok()
        {
            Hook::say(&hook_io::context(
                hook.host,
                "UserPromptSubmit",
                plan_room_left_context(word),
            ));
        }
    } else if plan_room::holds(site, &hook.input.session_id) {
        Hook::say(&hook_io::context(
            hook.host,
            "UserPromptSubmit",
            &reminder(hook.host, site),
        ));
    }
}
