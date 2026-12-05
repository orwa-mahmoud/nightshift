#!/usr/bin/env bash
# watchman.sh — the night watchman's Claude Code half: how this host shows life, and how a revival
# is spawned. runtime/shared/watchman-loop.sh is the watchman itself and documents the options.
#
# Revival resumes the shift's own conversation by id — the hooks record the first working session
# into .nightshift/run/.shift-session — as "claude --resume <id> -p", one unbroken thread in the
# terminal and the IDE extension alike. On the default agent the attempts of a wake walk a chain:
# the recorded conversation first, "claude --continue -p" next (no record starts here), and a fresh
# "claude -p" last. If the conversation itself is what broke, resuming it would fail every wake
# forever, and the punch list on disk is enough for a fresh session to carry on.
#
# Liveness is a ladder, session-first. Only the session's own signals testify; project files never
# vote — a detached loop, a build, or a sync writing files can neither mute the owner's Esc nor mask
# a dead session as alive:
#   1. interrupt marker in the transcript tail       -> owner pressed Esc; stand by
#   2. the shift's transcript moved since last wake  -> alive; a fresh .shift-pulse is the same tell
#   3. recorded pid alive (start time verified)      -> transcript's last word an API error: the 500
#                                                       wedge, revive. Its turn ended at a usage limit
#                                                       or a Stop-hook override, with nothing since:
#                                                       idle, revive the same way, unless Claude Code
#                                                       is still waiting out the reset itself.
#                                                       Otherwise long silent work: stand by
#   4. `claude agents --json` (the host's roster)    -> id present: alive, wedge rule as above;
#                                                       a clean roster without it: dead; revive
#   5. pid provably dead, or roster without the id   -> dead; revive. A turn that ended
#                                                       at a usage limit waits for the reset.
#   6. neither oracle answered                       -> a claude process working in the project
#                                                       stands it by; else dead; revive
#   7. no identity recorded at all                   -> transcript ends in the error: the wedge
#                                                       again; a claude in the project stands by;
#                                                       else dead; revive
#
# Esc still means stop. Claude Code records a user interrupt in the session transcript, and a 500 or
# a crash never writes one — that is the tell, read from the tail of the shift's own transcript.
# With no record yet, the newest transcript in the project is the fallback tell.
# $NIGHTSHIFT_WATCH_TRANSCRIPTS overrides the transcript directory (tests use it).
set -u

# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_HOST=claude
# shellcheck disable=SC2034 # read by watchman-loop.sh
WATCH_CLOCK_OUT_HOW='spawning the clock-out (attempt 1/1)'

watch_setup() {
  # Empty watchAgent walks the default chain; the first rung is the recorded conversation.
  [ "$AGENT_IS_DEFAULT" -eq 0 ] || AGENT="claude --continue -p"
  TRANSCRIPTS="${NIGHTSHIFT_WATCH_TRANSCRIPTS:-$(ns_claude_project_dir "$PROJECT")}"
}

shift_transcript() { [ -L "$SESSION_FILE" ] && return; sed -n 2p "$SESSION_FILE" 2>/dev/null; }
shift_pid() { [ -L "$SESSION_FILE" ] && return; sed -n 3p "$SESSION_FILE" 2>/dev/null; }
shift_pid_start() { [ -L "$SESSION_FILE" ] && return; sed -n 4p "$SESSION_FILE" 2>/dev/null; }

rung_agent() { # <attempt> <total attempts this wake>
  local id
  if [ "$AGENT_IS_DEFAULT" -ne 1 ]; then printf '%s' "$AGENT"; return; fi
  if [ "$1" -ge "$2" ] && [ "$2" -gt 1 ]; then printf 'claude -p'; return; fi
  id="$(sid)"
  if [ "$1" -eq 1 ] && [ -n "$id" ]; then printf 'claude --resume %s -p' "$id"; else printf 'claude --continue -p'; fi
}

watch_rung_label() { # <attempt> <total>, mirrors rung_agent
  if [ "$AGENT_IS_DEFAULT" -ne 1 ]; then printf 'owner agent'; return; fi
  if [ "$1" -ge "$2" ] && [ "$2" -gt 1 ]; then printf 'fresh-session fallback'; return; fi
  if [ "$1" -eq 1 ] && [ -n "$(sid)" ]; then printf 'resuming the recorded conversation'; else printf -- '--continue fallback'; fi
}

# Resumed rungs get the short order; the fresh rung gets the map.
rung_prompt() { # <attempt> <total>
  if [ "$1" -ge "$2" ] && [ "$2" -gt 1 ]; then printf '%s' "$PROMPT_FRESH"; else printf '%s' "$PROMPT_RESUME"; fi
}

# One spawn attempt. Ownership transfers before the child starts: the new generation and nonce are
# in the child's environment, and any older process on the same conversation is fenced. A scope
# that cannot be reproduced refuses the revival; retrying cannot change that answer.
spawn_agent() { # <agent command> <order>
  local rc scope open_before
  ns_ensure_work_target_link "$PROJECT" || true
  scope="$(ns_recovery_effective_scope "$PROJECT" claude)"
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
  log_line "watchman: reviving under launch scope $scope"
  open_before="$(open_boxes)"
  # shellcheck disable=SC2086 # the agent is a command line; splitting is the point
  set -- $1 "$2"
  # Every default rung ends in -p. The workspace that holds the run folder goes in before it as a
  # writable folder beside the work target.
  if [ "$AGENT_IS_DEFAULT" -eq 1 ]; then
    set -- "${@:1:$#-2}" --add-dir "$PROJECT" -p "${@: -1}"
  fi
  ns_watchman_run_child "$NS" claude "$(sid)" "$WORK_TARGET" CLAUDE_PROJECT_DIR "$PROJECT" "$@"
  rc=$?
  if [ "$rc" -eq 3 ]; then
    log_line "watchman: process lease transfer failed — not spawning beside an unfenced session"
    return 1
  fi
  if ns_watchman_revival_proved "$NS" "$TICK" "$INTERVAL_MIN" "$open_before"; then
    return 0
  fi
  log_line "watchman: revival child returned without moving the shift — not counting it as a resume"
  return 1
}

watch_spawn() { # <attempt> <total>
  spawn_agent "$(rung_agent "$1" "$2")" "$(rung_prompt "$1" "$2")"
}

# Clock-out spawns take the strongest single rung: the recorded conversation, else --continue.
watch_clock_out() {
  spawn_agent "$(rung_agent 1 2)" "$(rung_prompt 1 2)" || true
  ns_watchman_clockout_pending "$NS" "$TICK"
}

# Ownership goes back where it came from. Every attempt of a wake took the lease for its own child;
# a ladder that revived nothing returns it to the recorded conversation, naming its process only
# while that process is provably alive — an interactive lease is the conversation's, not a pid's.
watch_restore_lease() {
  local host generation nonce holder holder_start id recorded pid start rc
  ns_lease_lock "$NS" || return 1
  if ! ns_lease_valid "$NS"; then
    ns_lease_unlock "$NS"
    return 1
  fi
  host="$NS_LEASE_HOST"
  generation="$NS_LEASE_GENERATION"
  nonce="$NS_LEASE_NONCE"
  holder="$NS_LEASE_PID"
  holder_start="$NS_LEASE_START"
  id="$NS_LEASE_SID"
  if [ -z "$nonce" ]; then # already interactive: nothing was taken, nothing to give back
    ns_lease_unlock "$NS"
    return 0
  fi
  if [ -n "$holder" ]; then
    ns_recorded_process "$holder" "$holder_start"
    rc=$?
    if [ "$rc" -ne 1 ]; then
      ns_lease_unlock "$NS"
      return 1
    fi
  fi
  recorded="$(sid)" # the record is the truth: a fresh rung may have rebound it
  [ -z "$recorded" ] || id="$recorded"
  if [ -z "$id" ]; then # no conversation to name; an unowned lease fences nobody
    rm -f "$LEASE"
    rc=$?
    ns_lease_unlock "$NS"
    return "$rc"
  fi
  pid="$(shift_pid | tr -d '[:space:]')"
  start="$(shift_pid_start)"
  if ! ns_recorded_process "$pid" "$start"; then
    pid=""
    start=""
  fi
  ns_lease_write_unlocked "$NS" "$id" "$host" "$((generation + 1))" "" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$NS"
  return "$rc"
}

# The shift's own transcript, recorded by the hooks; with no record yet, the newest in the project.
resolve_transcript() {
  local f latest=""
  latest="$(shift_transcript)"
  if [ -n "$latest" ] && [ -f "$latest" ]; then printf '%s' "$latest"; return; fi
  latest=""
  [ -n "$TRANSCRIPTS" ] || return 0
  for f in "$TRANSCRIPTS"/*.jsonl; do
    [ -f "$f" ] || continue
    if [ -z "$latest" ] || [ "$f" -nt "$latest" ]; then latest="$f"; fi
  done
  printf '%s' "$latest"
}

transcript_tail() { # <lines> <awk program>
  local t
  t="$(resolve_transcript)"
  [ -n "$t" ] || return 1
  tail -n "$1" "$t" 2>/dev/null | awk -f "$PROGRAMS/$2"
}
owner_paused() { transcript_tail 25 claude-watchman-owner-paused.awk; }
errored_tail() { transcript_tail 400 claude-watchman-errored-tail.awk; }
# The errored tail names a usage limit, not a transient failure.
usage_limited_tail() { transcript_tail 400 claude-watchman-usage-limited-tail.awk; }
# The limited tell: the conversation's turn ended at a usage limit and nothing has continued it.
limit_ended_tail() { ns_claude_limit_turn "$(resolve_transcript)" ended; }
# The transcript's last error names the limit that refused the work.
api_limited_tail() { transcript_tail 400 claude-watchman-api-limited-tail.awk; }

# A session streams every turn into its transcript; movement since the last wake is life.
transcript_pulse() {
  local t
  t="$(resolve_transcript)"
  [ -n "$t" ] && [ "$t" -nt "$TICK" ]
}

shift_process_alive() {
  ns_recorded_process "$(shift_pid)" "$(shift_pid_start)"
}

# A claude process working in the project, matched on the executable name.
project_has_claude() {
  local p comm cwd
  ns_have_cmd pgrep || return 2
  for p in $(pgrep -f claude 2>/dev/null); do
    if ns_have_cmd ps; then
      comm="$(ps -o comm= -p "$p" 2>/dev/null)"
      case "${comm##*/}" in claude) ;; *) continue ;; esac
    fi
    cwd="$(ns_proc_cwd "$p")" || continue
    case "$cwd" in "$PROJECT" | "$PROJECT"/*) return 0 ;; esac
  done
  return 1
}

# The host's own roster: 0 the shift's conversation is live, 1 the roster answered without it,
# 2 no answer.
registry_state() {
  local id out
  id="$(sid)"
  [ -n "$id" ] || return 2
  out="$(claude agents --json 2>/dev/null)" || return 2
  case "$out" in \[*) ;; *) return 2 ;; esac
  printf '%s' "$out" | grep -qF "\"$id\"" && return 0
  return 1
}

# A dead process whose turn ended at a usage limit is not a crash to revive at once. The same
# wait as a live idle conversation: stand by while the reset is ahead, then resume. An API-error
# limit with no note still waits when the transcript records a reset that has not arrived.
dead_limit_verdict() { # prints dead | auto-continue | idle | limited
  local record action reset now
  record="$(resolve_transcript)"
  ns_limit_turn_ended claude "$record" || { printf dead; return; }
  action="$(ns_claude_idle_action "$record" "$PROJECT")"
  case "$action" in
    auto-continue | idle) printf '%s' "$action"; return ;;
  esac
  reset="$(ns_claude_limit_reset "$record")"
  now="$(date +%s)"
  if [ "$reset" -gt 0 ] && [ "$now" -lt "$reset" ]; then printf auto-continue
  else printf limited
  fi
}

# A live session that stopped: an errored turn, or a turn left idle after a usage limit.
# auto-continue means Claude Code is waiting out the reset and this wake stands aside.
stopped_turn() { # prints wedge | usage-limited | idle | auto-continue | silent
  if errored_tail; then
    if usage_limited_tail; then printf 'usage-limited'; else printf 'wedge'; fi
  else
    ns_claude_idle_action "$(resolve_transcript)" "$PROJECT"
  fi
}

site_verdict() {
  local id ps rg ph
  if owner_paused; then printf 'esc'; return; fi
  if transcript_pulse; then printf 'alive'; return; fi
  if ns_pulse_fresh "$NS" "$INTERVAL_MIN"; then printf 'alive'; return; fi
  id="$(sid)"
  if [ -n "$id" ]; then
    shift_process_alive
    ps=$?
    if [ "$ps" -eq 0 ]; then stopped_turn; return; fi
    registry_state
    rg=$?
    if [ "$rg" -eq 0 ]; then stopped_turn; return; fi
    if [ "$ps" -eq 1 ] || [ "$rg" -eq 1 ]; then dead_limit_verdict; return; fi
    project_has_claude
    ph=$?
    if [ "$ph" -eq 0 ]; then printf 'tabs'; return; fi
    if [ "$ps" -eq 3 ] || [ "$ph" -eq 2 ]; then printf 'unavailable'; return; fi
    dead_limit_verdict
    return
  fi
  if errored_tail; then printf 'wedge'; return; fi
  project_has_claude
  ph=$?
  if [ "$ph" -eq 0 ]; then printf 'tabs'; return; fi
  if [ "$ph" -eq 2 ]; then printf 'unavailable'; return; fi
  printf 'dead'
}

# A quiet live session is judged by the shared idle rule: once the window passes with nothing
# moving, its process tree is stopped and it is revived like a dead one.
watch_verdict() { # [peek]
  local pids="" pulse_state=fresh
  WATCH_VERDICT="$(site_verdict)"
  if [ "$WATCH_VERDICT" = auto-continue ]; then
    # shellcheck disable=SC2034 # read by watchman-loop.sh
    WATCH_LIMIT_RESET="$(ns_claude_limit_reset "$(resolve_transcript)")"
    case "$WATCH_LIMIT_RESET" in
      '' | 0 | *[!0-9]*) WATCH_LIMIT_RESET="" ;;
    esac
  fi
  [ "$WATCH_VERDICT" = silent ] && [ "${1:-}" != peek ] || return 0
  if shift_process_alive; then
    pids="$(shift_pid)"
  fi
  if ns_lease_pid_live "$NS" && [ "$NS_LEASE_PID" != "$pids" ]; then
    pids="${pids:+$pids }$NS_LEASE_PID"
  fi
  ns_pulse_stale "$NS" "$INTERVAL_MIN" && pulse_state=stale
  if [ -n "$pids" ]; then
    # shellcheck disable=SC2086 # a space-separated pid list
    ns_idle_take "$NS" "$PROJECT" "$(resolve_transcript)" "$pulse_state" $pids
  else
    ns_idle_mark_quiet "$NS" "$PROJECT" "$(resolve_transcript)" "$pulse_state"
  fi
  case "$?" in
    10) WATCH_VERDICT=dead ;;
    12) WATCH_VERDICT=unavailable ;;
    13) WATCH_VERDICT=stuck ;;
    *) WATCH_VERDICT=silent ;;
  esac
}

watch_revived_notice() { # <how>
  local id
  id="$(sid)"
  if [ -n "$id" ]; then
    log_line "watchman: resumed session returned — the night is one thread: claude --resume $id · vscode://anthropic.claude-code/open?session=$id"
    printf 'the shift session %s and the watchman revived it. One thread: claude --resume %s · cursor://anthropic.claude-code/open?session=%s · vscode://anthropic.claude-code/open?session=%s' \
      "$1" "$id" "$id" "$id"
  else
    log_line "watchman: resumed session returned — re-checking next wake"
    printf 'the shift session %s and the watchman revived it (details in shift-log.md).' "$1"
  fi
}

# Only what moves after this point is site life.
watch_rebaseline() { : >"$TICK" 2>/dev/null || true; }

watch_backoff_due() { api_limited_tail; }

watch_transcript() { resolve_transcript; }

watch_resume_command() {
  local id
  id="$(sid)"
  [ -z "$id" ] || printf 'claude --resume %s' "$id"
}

_ns_watch_adapter="${BASH_SOURCE[0]%/*}"; [ "$_ns_watch_adapter" != "${BASH_SOURCE[0]}" ] || _ns_watch_adapter=.
# shellcheck source=plugins/nightshift/runtime/shared/watchman-loop.sh
. "$_ns_watch_adapter/../shared/watchman-loop.sh" "$@"
