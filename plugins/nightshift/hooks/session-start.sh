#!/usr/bin/env bash
# session-start.sh — the session-start hook, run through hooks/run.sh <host> session-start by a
# host that fires one with a `source` (Claude Code's SessionStart). Only the two sources that mean
# the conversation no longer holds what it was told act: `compact` and `resume`.
#
# Two things happen, and only in the session that owns the shift:
#
#   .context-reset   a marker the next clock-out block consumes, so that block carries the whole
#                    contract again rather than the short reminder. A compacted conversation has
#                    lost the message it was shortening against.
#   one line back    said once, so the model reloads the skill, the contract that binds it, and
#                    the section it was working before it carries on.
#
# It starts the way the pulse and the gate start: read the state directory, and leave immediately
# when there is no armed shift or the session on stdin is not the one holding it. An ordinary
# conversation, a second tab on the same project, and a project with no shift never see the line
# and never pay for the hook. A host with no such event relies on the reminder limit alone.
set -u

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"

ns_hook_read_input "$@"
HOST_DIR="$(ns_hook_project_dir)"
ns_hook_idle_exit "$HOST_DIR"
PROJECT_DIR="$(ns_workspace_root "$HOST_DIR" 2>/dev/null)" || exit 0
STATE_KIND="$(ns_state_kind "$PROJECT_DIR")"
case "$STATE_KIND" in
  malformed | future) exit 0 ;;
esac
NS="$PROJECT_DIR/.nightshift"

[ -f "$(ns_layout_path "$NS" armed)" ] || exit 0
case "$NS_IN_SOURCE" in
  compact | resume) ;;
  *) exit 0 ;;
esac
SID="$NS_IN_SESSION_ID"
REC="$(ns_session_line "$NS" 1)"
[ -n "$REC" ] || exit 0
[ -n "$SID" ] && [ "$SID" = "$REC" ] || exit 0
declare RESET
ns_select_session_run "$NS" "$SID"
ns_layout_set RESET "$NS" context-reset
[ -L "$RESET" ] && rm -f "$RESET"
: >"$RESET" 2>/dev/null || :
LINE='nightshift: context was compacted — reload the nightshift skill, the contract in punch-list.md, and the active receipt under receipts/ before continuing.'
ACTIVE="$(ns_active_item "$PROJECT_DIR" 2>/dev/null)" || ACTIVE=""
if [ -n "$ACTIVE" ]; then
  LINE="$LINE Receipts: one file per item under $(ns_layout_name "$NS" receipts)/; the current item is ${ACTIVE} → $(ns_receipt_base "$PROJECT_DIR" "$ACTIVE").md."
fi
ns_hook_emit_context SessionStart "$LINE"
exit 0
