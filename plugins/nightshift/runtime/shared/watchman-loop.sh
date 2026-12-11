#!/usr/bin/env bash
# watchman-loop.sh — the night watchman for every host. Revives a session that DIES mid-shift;
# never one that ended, and never another host's.
#
# A stop hook can only act inside a living session. A session killed by an API outage, a crash, or
# a closed terminal fires no hooks — the punch list survives on disk, but nothing re-invokes the
# agent. The watchman is the outside half: armed at shift start, it wakes every interval and, only
# when the site is BOTH mid-shift and dead quiet, resumes the shift's own conversation. Only if that
# conversation is itself unusable does it fall back to a fresh session, which the punch list on disk
# carries. Before every spawn the watchman advances a process lease and passes its generation and
# nonce to the child, so an older process on that conversation loses its observed tools.
#
# runtime/<host>/watchman.sh holds what only that host knows and sources this file with its
# arguments. It sets WATCH_HOST and defines:
#   watch_setup                    host defaults after the shared setup (default agent, paths)
#   watch_verdict [peek]           sets WATCH_VERDICT to the liveness verdict, one word. With
#                                  `peek` it only reads: no idle process is stopped and nothing is
#                                  recorded.
#       alive | esc | silent | tabs | unavailable | stuck | wait | auto-continue
#                                    stand by. auto-continue is Claude Code waiting out its own
#                                    usage-limit reset; the reason recorded is idle-after-limit
#       usage-limited                a turn that ended at a usage limit: revived unless the owner
#                                    turned that off (watchAfterUsageLimit)
#       idle                         the same turn, or Claude Code's Stop-hook override, with
#                                    nothing since and no automatic continue still waiting: revived
#                                    the same way, and the reason recorded is idle-after-limit
#       wedge | limited | dead       revive
#       gone                         stand down for good (the adapter logged why)
#                                  For wait and usage-limited it may also set WATCH_LIMIT_RESET to
#                                  the epoch the limit resets at, which the reason record carries.
#                                  A limit whose reset is more than watchLimitMaxWaitHours ahead
#                                  (wait, auto-continue, idle, limited) is not revived: the watchman
#                                  stands by for the owner until the session moves again.
#   watch_spawn <attempt> <total>  one revival attempt: 0 revived, 1 failed, 2 the site came back
#   watch_rung_label <attempt> <total>
#   WATCH_CLOCK_OUT_HOW            how this host clocks out, for the shift log
#   watch_clock_out <why>          one clock-out for a shift that is over (ticked, deadline, or stop
#                                  where WATCH_STOP_CLOCKS_OUT=1): 0 released, 1 failed, 2 not yet
#                                  (the session is still working), 3 refused with the reason logged
#   watch_revived_notice <how>     the parking-lot line after a revival
#   watch_rebaseline               forget the watchman's own writes as site activity
#   watch_backoff_due              status 0 when a failed wake should wait longer, because the
#                                  limit that refused the work says so
#   watch_resume_command           how the owner opens the shift's conversation, for the page sent
#                                  when revival fails (empty when there is none)
# and may define watch_transcript, the session file whose growth says the worker is active
# (default: the session record's transcript path), watch_restore_lease, which hands the lease back
# after a ladder that revived nothing (default: to the recorded conversation with no process named),
# and watch_hold, which holds a wake without revival or clock-out (status 0). WATCH_STOP_CLOCKS_OUT=1
# marks a host whose headless
# session never meets a stop hook, so a stop-work order is clocked out from here.
#
#   watchman.sh [--project DIR] [--run RUN] [--interval MIN] [--agent CMD] [--max-wakes N]
#
#   --interval  minutes between wakes (default: the rules file's watchMinutes, overridable by
#               $NIGHTSHIFT_WATCH; 0 exits immediately — the "disabled" spelling)
#   --agent     replaces the host's own revival ladder with this command, invoked with the order as
#               its last argument and the project as cwd (the rules file's watchAgent, or tests)
#   --max-wakes bound the number of wakes (0 = unbounded; tests use this)
#
# Stand-down order, checked at every wake — the watchman never overrides a declared ending:
#   0. the armed marker is gone, or the pidfile is no longer this loop's -> down
#   1. stop-work order (STOP)                         -> down (STOP is the pause while armed); a host
#                                                        whose headless session meets no stop hook
#                                                        clocks it out first
#   2. shift ended (.ended, or no punch list)         -> down
#   3. the shift belongs to another host              -> down; its own watchman minds it
#   4. every box ticked                               -> one clock-out, then down (a crash at the
#                                                        finish line still gets receipts)
#   5. quitting time passed                           -> one clock-out, then down
#   6. clean session end (.session-end)               -> down; the owner closed it on purpose
#
# API outages: per wake, spawn attempts = watchRetrySeconds values + 1. A wake that fails entirely
# waits for the next one. When the limit that refused the work says so, the wait doubles, up to an
# hour, and the first sign of life or a revival puts it back to the configured interval.
# Exit: 0 stood down · 1 usage/lock · 7 wake cap (tests).
set -u

_ns_watch_here="${BASH_SOURCE[0]%/*}"; [ "$_ns_watch_here" != "${BASH_SOURCE[0]}" ] || _ns_watch_here=.
# The programs the adapters run sit beside lib.sh.
# shellcheck disable=SC2034 # read by the adapters
PROGRAMS="$_ns_watch_here/../../lib"
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_ns_watch_here/../../lib/lib.sh" # pure-bash path — no dirname dependency
# This host's own descriptor, held for the whole run: an update that removes this install still
# leaves the watchman able to find the one that replaced it.
# shellcheck source=plugins/nightshift/hosts/claude.sh
. "$_ns_watch_here/../../hosts/$WATCH_HOST.sh"
# shellcheck source=plugins/nightshift/runtime/shared/watchman-core.sh
. "$_ns_watch_here/watchman-core.sh"
# shellcheck source=plugins/nightshift/hooks/shared/gate-core.sh
. "$_ns_watch_here/../../hooks/shared/gate-core.sh"
: "${WATCH_HOST:?watchman-loop.sh is sourced by runtime/<host>/watchman.sh}"
ns_copy_serves_host "$_ns_watch_here/../.." "$WATCH_HOST" || exit 0

PROJECT="$PWD"
INTERVAL_MIN="${NIGHTSHIFT_WATCH:-}" # resolved from the rules file once the project is known
AGENT=""
AGENT_IS_DEFAULT=1
MAX_WAKES=0

usage() {
  awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"
  exit 1
}
while [ $# -gt 0 ]; do
  case "$1" in
    --project) need_value "$1" $#; PROJECT="$2"; shift 2 ;;
    --run) need_value "$1" $#; NIGHTSHIFT_RUN="$2"; export NIGHTSHIFT_RUN; shift 2 ;;
    --interval) need_value "$1" $#; INTERVAL_MIN="$2"; shift 2 ;;
    --agent) need_value "$1" $#; AGENT="$2"; AGENT_IS_DEFAULT=0; shift 2 ;;
    --max-wakes) need_value "$1" $#; MAX_WAKES="$2"; shift 2 ;;
    -h | --help) usage ;;
    *) printf 'watchman: unknown argument: %s\n' "$1" >&2; usage ;;
  esac
done

# The adapter's own path, canonical: the upgrade check finds the plugin root three levels above it.
NS_WATCHMAN_SCRIPT="$(cd -P "$_ns_watch_here/../$WATCH_HOST" 2>/dev/null && pwd)/watchman.sh"
# shellcheck disable=SC2034 # read by watchman-install.sh
NS_WATCHMAN_SELF_VERSION="$(ns_plugin_version "$(ns_plugin_root_from_script "$NS_WATCHMAN_SCRIPT")" "$WATCH_HOST")"

cd "$PROJECT" 2>/dev/null || { printf 'watchman: cannot cd to %s\n' "$PROJECT" >&2; exit 1; }
PROJECT="$PWD"
# shellcheck disable=SC2034 # read by gate-core.sh
PROJECT_DIR="$PROJECT"
NS="$PROJECT/.nightshift"
[ -d "$NS" ] || { printf 'watchman: no .nightshift at %s\n' "$PROJECT" >&2; exit 1; }
WORK_TARGET="$(ns_work_target "$PROJECT" 2>/dev/null || true)"
[ -n "$WORK_TARGET" ] || WORK_TARGET="$PROJECT"
STATE_KIND="$(ns_state_kind "$PROJECT")"
case "$STATE_KIND" in
  malformed | future)
    note unsupported-state "$STATE_KIND"
    printf 'watchman: %s\n' "$(ns_state_refuse_message "$STATE_KIND")" >&2
    exit 1
    ;;
esac

SETUP_HINT='run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex or Cursor)'
[ -n "$INTERVAL_MIN" ] || INTERVAL_MIN="$(rule "$PROJECT" watchMinutes "")"
case "$INTERVAL_MIN" in
  '' | *[!0-9]*)
    note unreadable-rules watchMinutes
    printf 'watchman: watchMinutes missing or not whole minutes — %s absent or incomplete; %s\n' "$(ns_layout_name "$NS" rules)" "$SETUP_HINT" >&2
    exit 1
    ;;
esac
[ "$INTERVAL_MIN" -gt 0 ] || exit 0 # 0 = disabled, by design

# An owner-supplied watchAgent replaces the host's ladder verbatim; empty keeps the ladder.
if [ "$AGENT_IS_DEFAULT" -eq 1 ]; then
  AGENT="$(rule "$PROJECT" watchAgent "${NIGHTSHIFT_WATCH_AGENT:-}")"
  [ -z "$AGENT" ] || AGENT_IS_DEFAULT=0
fi
RETRY_SPACING="$(rule "$PROJECT" watchRetrySeconds "${NIGHTSHIFT_WATCH_RETRY:-}")"
PROMPT_RESUME="$(ns_expand_injected_paths "$PROJECT" "$(rule "$PROJECT" revivalPrompt "${NIGHTSHIFT_REVIVAL_PROMPT:-}")")"
PROMPT_FRESH="$(ns_expand_injected_paths "$PROJECT" "$(rule "$PROJECT" freshRevivalPrompt "${NIGHTSHIFT_FRESH_PROMPT:-}")")"
NOTIFY="$(rule "$PROJECT" notifyCommand "${NIGHTSHIFT_NOTIFY_CMD:-}")" # empty = silent, a configured value

# shellcheck disable=SC2034 # read by watchman-core.sh, gate-core.sh and the adapters
declare PUNCH PIDFILE TICK ARMED SESSION_FILE SESSION_END ENDED DEADLINE STOP PARKING LOG LEASE
ns_layout_set PUNCH "$NS" punch-list
ns_layout_set PIDFILE "$NS" watchman
ns_layout_set TICK "$NS" watchman-tick
ns_layout_set ARMED "$NS" armed # read exactly as the hooks read it, so both agree on "a shift is running"
ns_layout_set SESSION_FILE "$NS" session
ns_layout_set SESSION_END "$NS" session-end
ns_layout_set ENDED "$NS" ended
ns_layout_set DEADLINE "$NS" deadline
ns_layout_set STOP "$NS" stop
ns_layout_set PARKING "$NS" parking-lot
ns_layout_set LOG "$NS" shift-log
ns_layout_set LEASE "$NS" lease

for _req in "watchRetrySeconds:$RETRY_SPACING" "revivalPrompt:$PROMPT_RESUME" "freshRevivalPrompt:$PROMPT_FRESH"; do
  if [ -z "${_req#*:}" ]; then
    note unreadable-rules "${_req%%:*}"
    printf 'watchman: %s missing — %s absent or incomplete; %s\n' "${_req%%:*}" "$(ns_layout_name "$NS" rules)" "$SETUP_HINT" >&2
    log_line "watchman: rules.json is missing ${_req%%:*} — cannot arm; $SETUP_HINT"
    exit 1
  fi
done

watch_setup

# One watchman per site, whichever host. A stale pidfile from a dead holder is taken over.
ns_watchman_claim "$PIDFILE" "$NS_WATCHMAN_SCRIPT" || exit 1
trap 'holds_pidfile && rm -f "$PIDFILE"' EXIT
# shellcheck disable=SC2034 # read by watchman-core.sh
WATCH_CLOCK="$(date +%s)"

# Set by an adapter when a revival is refused because the recorded scope cannot be reproduced.
# Retrying cannot change that answer, so the ladder stops instead of spending its rungs on it.
RECOVERY_REFUSED=0

ts() { date '+%Y-%m-%d %H:%M'; }

# The shift is done when every box is ticked and no ticked item still owes a blocking evidence file.
all_done() {
  [ "$(open_boxes)" -eq 0 ] && [ -z "$(ns_evidence_hold "$PROJECT" "$PUNCH" 2>/dev/null || true)" ]
}

# One clock-out for a shift that is over. Down whatever it returned, unless the session is still
# working, which waits for the next wake.
clock_out() { # <ticked|deadline|stop>
  local rc
  case "$1" in
    ticked) log_line "watchman: every box ticked but the shift never clocked out — $WATCH_CLOCK_OUT_HOW" ;;
    deadline) log_line "watchman: quitting time passed with the site quiet — $WATCH_CLOCK_OUT_HOW" ;;
    stop) log_line "watchman: stop-work order with the site quiet — $WATCH_CLOCK_OUT_HOW" ;;
  esac
  watch_clock_out "$1"
  rc=$?
  case "$rc" in
    0)
      case "$1" in
        ticked) note completed ;;
        deadline) note deadline ;;
        stop) note owner-stop ;;
      esac
      exit 0
      ;;
    2)
      [ "${NS_CLOCK_WAIT_SAID:-}" = 1 ] || log_line "watchman: clock-out waits — session still working"
      NS_CLOCK_WAIT_SAID=1
      return 0
      ;;
  esac
  note clock-out-failed
  [ "$rc" -eq 3 ] || log_line "watchman: clock-out attempt 1/1 returned without releasing the shift — standing down"
  exit 0
}

# Why the remaining attempts of a wake must hold: an owner acted, the shift ended, or the site came
# back to life. Empty when the ladder may go on.
hold_reason() {
  if [ -f "$STOP" ]; then printf 'stop-work order'; return; fi
  if { [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; } || [ ! -f "$PUNCH" ]; then printf 'shift ended'; return; fi
  if all_done; then printf 'all boxes ticked'; return; fi
  if ns_gate_deadline_passed; then printf 'deadline passed'; return; fi
  if [ -f "$SESSION_END" ] && [ ! -L "$SESSION_END" ]; then printf 'clean session end'; return; fi
  watch_verdict peek
  case "$WATCH_VERDICT" in
    alive) printf 'session activity' ;;
    esc) printf 'owner Esc' ;;
    tabs) printf 'a live %s session in the project' "$WATCH_HOST" ;;
    unavailable) printf 'process evidence unavailable' ;;
    wait) printf 'a usage limit that has not reset' ;;
    auto-continue) printf 'Claude Code waiting for the usage limit to reset' ;;
  esac
}

log_line "watchman armed · every ${INTERVAL_MIN}m"
watch_rebaseline
: >"$TICK" 2>/dev/null || true
wake=0
standby_prev=""
down_notified=0
LIMIT_FAR_RESET=""
BASE_SLEEP="${NIGHTSHIFT_WATCH_SLEEP:-$((INTERVAL_MIN * 60))}"
WAIT_MIN="$INTERVAL_MIN"
WAIT_CAP=60
[ "$WAIT_CAP" -ge "$INTERVAL_MIN" ] || WAIT_CAP="$INTERVAL_MIN"
back_off() {
  WAIT_MIN=$((WAIT_MIN * 2))
  [ "$WAIT_MIN" -le "$WAIT_CAP" ] || WAIT_MIN="$WAIT_CAP"
}
wake_wait() {
  case "$BASE_SLEEP" in
    '' | *[!0-9]*) printf '%s' "$BASE_SLEEP"; return ;; # not whole seconds — pass it through
  esac
  printf '%s' "$((BASE_SLEEP * WAIT_MIN / INTERVAL_MIN))"
}
# The end of every wake: the watchman's own writes never read as site life, and the cap ends tests.
end_wake() {
  # A worker that has been writing its transcript for 10 minutes with no hook gets one note.
  # The sample is this wake's, after a revival in the same wake has had its chance to grow the file.
  ns_watchman_hooks_observe
  watch_rebaseline
  : >"$TICK" 2>/dev/null || true
  if [ "$MAX_WAKES" -gt 0 ] && [ "$wake" -ge "$MAX_WAKES" ]; then exit 7; fi
}
standby() { # <verdict> <note> <line> [detail]
  note "$2" "${4:-}"
  [ "$standby_prev" = "$1" ] || log_line "watchman: $3"
  standby_prev="$1"
  down_notified=0
}

while :; do
  if [ "${NIGHTSHIFT_WATCH_IMMEDIATE:-}" = 1 ]; then
    unset NIGHTSHIFT_WATCH_IMMEDIATE
  else
    sleep "$(wake_wait)"
  fi
  wake=$((wake + 1))

  armed || stand_down_disarmed
  stand_down_blocked_worker
  holds_pidfile || stand_down_unclaimed
  if [ -f "$STOP" ] && [ "${WATCH_STOP_CLOCKS_OUT:-0}" != 1 ]; then
    note owner-stop
    log_line "watchman: stop-work order — standing down"
    exit 0
  fi
  if [ -f "$ENDED" ] && [ ! -L "$ENDED" ]; then note completed; exit 0; fi
  if [ ! -f "$PUNCH" ]; then note stand-down "punch list missing"; exit 0; fi
  # A record naming another host belongs to that host's watchman: reviving it here would spawn
  # this host's agent against a shift another agent is working.
  owner="$(ns_session_host "$NS")"
  if [ "$owner" != "$WATCH_HOST" ]; then
    note wrong-host "$owner"
    log_line "watchman: shift is owned by $owner — standing down"
    exit 0
  fi
  ns_watchman_settle "$WATCH_HOST"
  if [ "$?" -eq 1 ]; then
    end_wake
    continue
  fi
  if declare -F watch_hold >/dev/null && watch_hold; then
    end_wake
    continue
  fi
  clock_why=""
  if [ -f "$STOP" ]; then
    clock_why=stop
  elif all_done; then
    clock_why=ticked
  elif ns_gate_deadline_passed; then
    clock_why=deadline
  fi
  if [ -n "$clock_why" ]; then
    # A clock-out the host's agent runs would spend its one attempt on a usage limit that has not
    # reset: it waits for the reset, then clocks out. A session still working after its last tick
    # is left to finish: a second agent beside it would work the same files.
    if [ "${WATCH_STOP_CLOCKS_OUT:-0}" != 1 ]; then
      WATCH_LIMIT_RESET=""
      watch_verdict peek
      if [ "$WATCH_VERDICT" = alive ]; then
        [ "${NS_CLOCK_WAIT_SAID:-}" = 1 ] || log_line "watchman: clock-out waits — session still working"
        NS_CLOCK_WAIT_SAID=1
        end_wake
        continue
      fi
      if [ "$WATCH_VERDICT" = wait ]; then
        standby wait usage-limit "the session stopped on a usage limit that has not reset — the clock-out waits for the reset" "$WATCH_LIMIT_RESET"
        end_wake
        continue
      fi
    fi
    clock_out "$clock_why"
    end_wake
    continue
  fi
  if [ -f "$SESSION_END" ] && [ ! -L "$SESSION_END" ]; then
    note clean-session-end
    log_line "watchman: clean session end — the owner closed it; standing down (start re-arms)"
    exit 0
  fi

  # Revival needs strong positive evidence of death — the one truly harmful failure is a second
  # agent beside a living one, so every uncertain reading stands by.
  WATCH_LIMIT_RESET=""
  watch_verdict
  verdict="$WATCH_VERDICT"
  if [ "$verdict" = usage-limited ] || [ "$verdict" = idle ]; then
    if [ "$(rule "$PROJECT" watchAfterUsageLimit "${NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT:-}")" = false ]; then
      verdict='usage-limit'
    elif [ "$verdict" = usage-limited ]; then
      verdict=limited
    fi
  fi
  case "$verdict" in
    alive | esc | tabs) ns_idle_note_busy "$NS" ;;
  esac
  case "$verdict" in
    alive) ns_coordinator_clear "$NS" || true ;;
  esac
  coord="$(ns_coordinator_decide "$NS" "$PROJECT" "$verdict" "$(limit_record)" 2>/dev/null || printf 'stay')"
  case "$coord" in
    switch*)
      ns_coordinator_switch "$NS" "$PROJECT" "$coord" || true
      ;;
    hold*)
      hold_line="${coord#hold}"
      hold_line="${hold_line#$'\t'}"
      [ -n "$hold_line" ] || hold_line="waiting out a usage limit before moving the coordinator"
      standby hold usage-limit "$hold_line"
      end_wake
      continue
      ;;
  esac
  # A usage limit that resets further ahead than watchLimitMaxWaitHours is not waited out: the
  # watchman stands by for the owner and does not revive this limit, even once its reset comes
  # closer. Activity in the session ends that hold.
  case "$verdict" in
    alive) LIMIT_FAR_RESET="" ;;
    wait | auto-continue | idle | limited)
      if [ -z "$LIMIT_FAR_RESET" ]; then
        far_reset="${WATCH_LIMIT_RESET:-$(ns_coordinator_limit_reset "$WATCH_HOST" "$(limit_record)")}"
        ! ns_limit_reset_too_far "$PROJECT" "$far_reset" || LIMIT_FAR_RESET="$far_reset"
      fi
      [ -z "$LIMIT_FAR_RESET" ] || verdict='limit-far'
      ;;
  esac
  case "$verdict" in
    gone) exit 0 ;;
    alive)
      standby_prev=""
      down_notified=0
      WAIT_MIN="$INTERVAL_MIN" # the site answered; knock at the configured cadence again
      ;;
    esc)
      note esc-standby
      if [ "$standby_prev" != esc ]; then
        ns_usage_pause "$NS" "owner pressed Esc" || true
        log_line "watchman: owner pressed Esc — standing by, not resuming (STOP ends the shift; resuming re-arms)"
      fi
      standby_prev=esc
      down_notified=0
      ;;
    silent) standby silent silent-standby "the shift session is alive with a quiet transcript — long silent work; standing by" ;;
    tabs) standby tabs silent-standby "a $WATCH_HOST session is live in this project — standing by" ;;
    wait) standby wait usage-limit "the session stopped on a usage limit that has not reset — standing by until it does" "$WATCH_LIMIT_RESET" ;;
    auto-continue) standby auto-continue idle-after-limit "idle-after-limit — Claude Code is waiting for the usage limit to reset; standing by" "$WATCH_LIMIT_RESET" ;;
    usage-limit)
      if [ "$standby_prev" != usage-limit ]; then
        ns_usage_pause "$NS" "usage limit" || true
      fi
      standby usage-limit usage-limit "the session stopped on a usage limit and revival after a usage limit is off (watchAfterUsageLimit) — standing by for the owner" \
        "${WATCH_LIMIT_RESET:-revival after a usage limit is off}"
      ;;
    limit-far)
      if [ "$standby_prev" != limit-far ]; then
        ns_usage_pause "$NS" "usage limit" || true
      fi
      standby limit-far usage-limit "the usage limit resets $(ns_local_time "$LIMIT_FAR_RESET"), more than $(ns_limit_max_wait_hours "$PROJECT")h away (watchLimitMaxWaitHours) — not reviving; standing by for the owner" "$LIMIT_FAR_RESET"
      ;;
    unavailable) standby unavailable process-evidence-unavailable "process evidence unavailable — standing down, not reviving" ;;
    stuck) standby stuck idle-stuck "idle recovery failed twice — not reviving again" ;;
    wedge | limited | dead | idle)
      if ns_idle_revival_blocked "$NS"; then
        note idle-stuck
        standby_prev=stuck
        down_notified=0
        end_wake
        continue
      fi
      standby_prev=""
      sid="$(sid)"
      [ "$verdict" != wedge ] || log_line "watchman: probable wedge — the session sits at an errored turn with nobody there; reviving its conversation"
      [ "$verdict" != limited ] || log_line "watchman: the session's turn ended at a usage limit and nothing continued it — reviving its conversation"
      [ "$verdict" != idle ] || log_line "watchman: idle-after-limit — the conversation's turn ended at a usage limit and nothing continued it — reviving"
      attempt=0
      revived=1
      aborted=""
      LIMIT_HELD=0
      # shellcheck disable=SC2086  # RETRY_SPACING is a space-separated list; splitting is the point
      set -- $RETRY_SPACING ""
      total=$#
      for spacing in "$@"; do
        attempt=$((attempt + 1))
        # Disarming mid-ladder ends it here: the fresh-session rung, which starts a worker on
        # nothing but the punch list, must never fire at a site the owner just stood down.
        armed || stand_down_disarmed
        stand_down_blocked_worker
        if [ "$attempt" -gt 1 ]; then
          aborted="$(hold_reason)"
          if [ -n "$aborted" ]; then
            log_line "watchman: $aborted during retries — holding the remaining attempts"
            break
          fi
        fi
        if [ "$verdict" = idle ]; then
          log_line "watchman: idle-after-limit — resume attempt $attempt ($(watch_rung_label "$attempt" "$total"))"
        else
          log_line "watchman: site quiet ${INTERVAL_MIN}m+ with open boxes — resume attempt $attempt ($(watch_rung_label "$attempt" "$total"))"
        fi
        watch_spawn "$attempt" "$total"
        case "$?" in
          0) revived=0; ns_coordinator_clear "$NS" || true; break ;;
          2)
            aborted="session activity while the revival was prepared"
            log_line "watchman: $aborted — holding the remaining attempts"
            break
            ;;
        esac
        # A usage-limit verdict that is still at the limit has not moved, so the rest of this
        # wake's ladder would meet it again. A wedge keeps climbing: an unknown Codex reset is
        # a wedge, and that ladder is its retry.
        if [ "$verdict" = idle ] || [ "$verdict" = limited ]; then
          if ns_limit_turn_ended "$(ns_session_host "$NS")" "$(limit_record)"; then
            LIMIT_HELD=1
            break
          fi
        fi
        ns_coordinator_refuse "$NS" "$PROJECT" || true
        [ "$RECOVERY_REFUSED" -eq 0 ] || break
        # Re-baseline: the failed attempt may have written its own error into the session's record.
        watch_rebaseline
        [ -n "$spacing" ] || break
        sleep "$spacing"
      done
      # A ladder that revived nothing hands ownership back before the wake ends, so the recorded
      # conversation is never left waiting on a generation no process holds.
      if [ "$revived" -ne 0 ] && [ "$attempt" -gt 0 ]; then
        if declare -F watch_restore_lease >/dev/null; then
          watch_restore_lease || true
        else
          ns_lease_restore_interactive "$NS" || true
        fi
      fi
      [ -z "$aborted" ] || ns_idle_note_busy "$NS"
      # A successful revival is morning news, not a page: it is parked for the owner, as a
      # decision file when the workspace keeps them and as a parking-lot bullet otherwise.
      # The page is reserved for a dead session no attempt could bring back,
      # rung once per outage, not once per wake.
      if [ "$revived" -eq 0 ]; then
        ns_idle_after_revival "$NS" revived || true
        down_notified=0
        WAIT_MIN="$INTERVAL_MIN"
        if [ "$AGENT_IS_DEFAULT" -eq 1 ] && [ "$attempt" -ge "$total" ] && [ "$total" -gt 1 ]; then
          note fresh-fallback
        elif [ -z "$sid" ]; then
          note fresh-fallback
        elif [ "$verdict" = idle ]; then
          note idle-after-limit
        else
          note revived
        fi
        how="died"
        [ "$verdict" != wedge ] || how="stopped at an errored turn"
        [ "$verdict" != limited ] && [ "$verdict" != idle ] || how="stopped at a usage limit"
        line="$(watch_revived_notice "$how")"
        if [ -n "$line" ]; then
          ns_parking_add "$NS" "$(printf -- '- [notice] %s — %s' "$(ts)" "$line")" || true
        fi
      elif [ "$RECOVERY_REFUSED" -eq 1 ]; then
        # The ladder stopped because a revival was refused, not because its rungs ran out. The
        # reason already says which, and overwriting it with a retry count would lose it.
        :
      elif [ -z "$aborted" ]; then
        ns_idle_after_revival "$NS" failed
        if [ "$?" -ne 2 ]; then
          if [ "${LIMIT_HELD:-0}" -eq 1 ] || [ "$verdict" = idle ]; then
            note idle-after-limit "revival failed; knocking again"
          else
            note exhausted-retry
          fi
        fi
        # The child's own last line, when this host kept its output. No guess that the API is down.
        child_line="$(ns_watchman_child_last_line "$NS")"
        child_note=""
        [ -z "$child_line" ] || child_note=" (${child_line})"
        state_prefix=""
        [ "$verdict" != idle ] || state_prefix="idle-after-limit — "
        if [ "${LIMIT_HELD:-0}" -eq 1 ]; then
          log_line "watchman: the revival met the usage limit again — waiting for the reset, then trying again"
        elif watch_backoff_due; then
          back_off
          ns_usage_pause "$NS" "usage limit" || true
          log_line "watchman: ${state_prefix}all $attempt attempts failed${child_note} — backing off, knocking again in ${WAIT_MIN}m"
        else
          log_line "watchman: ${state_prefix}all $attempt attempts failed${child_note} — knocking again in ${WAIT_MIN}m"
        fi
        if [ "${LIMIT_HELD:-0}" -eq 0 ] && [ -n "$NOTIFY" ] && [ "$down_notified" -eq 0 ]; then
          down_notified=1
          resume="$(watch_resume_command)"
          summary="nightshift: the shift session is down and revival failed — it needs you${resume:+: $resume}"
          notify_rc=0
          NIGHTSHIFT_SUMMARY="$summary" sh -c "$NOTIFY" nightshift "$summary" >/dev/null 2>&1 || notify_rc=$?
          [ "$notify_rc" -eq 0 ] || log_line "watchman: notifyCommand exited $notify_rc"
        fi
      fi
      ;;
  esac
  end_wake
done
