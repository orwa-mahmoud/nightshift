#!/usr/bin/env bash
# watchman.sh — the night watchman's Cursor half: how this host shows life, how a revival is
# spawned, and how a shift is clocked out. runtime/shared/watchman-loop.sh is the watchman itself
# and documents the options.
#
# Cursor keeps two conversation stores. The origin IDE tab records a conversation_id under
# ~/.cursor/projects/.../agent-transcripts. agent --resume talks only to ~/.cursor/chats. Those ids
# are not interchangeable: this watchman never passes the IDE id to --resume.
#
# The first wake after an IDE death mints a CLI chat (agent create-chat), records it in
# .shift-worker as the revival launches, and resumes it with freshRevivalPrompt; a worker that exits
# having ticked a box is relaunched with revivalPrompt. A CLI-started shift's own id is the worker
# from the first wake.
#
# Evidence, conservative by construction — revive only on strong positive evidence of death:
#   ALIVE (stand by), any of:
#     · a fresh .shift-pulse, or a missing one inside the first two wake intervals after arm
#     · the recorded transcript (line 2) grew since the last wake
#     · a live worker or .shift-lease holder still inside idleWindowMinutes, or any busy signal
#     · an empty recorded pid — empty pid never decides death
#   DEAD (mint/revive): the idle window elapsed and the tree was stopped, or the process is already
#     dead. Missing process evidence stands by.
# There is no Esc / roster / wedge ladder on Cursor.
#
# A headless `agent -p` turn never meets the stop hook, so a shift whose boxes are all ticked, whose
# deadline passed, or whose owner wrote STOP is clocked out from here once the bound session is gone
# or idle: the shared ending, with no agent.
set -u

# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_HOST=cursor
# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_CLOCK_OUT_HOW='clocking out without an agent once the session is quiet'
# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_STOP_CLOCKS_OUT=1

watch_setup() {
  ns_layout_set MINT_FAILED "$NS" mint-failed
  TRANSCRIPT_SEEN=""
  WORKER=""
  WORKER_FRESH=0
}

transcript() { [ -L "$SESSION_FILE" ] && return; sed -n 2p "$SESSION_FILE" 2>/dev/null; }
lease_pid_live() { ns_lease_pid_live "$NS"; }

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
site_alive() {
  recorded_process_alive || transcript_grew || lease_pid_live || pulse_alive
}

# The CLI worker this revival resumes: the recorded one, the CLI-started shift's own id, or a chat
# minted now. A failed mint is remembered so later wakes do not mint again.
resolve_worker() {
  local origin kind minted
  WORKER="$(ns_cursor_worker_id "$NS")"
  WORKER_FRESH=0
  [ -z "$WORKER" ] || return 0
  if [ -f "$MINT_FAILED" ] && [ ! -L "$MINT_FAILED" ]; then
    return 1
  fi
  WORKER_FRESH=1
  origin="$(sid)"
  kind="$(ns_cursor_store_kind "$(transcript)")"
  if [ "$kind" = cli ] && [ -n "$origin" ]; then
    WORKER="$origin"
    return 0
  fi
  if [ "$AGENT_IS_DEFAULT" -eq 0 ]; then
    WORKER="${NIGHTSHIFT_CURSOR_TEST_WORKER:-minted-cli-worker}"
    return 0
  fi
  minted="$(agent create-chat 2>/dev/null | tr -d '[:space:]')"
  if [ -z "$minted" ]; then
    log_line "watchman: could not mint a CLI worker — not passing the IDE conversation to agent --resume"
    [ -L "$MINT_FAILED" ] && rm -f "$MINT_FAILED"
    printf '%s\n' "$(date +%s)" >"$MINT_FAILED"
    return 1
  fi
  WORKER="$minted"
}

forget_fresh_worker() {
  [ "$WORKER_FRESH" -eq 1 ] || return 0
  [ "$(ns_cursor_worker_id "$NS")" = "$WORKER" ] || return 0
  rm -f "$(ns_layout_path "$NS" worker)"
}

# The worker launch carries the model, force and trust the owner's tab used. A model or a force that
# could not be read stays at the CLI default. Trust that could not be read is --trust: a headless
# revival cannot answer the workspace-trust prompt. A model the CLI no longer lists is left off, so
# the host default is used, and one note says so. Another model is never named in its place.
launch_worker() { # <prompt>
  local prompt="$1" fields model force trust model_known force_known trust_known omit_model=0
  if [ "$AGENT_IS_DEFAULT" -eq 0 ]; then
    # shellcheck disable=SC2086 # owner-provided command line; splitting is intentional
    ns_watchman_run_child "$NS" cursor "$WORKER" "$WORK_TARGET" CURSOR_PROJECT_DIR "$PROJECT" $AGENT "$prompt"
    return
  fi
  fields="$(ns_cursor_launch_read "$NS")"
  model="${fields%%$'\t'*}"
  fields="${fields#*$'\t'}"
  force="${fields%%$'\t'*}"
  fields="${fields#*$'\t'}"
  trust="${fields%%$'\t'*}"
  fields="${fields#*$'\t'}"
  model_known="${fields%%$'\t'*}"
  fields="${fields#*$'\t'}"
  force_known="${fields%%$'\t'*}"
  trust_known="${fields#*$'\t'}"
  if [ "$model_known" != 1 ] || [ "$force_known" != 1 ]; then
    if [ "${NS_CURSOR_LAUNCH_SAID:-}" != 1 ]; then
      NS_CURSOR_LAUNCH_SAID=1
      log_line "watchman: launch options that could not be read use the CLI default"
    fi
  fi
  if [ "${NS_CURSOR_MODEL_GONE:-}" = 1 ]; then
    omit_model=1
  elif [ "$model_known" = 1 ] && [ -n "$model" ] && ns_cursor_model_missing "$model"; then
    omit_model=1
    NS_CURSOR_MODEL_GONE=1
    if [ "${NS_CURSOR_MODEL_SAID:-}" != 1 ]; then
      NS_CURSOR_MODEL_SAID=1
      log_line "watchman: recorded model ${model} is not in the Cursor model list — using the CLI default"
      ns_watchman_park "$NS" "the Cursor model ${model} is not available; the revival uses the host default and does not name another model"
    fi
  fi
  set -- agent --resume="$WORKER" -p --workspace "$PROJECT" --output-format stream-json
  [ "$omit_model" -eq 0 ] && [ "$model_known" = 1 ] && [ -n "$model" ] && set -- "$@" --model "$model"
  [ "$force_known" = 1 ] && [ "$force" = 1 ] && set -- "$@" --force
  if [ "$trust_known" != 1 ] || [ "$trust" = 1 ]; then
    set -- "$@" --trust
  fi
  set -- "$@" "$prompt"
  ns_watchman_run_child "$NS" cursor "$WORKER" "$WORK_TARGET" CURSOR_PROJECT_DIR "$PROJECT" "$@"
}

# A worker that exited having ticked a box, with boxes still open and nothing holding the lease, is
# relaunched on the same conversation.
relaunch_due() { # <open-before-the-run>
  local now
  armed && [ ! -f "$STOP" ] && [ -f "$PUNCH" ] || return 1
  { [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; } && return 1
  { [ -f "$SESSION_END" ] && [ ! -L "$SESSION_END" ]; } && return 1
  ns_gate_deadline_passed && return 1
  now="$(ns_open_boxes "$PUNCH")" || return 1
  [ "$now" -gt 0 ] && [ "$now" -lt "$1" ] || return 1
  ns_lease_valid "$NS" && { [ -n "$NS_LEASE_NONCE" ] || [ -z "$NS_LEASE_PID" ]; } || return 1
  ! lease_pid_live
}

recovery_scope_usable() { # sets SCOPE; status 1 with the refusal logged when it is not
  [ "$AGENT_IS_DEFAULT" -eq 1 ] || return 0
  SCOPE="$(ns_recovery_effective_scope "$PROJECT" cursor)"
  case "$SCOPE" in
    unavailable:*)
      log_line "watchman: $(ns_recovery_refusal "$SCOPE"). Recovery cannot restore this configured scope."
      log_line "watchman: the work is untouched. $(ns_recovery_repair "$PROJECT" "$SCOPE")"
      note recovery-scope-unavailable
      return 1
      ;;
  esac
}

watch_spawn() { # <attempt> <total>
  local prompt rc open_before
  ns_ensure_work_target_link "$PROJECT" || true
  open_before="$(open_boxes)"
  SCOPE=""
  recovery_scope_usable || return 1
  resolve_worker || return 1
  if [ "$WORKER_FRESH" -eq 1 ] && site_alive; then
    log_line "watchman: session activity while the CLI worker was minted — not reviving"
    return 2
  fi
  if [ "$WORKER_FRESH" -eq 1 ] || [ "$1" -ge 2 ]; then
    prompt="$PROMPT_FRESH"
  else
    prompt="$PROMPT_RESUME"
  fi
  if [ "$WORKER_FRESH" -eq 1 ]; then
    ns_cursor_worker_write "$NS" "$WORKER" || return 1
  fi
  [ "$AGENT_IS_DEFAULT" -eq 0 ] || log_line "watchman: reviving under launch scope $SCOPE"
  launch_worker "$prompt"
  rc=$?
  if [ "$rc" -eq 3 ]; then
    log_line "watchman: process lease transfer failed — not spawning beside an unfenced session"
    forget_fresh_worker
    return 1
  fi
  if ! ns_watchman_revival_proved "$NS" "" "$INTERVAL_MIN" "$open_before"; then
    log_line "watchman: revival child returned without moving the shift — not counting it as a resume"
    # The id and the recovery lease are not proof the worker took the shift. Forget a worker
    # minted for this attempt, as a failed lease transfer does, and give the lease back to the
    # recorded chat. A worker that already ran keeps its id; the lease no longer fences the chat.
    forget_fresh_worker
    ns_lease_restore_interactive "$NS" || true
    return 1
  fi
  while relaunch_due "$open_before"; do
    open_before="$(ns_open_boxes "$PUNCH")"
    recovery_scope_usable || break
    log_line "watchman: CLI worker $WORKER exited with $open_before open — relaunching it"
    launch_worker "$PROMPT_RESUME"
    if [ "$?" -eq 3 ]; then
      log_line "watchman: process lease transfer failed — not spawning beside an unfenced session"
      break
    fi
  done
  return 0
}

watch_rung_label() { # <attempt> <total>
  if ns_cursor_worker_present "$NS"; then
    printf 'resuming CLI worker %s' "$(ns_cursor_worker_id "$NS")"
  else
    printf 'minting a CLI worker'
  fi
}

watch_resume_command() { ns_cursor_resume_command "$NS" "$PROJECT" 2>/dev/null || true; }

watch_revived_notice() { # <how>
  local cmd
  [ -n "$(ns_cursor_worker_id "$NS")" ] || return 0
  cmd="$(ns_cursor_resume_command "$NS" "$PROJECT")" || return 0
  log_line "watchman: revived in a CLI worker — $cmd"
  printf 'the shift session %s and the watchman revived it in a CLI worker. To see it, run this in a terminal: %s. To stop it, ask Nightshift to stop.' "$1" "$cmd"
}

watch_backoff_due() { return 1; }

# An unrecorded or unsupported scope cannot change until the owner edits recovery.launchScope. Say so
# once, then wake without spawning a revival or a clock-out.
watch_hold() {
  local hold_rc hold_scope
  [ "$AGENT_IS_DEFAULT" -eq 1 ] || return 1
  ns_watchman_recovery_hold "$NS" "$PROJECT" cursor
  hold_rc=$?
  if [ "$hold_rc" -eq 2 ]; then
    hold_scope="$(ns_reason_detail "$NS")"
    log_line "watchman: $(ns_recovery_refusal "$hold_scope"). Recovery cannot restore this configured scope."
    log_line "watchman: the work is untouched. $(ns_recovery_repair "$PROJECT" "$hold_scope")"
    log_line "watchman: unattended revival and clock-out stay refused until recovery.launchScope changes"
  fi
  [ "$hold_rc" -ne 1 ]
}

# 0 when the bound session is gone, or idle past the window and stopped (NS_SESSION_QUIET says
# which); 1 while it may still be working; 2 when an idle worker could not be stopped.
session_gone_or_idle() {
  local pids="" pid sample cpu known busy delta now window bytes changed verdict
  NS_SESSION_QUIET=gone
  transcript_grew && return 1
  pulse_alive && return 1
  if recorded_process_alive; then
    pids="$(rec_pid)"
  fi
  if lease_pid_live; then
    ns_lease_load "$NS" || true
    pid="${NS_LEASE_PID:-}"
    if [ -n "$pid" ] && [ "$pid" != "$pids" ]; then
      pids="${pids:+$pids }$pid"
    fi
  fi
  [ -n "$pids" ] || return 0
  ns_idle_load "$NS"
  # shellcheck disable=SC2086 # a space-separated pid list
  sample="$(ns_idle_tree_sample $pids)"
  cpu="${sample%%	*}"
  sample="${sample#*	}"
  known="${sample%%	*}"
  busy="${sample#*	}"
  delta=0
  if [ -n "$NS_IDLE_CPU" ] && [ "$known" = 1 ]; then
    delta=$((cpu - NS_IDLE_CPU))
  fi
  bytes=0
  if [ -n "$(transcript)" ] && [ -f "$(transcript)" ]; then
    bytes="$(wc -c <"$(transcript)" 2>/dev/null | tr -d '[:space:]')"
  fi
  changed=0
  if [ -n "$NS_IDLE_SINCE" ] && [ "${NS_IDLE_BYTES:-0}" != "${bytes:-0}" ]; then
    changed=1
  fi
  now="$(date +%s)"
  window="$(ns_idle_window_minutes "$PROJECT")"
  verdict="$(ns_idle_verdict stale "$changed" "$known" "$delta" "$busy" "$NS_IDLE_SINCE" "$now" "$window" "$NS_IDLE_STUCK")"
  case "$verdict" in
    due)
      # shellcheck disable=SC2086
      ns_idle_stop_tree $pids || return 2
      NS_SESSION_QUIET=idle
      return 0
      ;;
    pending)
      [ -n "$NS_IDLE_SINCE" ] || NS_IDLE_SINCE="$now"
      [ -n "$NS_IDLE_CPU" ] || NS_IDLE_CPU="$cpu"
      [ -n "$NS_IDLE_BYTES" ] || NS_IDLE_BYTES="${bytes:-0}"
      # shellcheck disable=SC2034 # read by idle.sh
      NS_IDLE_PIDS="$pids"
      # shellcheck disable=SC2034 # read by idle.sh
      NS_IDLE_EVIDENCE="pulse stale, transcript unchanged, cpu $(ns_idle_cpu_label "$delta"), no busy child"
      ns_idle_save "$NS" || return 1
      return 1
      ;;
  esac
  return 1
}

# The shared ending under the site lock, with no agent. 0 when .ended is real and the armed marker
# is gone.
clock_out_direct() { # <ticked|stop|deadline> <gone|idle>
  local why="$1" how="$2" summary reason open_now ticked total own_rc detail hold evidence_note
  # shellcheck disable=SC2034 # read by ownership.sh
  LEASE_NONCE="${NIGHTSHIFT_LEASE_NONCE:-}"
  # shellcheck disable=SC2034 # read by ownership.sh
  LEASE_GENERATION="${NIGHTSHIFT_LEASE_GENERATION:-}"
  # shellcheck disable=SC2034 # read by ownership.sh
  SID=""
  ns_shift_unbound cursor gate
  if [ "$?" -eq 2 ]; then
    log_line "watchman: clock-out refused: ownership — ${NS_SHIFT_FAIL:-the shift is not bound to this watchman}"
    return 1
  fi
  ns_shift_ownership cursor "" "" gate
  if [ "$?" -eq 2 ]; then
    log_line "watchman: clock-out refused: ownership — ${NS_SHIFT_FAIL:-the shift lease is unreadable}"
    return 1
  fi
  open_now="$(ns_open_boxes "$PUNCH" 2>/dev/null)" || open_now=0
  ticked="$(ns_ticked_boxes "$PUNCH" 2>/dev/null)" || ticked=0
  total=$((open_now + ticked))
  if [ "$why" = ticked ]; then
    ns_punch_list_note "$NS" "$PUNCH" || :
    evidence_note="$(ns_evidence_park_unreadable "$NS" "$PROJECT" "$PUNCH")" || :
    [ -z "$evidence_note" ] || log_line "watchman: $evidence_note"
    hold="$(ns_evidence_hold "$PROJECT" "$PUNCH" 2>/dev/null || true)"
    if [ -n "$hold" ]; then
      log_line "watchman: clock-out refused: $hold"
      return 1
    fi
  fi
  if ! ns_lock "$NS"; then
    log_line "watchman: clock-out refused: site lock stayed busy"
    return 1
  fi
  case "$why" in
    stop)
      reason="$(head -n1 "$STOP" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')"
      summary="shift ended${reason:+ ($reason)}: $ticked/$total done"
      detail="stop-work order, session $how"
      ;;
    deadline)
      printf 'deadline\n' >"$STOP"
      log_line "quitting time — shift ended, $ticked/$total done, items left open"
      summary="quitting time: $ticked/$total done, items left open"
      detail="deadline passed, session $how"
      ;;
    *)
      summary="shift done: $ticked/$total"
      detail="every box ticked, session $how"
      ;;
  esac
  log_line "watchman: clocking out — $detail"
  ns_shift_end "$PROJECT" "$summary"
  own_rc=$?
  ns_unlock "$NS"
  if [ "$own_rc" -ne 0 ]; then
    log_line "watchman: clock-out refused: the ended marker was not written"
    return 1
  fi
  return 0
}

watch_clock_out() { # <ticked|deadline|stop>
  session_gone_or_idle
  case "$?" in
    0) clock_out_direct "$1" "${NS_SESSION_QUIET:-gone}" || return 3 ;;
    2)
      log_line "watchman: clock-out refused: idle worker could not be stopped"
      return 3
      ;;
    *) return 2 ;;
  esac
}

# A fresh pulse or a growing transcript is work. Anything else a live process can still be is the
# shared idle rule: stop the tree, then revive as dead.
watch_verdict() { # [peek]
  local rec_rc=1 lease_rc=1 pids=""
  WATCH_VERDICT=alive
  if transcript_grew || pulse_alive; then return 0; fi
  if [ -n "$(rec_pid)" ]; then
    recorded_process_alive
    rec_rc=$?
  fi
  lease_pid_live && lease_rc=0
  [ "$rec_rc" -ne 0 ] || pids="$(rec_pid)"
  if [ "$lease_rc" -eq 0 ] && [ "$NS_LEASE_PID" != "$pids" ]; then
    pids="${pids:+$pids }$NS_LEASE_PID"
  fi
  if [ -n "$pids" ]; then
    WATCH_VERDICT=silent
    [ "${1:-}" != peek ] || return 0
    # shellcheck disable=SC2086 # a space-separated pid list
    ns_idle_take "$NS" "$PROJECT" "$(transcript)" stale $pids
    case "$?" in
      10) ;;
      12) WATCH_VERDICT=unavailable; return 0 ;;
      13) WATCH_VERDICT=stuck; return 0 ;;
      *) return 0 ;;
    esac
  fi
  if [ "$rec_rc" -eq 3 ] && [ "$lease_rc" -ne 0 ]; then
    WATCH_VERDICT=unavailable
    return 0
  fi
  # A mint that failed stays failed until Start: a revival would only try the IDE id it must not use.
  if ! ns_cursor_worker_present "$NS" && [ -f "$MINT_FAILED" ] && [ ! -L "$MINT_FAILED" ]; then
    WATCH_VERDICT=silent
    return 0
  fi
  # shellcheck disable=SC2034 # read by watchman-loop.sh
  WATCH_VERDICT=dead
}

watch_transcript() { transcript; }

_ns_watch_adapter="${BASH_SOURCE[0]%/*}"; [ "$_ns_watch_adapter" != "${BASH_SOURCE[0]}" ] || _ns_watch_adapter=.
# shellcheck source=plugins/nightshift/runtime/shared/watchman-loop.sh
. "$_ns_watch_adapter/../shared/watchman-loop.sh" "$@"
