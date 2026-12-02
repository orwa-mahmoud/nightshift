#!/usr/bin/env bash
# prompt-submit.sh — the prompt hook for every host, run through hooks/run.sh <host> prompt-submit.
#
# The owner's own exit command closes the plan room; a prompt whose first word is
# nightshift:plan-exit or nightshift:start (after `/` or `$`) does it, and the same words
# mid-sentence leave the room as it is. While the room binds this conversation, every other owner
# message carries one line reminding the model that it is planning, not building. A host that
# carries no context on prompts still closes the room.
#
# The prompt goes through, except on a host whose descriptor turns prompts back at a conversation
# the shift has moved away from.
set -u

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"

ns_hook_read_input "$@"
SID="$NS_IN_SESSION_ID"
PROJECT_DIR="$(ns_workspace_root "$(ns_hook_project_dir)" 2>/dev/null)" || exit 0
NS="$PROJECT_DIR/.nightshift"
ns_hook_copy_note "$NS" "$NS_HOST" "$SID" "$NS_PLUGIN_DIR"

if WORD="$(ns_plan_room_exit_word "$NS_IN_PROMPT")"; then
  # A host that fires the expansion event closes the room there, from the command it ran.
  if ! ns_list_has UserPromptExpansion "$NS_HOST_CONTEXT_EVENTS" &&
    ns_plan_room_leave "$NS" "typed the $WORD command"; then
    ns_hook_emit_context UserPromptSubmit "$(ns_plan_room_left_context "$WORD")"
  fi
elif ns_plan_room_binds "$NS" "$SID"; then
  ns_hook_emit_context UserPromptSubmit "$(ns_plan_room_reminder "$NS")"
fi

# The first typed message on a conversation the shift has moved away from is turned back with a
# pointer to where the shift went, unless it asks the shift to stop.
ns_host_has host_stale_origin || exit 0
declare PUNCH ARMED ENDED
ns_select_session_run "$NS" "$SID"
ns_layout_set PUNCH "$NS" punch-list
ns_layout_set ARMED "$NS" armed
ns_layout_set ENDED "$NS" ended
[ -f "$ARMED" ] && [ -f "$PUNCH" ] || exit 0
{ [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; } && exit 0
OPEN="$(ns_open_boxes "$PUNCH")" || OPEN=1
[ "$OPEN" -gt 0 ] || exit 0
if host_stale_origin "$NS" "$SID" && ! host_prompt_allowed_at_stale_origin "$NS_IN_PROMPT"; then
  ns_hook_emit_prompt_block "$(host_stale_origin_message "$NS" "$PROJECT_DIR")"
fi
exit 0
