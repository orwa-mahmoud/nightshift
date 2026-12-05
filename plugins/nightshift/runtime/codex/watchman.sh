#!/usr/bin/env bash
# watchman.sh — the night watchman's Codex half: how this host shows life, and how a revival is
# spawned. runtime/shared/watchman-loop.sh is the watchman itself and documents the options.
#
# Revival resumes the shift's own conversation —
#
#   codex exec resume <session-id> "<revival order>"
#
# — which appends to the same rollout the session was writing when it died (a SIGKILLed session's
# rollout ends mid-event with no terminal marker, and the resume continues that very file). The
# fallback is a fresh headless run; the punch list on disk is its handover. A recorded identity that
# cannot be resumed is never passed to `codex exec resume`. It is treated as missing, so that same
# fresh run starts and the shift log says the session is new. A conversation that is still live is
# left alone.
#
# Recovery restores a recorded restricted sandbox or uses independently configured host defaults.
# It never adds a bypass grant. Missing or unsupported recorded scopes refuse recovery. Each revival
# logs its scope, and retries keep that scope.
#
# Evidence, conservative by construction — revive only on strong positive evidence of death:
#   ALIVE (stand by), any of:
#     · the recorded rollout (line 2) grew since the last wake, or a fresh .shift-pulse
#     · a live recorded process still inside idleWindowMinutes, or any busy signal
#     · any `codex` process whose cwd is this project and which is outside the worker tree
#   DEAD (revive): the idle window elapsed and the tree was stopped, or the process is already dead.
# Missing process evidence stands by. One signature overrides it: a turn that ended on an API error.
# Codex closes that turn with `task_complete` carrying an `error` object and leaves the session open
# and quiet, so a live process there is a wedge, not work. It is revived at once, except a usage
# limit with a known reset, which waits until the quota clears.
set -u

# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_HOST=codex
# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_CLOCK_OUT_HOW='spawning the clock-out (attempt 1/1)'

watch_setup() {
  WEDGE_SEEN=-1
  ROLLOUT_SEEN=""
}

rollout() { [ -L "$SESSION_FILE" ] && return; sed -n 2p "$SESSION_FILE" 2>/dev/null; }

# Any codex working in this project stands the watchman by — matched on the exact executable name,
# never a substring: unrelated processes carry "codex" deep in their environment.
codex_in_project() {
  local p cwd
  ns_have_cmd pgrep || return 2
  for p in $(pgrep -x codex 2>/dev/null); do
    cwd="$(ns_proc_cwd "$p")" || continue
    [ "$cwd" = "$PROJECT" ] && return 0
  done
  return 1
}

# The rollout is the session's own pulse: a live session streams events into it.
watch_rebaseline() {
  local r
  r="$(rollout)"
  [ -n "$r" ] && [ -f "$r" ] && ROLLOUT_SEEN="$(wc -c <"$r" 2>/dev/null | tr -d ' ')" || ROLLOUT_SEEN=""
}
rollout_grew() {
  local r now
  r="$(rollout)"
  [ -n "$r" ] && [ -f "$r" ] || return 1
  now="$(wc -c <"$r" 2>/dev/null | tr -d ' ')"
  [ -n "$ROLLOUT_SEEN" ] && [ "$now" != "$ROLLOUT_SEEN" ]
}

# A fresh headless run at the resolved scope. The scope never widens between rungs: a revival that
# failed is retried at the same permissions, never at broader ones. The workspace that holds the run
# folder is added as a writable folder beside the work target; `codex exec resume` has no such option.
spawn_fresh() {
  log_line "watchman: reviving under launch scope $1"
  case "$1" in
    host-default)
      ns_watchman_run_child "$NS" codex "$(sid)" "$WORK_TARGET" CODEX_PROJECT_DIR "$PROJECT" \
        codex exec --add-dir "$PROJECT" "$PROMPT_FRESH"
      ;;
    recorded:*)
      ns_watchman_run_child "$NS" codex "$(sid)" "$WORK_TARGET" CODEX_PROJECT_DIR "$PROJECT" \
        codex exec -s "${1#recorded:}" --add-dir "$PROJECT" "$PROMPT_FRESH"
      ;;
    *) return 1 ;;
  esac
}

# One revival attempt. Ownership transfers atomically before the child starts; every hook in that
# child inherits the new generation and nonce, and an older Desktop or terminal process on the same
# conversation is fenced. Rung 1 resumes a resumable recorded conversation. Every other rung, and a
# recorded identity that cannot be resumed, is a fresh session.
spawn_rung() { # <rung>
  local prompt rc scope open_before kind
  ns_ensure_work_target_link "$PROJECT" || true
  open_before="$(open_boxes)"
  scope="$(ns_recovery_effective_scope "$PROJECT" codex)"
  case "$scope" in
    unavailable:*)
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
    ns_watchman_run_child "$NS" codex "$(sid)" "$WORK_TARGET" CODEX_PROJECT_DIR "$PROJECT" $AGENT "$prompt"
  elif [ "$1" -eq 1 ] && [ "$(ns_codex_identity_kind "$(sid)")" = resumable ]; then
    log_line "watchman: reviving under launch scope $scope"
    case "$scope" in
      host-default)
        ns_watchman_run_child "$NS" codex "$(sid)" "$WORK_TARGET" CODEX_PROJECT_DIR "$PROJECT" \
          codex exec resume "$(sid)" "$PROMPT_RESUME"
        ;;
      recorded:*)
        ns_watchman_run_child "$NS" codex "$(sid)" "$WORK_TARGET" CODEX_PROJECT_DIR "$PROJECT" \
          codex exec resume -c "sandbox_mode=\"${scope#recorded:}\"" "$(sid)" "$PROMPT_RESUME"
        ;;
      *) return 1 ;;
    esac
  else
    kind="$(ns_codex_identity_kind "$(sid)")"
    if [ "$kind" != resumable ] && [ "$kind" != missing ]; then
      log_line "watchman: recorded Codex identity is $kind — starting a fresh session; the punch list is the handover"
    fi
    spawn_fresh "$scope"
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
  if [ "$1" -eq 1 ] && [ "$(ns_codex_identity_kind "$(sid)")" = resumable ]; then
    printf 'resuming the recorded conversation'
  else
    printf 'fresh session'
  fi
}

watch_clock_out() {
  spawn_rung 1 || true
  ns_watchman_clockout_pending "$NS" "$TICK"
}

# A turn that ended on an API error is a wedge whatever the process evidence says, until the rollout
# moves again. The gap is recorded once, from the moment the turn failed. Sets TURN_VERDICT to
# wedge, usage-limited or wait, or empty. A usage limit waits only while its reset is still ahead.
# One the owner turned revival off for stays usage-limited. A reset that has passed, or was never
# reported, is a wedge: the bounded ladder is its retry.
turn_verdict() { # [peek]
  local path error failed_at reset_at=""
  TURN_VERDICT=""
  path="$(rollout)"
  error="$(ns_codex_turn_error "$path")"
  [ -n "$error" ] && ! rollout_grew || return 0
  [ "$error" != usage_limit_exceeded ] || reset_at="$(ns_codex_limit_reset "$path")"
  if [ "${1:-}" != peek ]; then
    failed_at="$(ns_codex_turn_error_at "$path")"
    if [ "$failed_at" != "$WEDGE_SEEN" ]; then
      WEDGE_SEEN="$failed_at"
      ns_usage_pause "$NS" "the session stopped on an API error ($error)" "$failed_at" || true
      log_line "watchman: the last turn ended on an API error ($error) — the session is wedged, not working"
      if [ "$error" = usage_limit_exceeded ] && [ -z "$reset_at" ]; then
        log_line "watchman: Codex usage limit reset time is unknown"
      fi
    fi
  fi
  if [ "$error" = usage_limit_exceeded ]; then
    # shellcheck disable=SC2034 # read by watchman-loop.sh
    WATCH_LIMIT_RESET="$reset_at"
    if [ -n "$reset_at" ] && [ "$(date +%s)" -lt "$reset_at" ]; then
      TURN_VERDICT='wait'
      return 0
    fi
    if [ "$(rule "$PROJECT" watchAfterUsageLimit "${NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT:-}")" = false ]; then
      TURN_VERDICT='usage-limited'
      return 0
    fi
    [ "${1:-}" = peek ] || note api-error "$error"
    TURN_VERDICT=wedge
    return 0
  fi
  [ "${1:-}" = peek ] || note api-error "$error"
  TURN_VERDICT=wedge
}

# Life, in evidence order: the rollout pulse, the recorded process, any codex in the project.
# A live recorded process is not life by itself: the shared idle rule stops it once the window is
# quiet. A codex outside that tree still means stand by. Missing optional tools are not death.
watch_verdict() { # [peek]
  local rec_rc=1 in_rc=1
  turn_verdict "${1:-}"
  WATCH_VERDICT="$TURN_VERDICT"
  [ -z "$WATCH_VERDICT" ] || return 0
  WATCH_VERDICT=alive
  if rollout_grew || pulse_alive; then return 0; fi
  if [ -n "$(rec_pid)" ]; then
    recorded_process_alive
    rec_rc=$?
  fi
  codex_in_project
  in_rc=$?
  WATCH_VERDICT='tabs'
  if [ "$rec_rc" -eq 0 ]; then
    if [ "$in_rc" -eq 0 ] && ns_idle_host_outside_tree codex "$PROJECT" "$(rec_pid)"; then return 0; fi
    WATCH_VERDICT=silent
    [ "${1:-}" != peek ] || return 0
    ns_idle_take "$NS" "$PROJECT" "$(rollout)" stale "$(rec_pid)"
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
  # A recorded identity that cannot be resumed is treated as missing. Death here starts the same
  # fresh session a missing id gets; exec resume is never given that id. A live process already
  # returned above, so a live conversation is not joined by a second one.
  WATCH_VERDICT=dead
}

watch_resume_command() {
  local id
  id="$(sid)"
  [ -n "$id" ] || return 0
  [ "$(ns_codex_identity_kind "$id")" = resumable ] || return 0
  printf 'codex resume %s' "$id"
}

watch_revived_notice() { # <how>
  local id kind
  id="$(sid)"
  kind="$(ns_codex_identity_kind "$id")"
  if [ "$AGENT_IS_DEFAULT" -eq 1 ] && [ "$kind" != resumable ] && [ "$kind" != missing ]; then
    # The loop records revived whenever a session id is present. This id was not resumed.
    note fresh-fallback
    log_line "watchman: revival returned — a fresh session; the punch list is the handover"
    printf 'the shift session %s and the watchman started a fresh session; the punch list is the handover' "$1"
    return 0
  fi
  log_line "watchman: revival returned — the night continues${id:+: codex resume $id}"
  printf 'the shift session %s and the watchman revived it%s' "$1" "${id:+. One thread: codex resume $id}"
}

watch_backoff_due() { return 1; }

watch_transcript() { rollout; }

_ns_watch_adapter="${BASH_SOURCE[0]%/*}"; [ "$_ns_watch_adapter" != "${BASH_SOURCE[0]}" ] || _ns_watch_adapter=.
# shellcheck source=plugins/nightshift/runtime/shared/watchman-loop.sh
. "$_ns_watch_adapter/../shared/watchman-loop.sh" "$@"
