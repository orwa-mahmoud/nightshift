#!/usr/bin/env bash
# prompt-expansion.sh — the typed-command hook, run through hooks/run.sh <host> prompt-expansion
# by a host that fires an event when the owner types a command, before it expands, with the
# command's name in `command_name` (Claude Code's UserPromptExpansion). The owner's own command
# closes the plan room.
#
# A command the model runs through a tool never reaches it, and neither does any other prompt, so
# typing /nightshift:plan-exit or /nightshift:start is the one way a conversation leaves the room.
# /nightshift:start clears the marker here, before Start's own preflight runs.
#
# The command always expands: this hook never blocks one.
set -u

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"

ns_hook_read_input "$@"
WORD="$(ns_plan_room_exit_word "/$NS_IN_COMMAND_NAME")" || exit 0
PROJECT_DIR="$(ns_workspace_root "$(ns_hook_project_dir)" 2>/dev/null)" || exit 0
NS="$PROJECT_DIR/.nightshift"
ns_plan_room_leave "$NS" "typed the $WORD command" || exit 0
ns_hook_emit_context UserPromptExpansion "$(ns_plan_room_left_context "$WORD")"
exit 0
