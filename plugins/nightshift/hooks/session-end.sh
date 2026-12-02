#!/usr/bin/env bash
# session-end.sh — the session-end hook for every host, run through hooks/run.sh <host> session-end.
# Only the owner's own exit is a hand on the door.
#
# The night watchman revives a session that dies mid-shift — but a session the owner ended on
# purpose must stay ended. The host's descriptor names which session-end reasons are that hand;
# any other reason writes nothing, so a run that dies mid-shift leaves the watchman to revive it.
# The watchman stands down on the marker; Start and the Hunt cut clear it, which is what re-arms
# the night.
#
# Inert outside an active shift: no punch list, no open box, or an already-ended shift writes
# nothing, so ordinary sessions leave no residue.
set -u

# A watchman-spawned revival carries this mark. Its exit — finished, or dead on the API again —
# is never the owner's hand on the door; writing the marker for it would stand the watchman down
# mid-outage after the first revival.
[ "${NIGHTSHIFT_REVIVAL:-}" != "1" ] || exit 0

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"

ns_hook_read_input "$@"
SID="$NS_IN_SESSION_ID"
HOST_DIR="$(ns_hook_project_dir)"
ns_hook_idle_exit "$HOST_DIR"
PROJECT_DIR="$(ns_workspace_root "$HOST_DIR" 2>/dev/null)" || exit 0
STATE_KIND="$(ns_state_kind "$PROJECT_DIR")"
case "$STATE_KIND" in
  malformed | future) exit 0 ;;
esac
NS="$PROJECT_DIR/.nightshift"
ns_hook_copy_note "$NS" "$NS_HOST" "$SID" "$NS_PLUGIN_DIR"
declare PUNCH ARMED ENDED SESSION LEASE SESSION_END
# The run this session works on, before any file of one run is resolved.
ns_select_session_run "$NS" "$SID"
ns_layout_set PUNCH "$NS" punch-list
ns_layout_set ARMED "$NS" armed
ns_layout_set ENDED "$NS" ended
ns_layout_set SESSION "$NS" session
ns_layout_set LEASE "$NS" lease
ns_layout_set SESSION_END "$NS" session-end

if [ ! -f "$ARMED" ] || [ ! -f "$PUNCH" ] || { [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; }; then
  exit 0
fi
# A failed count is not zero. An unreadable punch list leaves the shift standing, so the
# session end is still recorded.
OPEN="$(ns_open_boxes "$PUNCH")" || OPEN=1
[ "$OPEN" -gt 0 ] || exit 0

# Only the shift's own session ending is the owner's hand on the door — a helper tab closing in
# the same project proves nothing about the shift. A host with its own handover decides whose
# session that is; otherwise it is the recorded conversation's, and only while its process holds
# the lease: after a revival the stale original still carries the same conversation id, and
# closing it must not masquerade as the recovered owner's clean exit. A missing lease keeps the
# behaviour of a workspace that has never revived.
if ns_host_has host_session_end_owner; then
  host_session_end_owner "$NS" "$SID" "$SESSION" || exit 0
else
  if [ -f "$SESSION" ] && [ ! -L "$SESSION" ]; then
    REC="$(sed -n 1p "$SESSION" 2>/dev/null)"
    [ -n "$REC" ] && [ "$SID" != "$REC" ] && exit 0
  fi
  if [ -e "$LEASE" ] || [ -L "$LEASE" ]; then
    CURRENT_PID="$(ns_ancestor_pid "$NS_HOST" "$$" 2>/dev/null || true)"
    CURRENT_START=""
    [ -z "$CURRENT_PID" ] || CURRENT_START="$(ns_process_start "$CURRENT_PID" 2>/dev/null || true)"
    ns_lease_allows "$NS" "$SID" "$NS_HOST" "$CURRENT_PID" "$CURRENT_START" \
      "${NIGHTSHIFT_LEASE_NONCE:-}" "${NIGHTSHIFT_LEASE_GENERATION:-}" || exit 0
  fi
fi

REASON="${NS_IN_END_REASON:-$NS_HOST_END_REASON_DEFAULT}"
[ "$NS_HOST_OWNER_END_REASONS" = '*' ] || ns_list_has "$REASON" "$NS_HOST_OWNER_END_REASONS" || exit 0

[ -L "$SESSION_END" ] && rm -f "$SESSION_END"
printf '%s · clean session end (%s)\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$REASON" >"$SESSION_END"
# The session is over while the shift is not: whatever passes until something works again is a
# gap nobody spent. Recorded so the duration line can list it, never subtracted silently.
ns_usage_pause "$NS" "the session ended and the shift was revived" || :
exit 0
