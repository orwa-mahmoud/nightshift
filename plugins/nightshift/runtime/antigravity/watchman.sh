#!/usr/bin/env bash
# watchman.sh — the night watchman's Antigravity half: how this host shows life, and how a revival
# is spawned. runtime/shared/watchman-loop.sh is the watchman itself and documents the options.
#
# Revival resumes the shift's own conversation —
#
#   agy --conversation <conversation-id> -p "<revival order>"
#
# — and the fallback is a fresh headless run, whose handover is the punch list on disk. Recovery uses
# the host's own configured permissions and never adds a bypass flag.
#
# Evidence, conservative by construction — revive only on strong positive evidence of death:
#   ALIVE (stand by), any of:
#     · the recorded transcript (line 2) grew since the last wake, or a fresh .shift-pulse
#     · a live recorded process still inside idleWindowMinutes, or any busy signal
#     · any Antigravity process whose cwd is this project and which is outside the worker tree
#   DEAD (revive): the idle window elapsed and the tree was stopped, or the process is already dead.
# Missing process evidence stands by.
set -u

# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_HOST=antigravity
# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_CLOCK_OUT_HOW='spawning the clock-out (attempt 1/1)'

watch_setup() {
  TRANSCRIPT_SEEN=""
}

transcript() { [ -L "$SESSION_FILE" ] && return; sed -n 2p "$SESSION_FILE" 2>/dev/null; }

# Any Antigravity CLI working in this project stands the watchman by, matched on the exact
# executable names the CLI runs under.
antigravity_in_project() {
  local p cwd name
  ns_have_cmd pgrep || return 2
  for name in agy antigravity; do
    for p in $(pgrep -x "$name" 2>/dev/null); do
      cwd="$(ns_proc_cwd "$p")" || continue
      [ "$cwd" = "$PROJECT" ] && return 0
    done
  done
  return 1
}

# The transcript is the session's own pulse: a live session writes every step into it.
watch_rebaseline() {
  local t
  t="$(transcript)"
  [ -n "$t" ] && [ -f "$t" ] && TRANSCRIPT_SEEN="$(wc -c <"$t" 2>/dev/null | tr -d ' ')" || TRANSCRIPT_SEEN=""
}
transcript_grew() {
  local t now
  t="$(transcript)"
  [ -n "$t" ] && [ -f "$t" ] || return 1
  now="$(wc -c <"$t" 2>/dev/null | tr -d ' ')"
  [ -n "$TRANSCRIPT_SEEN" ] && [ "$now" != "$TRANSCRIPT_SEEN" ]
}

# One revival attempt. Ownership transfers atomically before the child starts; every hook in that
# child inherits the new generation and nonce. Rung 1 resumes the recorded conversation; later rungs
# are fresh.
spawn_rung() { # <rung>
  local prompt rc scope open_before
  ns_ensure_work_target_link "$PROJECT" || true
  open_before="$(open_boxes)"
  scope="$(ns_recovery_effective_scope "$PROJECT" antigravity)"
  case "$scope" in
    host-default) ;;
    *)
      # shellcheck disable=SC2034 # read by watchman-loop.sh
      RECOVERY_REFUSED=1
      log_line "watchman: $(ns_recovery_refusal "$scope"). Recovery cannot restore this configured scope."
      log_line "watchman: the work is untouched. $(ns_recovery_repair "$PROJECT" "$scope")"
      note recovery-scope-unavailable
      return 1
      ;;
  esac
  if [ "$AGENT_IS_DEFAULT" -eq 0 ]; then
    if [ "$1" -eq 1 ]; then prompt="$PROMPT_RESUME"; else prompt="$PROMPT_FRESH"; fi
    # shellcheck disable=SC2086 # owner-provided command line; splitting is intentional
    ns_watchman_run_child "$NS" antigravity "$(sid)" "$WORK_TARGET" NIGHTSHIFT_PROJECT_DIR "$PROJECT" $AGENT "$prompt"
  elif [ "$1" -eq 1 ] && [ -n "$(sid)" ]; then
    log_line "watchman: reviving under launch scope $scope"
    ns_watchman_run_child "$NS" antigravity "$(sid)" "$WORK_TARGET" NIGHTSHIFT_PROJECT_DIR "$PROJECT" \
      agy --conversation "$(sid)" --add-dir "$PROJECT" -p "$PROMPT_RESUME"
  else
    log_line "watchman: reviving under launch scope $scope"
    ns_watchman_run_child "$NS" antigravity "$(sid)" "$WORK_TARGET" NIGHTSHIFT_PROJECT_DIR "$PROJECT" \
      agy --add-dir "$PROJECT" -p "$PROMPT_FRESH"
  fi
  rc=$?
  if [ "$rc" -eq 3 ]; then
    log_line "watchman: process lease transfer failed — not spawning beside an unfenced session"
    return 1
  fi
  if ns_watchman_revival_proved "$NS" "" "$INTERVAL_MIN" "$open_before"; then
    return 0
  fi
  log_line "watchman: revival child returned without moving the shift — not counting it as a resume"
  return 1
}

watch_spawn() { # <attempt> <total>
  if [ "$1" -eq 1 ]; then spawn_rung 1; else spawn_rung 2; fi
}

watch_rung_label() { # <attempt> <total>
  if [ "$AGENT_IS_DEFAULT" -eq 0 ]; then printf 'owner agent'; return; fi
  if [ "$1" -eq 1 ] && [ -n "$(sid)" ]; then printf 'resuming the recorded conversation'; else printf 'fresh session'; fi
}

watch_clock_out() {
  spawn_rung 1 || true
  ns_watchman_clockout_pending "$NS" "$TICK"
}

# Life, in evidence order: the transcript pulse, the recorded process, any Antigravity in the
# project. A live recorded process is not life by itself: the shared idle rule stops it once the
# window is quiet. Missing optional tools are not death.
watch_verdict() { # [peek]
  local rec_rc=1 in_rc=1
  WATCH_VERDICT=alive
  if transcript_grew || pulse_alive; then return 0; fi
  if [ -n "$(rec_pid)" ]; then
    recorded_process_alive
    rec_rc=$?
  fi
  antigravity_in_project
  in_rc=$?
  WATCH_VERDICT='tabs'
  if [ "$rec_rc" -eq 0 ]; then
    if [ "$in_rc" -eq 0 ] && ns_idle_host_outside_tree antigravity "$PROJECT" "$(rec_pid)"; then return 0; fi
    WATCH_VERDICT=silent
    [ "${1:-}" != peek ] || return 0
    ns_idle_take "$NS" "$PROJECT" "$(transcript)" stale "$(rec_pid)"
    case "$?" in
      10) ;;
      12) WATCH_VERDICT=unavailable; return 0 ;;
      13) WATCH_VERDICT=stuck; return 0 ;;
      *) return 0 ;;
    esac
  elif [ "$in_rc" -eq 0 ]; then
    return 0
  elif [ "$rec_rc" -eq 3 ] || { [ "$in_rc" -eq 2 ] && [ "$rec_rc" -ne 1 ]; }; then
    WATCH_VERDICT=unavailable
    return 0
  fi
  # shellcheck disable=SC2034 # read by watchman-loop.sh
  WATCH_VERDICT=dead
}

watch_resume_command() {
  local id
  id="$(sid)"
  [ -z "$id" ] || printf 'agy --conversation %s' "$id"
}

watch_revived_notice() { # <how>
  local id
  id="$(sid)"
  log_line "watchman: revival returned — the night continues${id:+: agy --conversation $id}"
  printf 'the shift session %s and the watchman revived it%s' "$1" "${id:+. One thread: agy --conversation $id}"
}

watch_backoff_due() { return 1; }

watch_transcript() { transcript; }

_ns_watch_adapter="${BASH_SOURCE[0]%/*}"; [ "$_ns_watch_adapter" != "${BASH_SOURCE[0]}" ] || _ns_watch_adapter=.
# shellcheck source=plugins/nightshift/runtime/shared/watchman-loop.sh
. "$_ns_watch_adapter/../shared/watchman-loop.sh" "$@"
