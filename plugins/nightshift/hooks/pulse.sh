#!/usr/bin/env bash
# pulse.sh — the post-tool pulse for every host, run through hooks/run.sh <host> pulse. Writes the
# liveness pulse, takes the usage reading, marks ticked items, and passes any due notice to the
# model. hooks/shared/pulse-core.sh holds what each step does. Silent when there is nothing to say.
# For an event in NS_HOST_SILENT_EVENTS the process returns once the payload is read; the pulse
# finishes with its streams closed.
set -u

# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"
# shellcheck source=plugins/nightshift/hooks/shared/pulse-core.sh
. "${BASH_SOURCE[0]%/*}/shared/pulse-core.sh"

# A detached pulse was handed its payload in a file, because its stdin is already closed.
if [ "${NS_PULSE_DETACHED:-}" = 1 ] && [ -n "${NS_PULSE_PAYLOAD:-}" ] && [ -f "$NS_PULSE_PAYLOAD" ]; then
  set -- "$(cat "$NS_PULSE_PAYLOAD" 2>/dev/null || true)"
  rm -f "$NS_PULSE_PAYLOAD"
fi
ns_hook_read_input "$@"
# A host that ignores this event's output cannot wait for the pulse. The rest runs with its
# streams closed, and this process returns.
if [ "${NS_PULSE_DETACHED:-}" != 1 ] && [ -n "${NS_HOST_SILENT_EVENTS:-}" ]; then
  _ns_pulse_event="$(_ns_hook_sed_field "$NS_IN_RAW" '.hook_event_name')"
  if [ -n "$_ns_pulse_event" ] && ns_list_has "$_ns_pulse_event" "$NS_HOST_SILENT_EVENTS"; then
    _ns_pulse_held="$(mktemp "${TMPDIR:-/tmp}/ns-pulse.XXXXXX" 2>/dev/null || true)"
    if [ -n "$_ns_pulse_held" ] && printf '%s' "$NS_IN_RAW" >"$_ns_pulse_held"; then
      ns_detach /dev/null env NS_PULSE_DETACHED=1 NS_PULSE_PAYLOAD="$_ns_pulse_held" \
        bash "${BASH_SOURCE[0]%/*}/run.sh" "$NS_HOST" pulse
      exit 0
    fi
    [ -z "${_ns_pulse_held:-}" ] || rm -f "$_ns_pulse_held"
  fi
  unset _ns_pulse_event _ns_pulse_held
fi
SID="$NS_IN_SESSION_ID"
TPATH="$NS_IN_TRANSCRIPT"
HOST_DIR="$(ns_hook_project_dir)"
ns_hook_idle_exit "$HOST_DIR"
PROJECT_DIR="$(ns_workspace_root "$HOST_DIR" 2>/dev/null)" || exit 0
STATE_KIND="$(ns_state_kind "$PROJECT_DIR")"
case "$STATE_KIND" in
  malformed | future) exit 0 ;;
esac
NS="$PROJECT_DIR/.nightshift"
# The run this session works on, before any file of one run is resolved.
ns_select_session_run "$NS" "$SID"
ns_rules_hold "$NS"
# A host plugin loaded inside another host's conversation would only stamp a stale reading onto
# records the other host's own copy keeps.
if ns_host_has host_stands_down && host_stands_down "$NS" "$TPATH"; then
  exit 0
fi
ns_hook_copy_note "$NS" "$NS_HOST" "$SID" "$NS_PLUGIN_DIR"

ns_pulse_emit "$NS" "$SID"
# The reading comes from wherever this host keeps the figures: the transcript the payload names,
# or the payload itself.
USAGE_TRANSCRIPT=""
USAGE_SOURCE="$NS_IN_RAW"
if [ "$NS_HOST_USAGE_SOURCE" = transcript ]; then
  USAGE_TRANSCRIPT="$TPATH"
  USAGE_SOURCE="$TPATH"
fi
ns_pulse_usage "$NS" "$NS_HOST" "$SID" "$USAGE_SOURCE"
ns_pulse_marks "$NS" "$PROJECT_DIR" "$SID" "$USAGE_TRANSCRIPT"
if ns_host_has host_after_pulse && ns_pulse_owner_ok "$NS" "$SID"; then
  host_after_pulse "$NS" "$NS_IN_RAW"
fi
ns_hook_emit_context PostToolUse "$(ns_pulse_notices_for "$NS" "$PROJECT_DIR" "$SID" "$NS_HOST")"
exit 0
