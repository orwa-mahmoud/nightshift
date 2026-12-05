#!/usr/bin/env bash
# clock-out-gate.sh — the stop hook for every host, run through hooks/run.sh <host> clock-out-gate.
#
# The punch list is the only truth. Release order on every stop attempt:
#   1. stop-work order — .nightshift/STOP exists              -> release (open boxes stay open)
#   2. done            — zero open "- [ ]" (or no punch list), and no ticked item
#                        whose evidence check is block with a file still missing -> release
#   3. quitting time   — now past the deadline                -> write STOP, log, release
#   4. otherwise       — block, re-injecting the contract
#
# Stall guard: consecutive stop attempts with no progress are counted (progress = a tick or a
# commit in repository mode, or a tick or an artifact receipt in artifact mode). By default a
# stalled shift is HELD — every stallWarnEvery stuck attempts a stall warning lands in the shift
# log and the gate keeps blocking; only STOP, done, or the deadline release. Owner opt-in:
# stallMax N in the rules file auto-ends the shift (write STOP, log, release) after N stuck
# attempts — the file is guarded during a shift, so only a human chooses that.
#
# Quitting time and the stall opt-in are a whistle, not an axe: a stop hook can only run at a
# stop attempt, so neither can ever interrupt work mid-item.
#
# Every shift-ending release renders the owner view of the night to
# .nightshift/receipts/morning-<YYYY-MM-DD>-<shiftId>.md, fires notifyCommand once with a one-line
# summary, and snapshots .nightshift/ into its receipts repo when Setup created one. None of them
# can block the release.
set -u

# shellcheck disable=SC2034 # read by shared/prelude.sh
NS_HOOK_STOP=1
# shellcheck source=plugins/nightshift/hooks/shared/prelude.sh
. "${BASH_SOURCE[0]%/*}/shared/prelude.sh"
# shellcheck source=plugins/nightshift/hooks/shared/gate-core.sh
. "${BASH_SOURCE[0]%/*}/shared/gate-core.sh"

ns_hook_read_input "$@"
SID="$NS_IN_SESSION_ID"
TPATH="$NS_IN_TRANSCRIPT"

release() {
  ns_hook_emit_release
  exit 0
}
hold() {
  ns_hook_emit_block "$1"
  exit 0
}

HOST_DIR="$(ns_hook_project_dir)"
if ! PROJECT_DIR="$(ns_workspace_root "$HOST_DIR" 2>/dev/null)"; then
  hold "DO NOT STOP — .nightshift-link is invalid. Open the correct project task or repair the explicit link to an absolute workspace containing .nightshift/."
fi
STATE_KIND="$(ns_state_kind "$PROJECT_DIR")"
case "$STATE_KIND" in
  malformed | future) hold "DO NOT STOP — $(ns_state_refuse_message "$STATE_KIND")" ;;
esac
NS="$PROJECT_DIR/.nightshift"
STANDS_DOWN=0
if ns_host_has host_stands_down && host_stands_down "$NS" "$TPATH"; then
  STANDS_DOWN=1
fi
[ "$STANDS_DOWN" -eq 1 ] || ns_hook_copy_note "$NS" "$NS_HOST" "$SID" "$NS_PLUGIN_DIR"
# shellcheck disable=SC2034 # read by gate-core.sh
declare PUNCH STOP DEADLINE STALL ARMED LOG
# The run this session works on, before any file of one run is resolved.
ns_select_session_run "$NS" "$SID"
ns_rules_hold "$NS"
ns_layout_set PUNCH "$NS" punch-list
ns_layout_set STOP "$NS" stop
ns_layout_set DEADLINE "$NS" deadline
ns_layout_set STALL "$NS" stall
ns_layout_set ARMED "$NS" armed
ns_layout_set LOG "$NS" shift-log
# One copy: the rules file is the config; env vars are session-start overrides only. The
# shipped values live visibly in the file setup copies — no fallbacks hide here. A gate whose
# knobs are unreadable still gates (fail closed): the stall bookkeeping stands down loudly and
# the block carries the repair.
STALL_MAX="$(rule "$PROJECT_DIR" stallMax "${NIGHTSHIFT_STALL_MAX:-}")"
STALL_WARN="$(rule "$PROJECT_DIR" stallWarnEvery "${NIGHTSHIFT_STALL_WARN:-}")"
LONG_UNIT_WARN="$(rule "$PROJECT_DIR" longUnitWarnMinutes "${NIGHTSHIFT_LONG_UNIT_WARN:-}")"
STALL_OK=1
case "$STALL_MAX" in '' | *[!0-9]*) STALL_OK=0 ;; esac
case "$STALL_WARN" in '' | *[!0-9]* | 0) STALL_OK=0 ;; esac
GATE_MESSAGE="$(ns_expand_injected_paths "$PROJECT_DIR" "$(rule "$PROJECT_DIR" clockOutMessage "${NIGHTSHIFT_GATE_MESSAGE:-}")")"

# Only the Items list is the shift. A checkbox above it is prose — an owner's note, an example in
# the contract — and counting it would hold a session over something nobody queued. The heading
# must stand alone on its line, so the contract's inline `## Items` references never match.
# ns_gate_boxes reads those counts.

# Every ending runs through here. The shift is over by now — the marker is written and the site is
# disarmed — so asking the model to file is a request it can actually carry out, and the one hold
# left in a finished shift is that request. Asking is recorded, so the next stop releases either
# way: a session that could not file leaves the marker for the next explicit Archive rather than
# being held forever by a hook that cannot do the filing itself.
end_and_stop() {
  end_shift "$1"
  ending_hold="$(ns_gate_ending_hold "$NS")"
  if [ -n "$ending_hold" ]; then
    log_line "holding once so this shift's snags and filing are settled before the session ends"
    hold "$ending_hold"
  fi
  release
}

PUNCH_UNREADABLE=0
if ! ns_gate_boxes; then
  PUNCH_UNREADABLE=1
fi

# Record conversation continuity and claim the original process lease if hardhat did not already
# do it. A host that can vouch for its interactive process ancestry records that process; a
# watchman child must present its exact nonce + generation before this stop event may touch
# shared shift state.
CURRENT_PID=""
CURRENT_START=""
if [ "$NS_HOST_VOUCHES_ANCESTRY" = 1 ]; then
  ns_host_process "$NS_HOST" "$NS" "$$"
  CURRENT_PID="$NS_CURRENT_PID"
  CURRENT_START="$NS_CURRENT_START"
fi
# The shift has ended and the owner asked for filing. Hold the session once more so the model can
# file before it terminates — the shift is genuinely over by now, which is what makes filing legal
# and the request executable. Asking is recorded, so stopping again releases either way.
if ns_gate_filing_due "$NS"; then
  log_line "archive.automatic is on - holding once so this shift can be filed before the session ends"
  hold "$(ns_gate_filing_message "$NS")"
fi
# A shift exists because the owner started one, never because a list exists. Nightshift Start
# writes .shift-armed; without it the punch list is a to-do file and every session stops freely —
# including the one that just wrote the list while planning.
[ -f "$ARMED" ] || release

# An owner's interrupt releases without reinjecting or clocking out.
if ns_host_has host_stop_released && host_stop_released "$NS_IN_STOP_STATUS"; then
  release
fi

# STOP is an owner capability, not a worker capability. Any stop event may carry an existing
# owner-issued order through clock-out; process ownership must never make emergency stop unusable.
if [ -f "$STOP" ]; then
  if [ -d "$NS" ] && ns_lock "$NS"; then trap 'ns_unlock "$NS"' EXIT; fi
  # honor_stop ends the shift and terminates: every path through it releases or holds for filing.
  honor_stop
fi

# Another host's own copy owns a conversation this copy only overhears.
[ "$STANDS_DOWN" -eq 0 ] || release

# shellcheck disable=SC2034 # read by ownership.sh
LEASE_NONCE="${NIGHTSHIFT_LEASE_NONCE:-}"
# shellcheck disable=SC2034 # read by ownership.sh
LEASE_GENERATION="${NIGHTSHIFT_LEASE_GENERATION:-}"
ns_shift_unbound "$NS_HOST" gate
own_rc=$?
[ "$own_rc" -eq 1 ] && release
[ "$own_rc" -eq 2 ] && hold "$NS_SHIFT_FAIL"
if ! ns_session_present "$NS" && [ -n "$SID" ]; then
  SESSION_HOST="$NS_HOST"
  ! ns_host_has host_session_host || SESSION_HOST="$(host_session_host "$TPATH")"
  ns_session_claim "$NS" "$SID" "$TPATH" "$CURRENT_PID" "$CURRENT_START" "$SESSION_HOST" || true
fi
# A conversation the shift has moved away from stops freely; the shift lives on where it went.
if ns_host_has host_stale_origin && host_stale_origin "$NS" "$SID"; then
  release
fi
ns_shift_ownership "$NS_HOST" "$CURRENT_PID" "$CURRENT_START" gate
own_rc=$?
[ "$own_rc" -eq 1 ] && release
[ "$own_rc" -eq 2 ] && hold "$NS_SHIFT_FAIL"
# A helper run is let go at its first stop; its coordinator ticks the item.
if ns_gate_helper_done; then
  release
fi

# One writer per site from here down: the stall fingerprint, the stop/ended markers, and the
# receipts commit are read-modify-write against shared files, and two sessions can attempt to
# stop at once. An unlockable site is decided unlocked — the gate must answer, never queue.
if [ -d "$NS" ] && ns_lock "$NS"; then
  trap 'ns_unlock "$NS"' EXIT
fi

# What the shift has cost so far, closed off item by item. The gate sees ticked boxes rather than
# ticks, so it catches the marks up to them: everything spent between two ticks belongs to the
# item ticked second. It runs here, once this session has been shown to own the shift and holds
# the site's lock: a stop from a second conversation on the same workspace must leave the ledger
# exactly as it found it.
if [ "$PUNCH_UNREADABLE" -ne 1 ]; then
  USAGE_TRANSCRIPT=""
  [ "$NS_HOST_USAGE_SOURCE" != transcript ] || USAGE_TRANSCRIPT="$TPATH"
  ns_gate_usage_sync "$NS" "$PROJECT_DIR" "$PUNCH" "$TICKED" "$USAGE_TRANSCRIPT" || :
fi

# 1. Stop-work order — honor at once; open boxes are left open on purpose.
if [ -f "$STOP" ]; then
  honor_stop
fi

# 2. Done — no punch list at all, or every box ticked. An unreadable punch
# list is not zero open: do not release.
if [ "$PUNCH_UNREADABLE" -ne 1 ]; then
  if [ ! -f "$PUNCH" ] || [ "$OPEN" -eq 0 ]; then
    # A list that moved on the way to done is recorded, never refused.
    ns_punch_list_note "$NS" "$PUNCH" || :
    NS_EVIDENCE_NOTE="$(ns_evidence_park_unreadable "$NS" "$PROJECT_DIR" "$PUNCH")" || :
    [ -z "$NS_EVIDENCE_NOTE" ] || log_line "$NS_EVIDENCE_NOTE"
    NS_EVIDENCE_HOLD="$(ns_evidence_hold "$PROJECT_DIR" "$PUNCH")" || NS_EVIDENCE_HOLD=""
    if [ -n "$NS_EVIDENCE_HOLD" ]; then
      log_line "evidence missing — the done clock-out stays blocked until the named files are present"
      hold "$NS_EVIDENCE_HOLD"
    fi
    end_and_stop "shift done: $TICKED/$TOTAL"
  fi
fi

# 3. Quitting time — mechanical deadline. deadline_passed reads both the deadline file and the
# shift policy's deadlineEpoch and honours whichever is earlier when they disagree.
if deadline_passed; then
  log_line "quitting time — shift ended, $TICKED/$TOTAL done, items left open"
  printf 'deadline\n' >"$STOP"
  end_and_stop "quitting time: $TICKED/$TOTAL done, items left open"
fi

# A headless worker that was told to park what blocks it is let go at its next stop. The shift stays
# open; the watchman holds its revival until Start is run again. A turn that ended at a usage limit
# is not that worker: the hold is dropped and the stop is released so the watchman can retry after
# the reset.
if ns_gate_worker_release_due; then
  if ns_limit_turn_ended "$NS_HOST" "$TPATH"; then
    ns_clear_worker_block "$NS"
  else
    log_line "blocked worker released — it moved nothing since its launch; no revival until Start is run again"
    release
  fi
fi

# A usage limit the host says ends the turn whatever this gate answers: blocking would only spend
# the grace on re-prompts. The stop is released with the shift still armed and its boxes open; the
# watchman resumes the conversation once the limit lets it. The same release covers a limit the
# host's stop hook does not name itself (Codex, Cursor, or Claude's usage-limit API error).
if { ns_host_has host_stop_at_limit && host_stop_at_limit "$TPATH"; } ||
  ns_limit_turn_ended "$NS_HOST" "$TPATH"; then
  ns_usage_pause "$NS" "usage limit" || :
  log_line "usage limit — stop released with $OPEN open; the shift stays armed and the watchman resumes it after the reset"
  release
fi

# Stall guard — consecutive stop attempts with no progress. Progress = a box ticked OR a
# commit (repository) / artifact receipt (artifact mode), captured in the fingerprint; either
# resets the counter. Held by default: warn in the shift log every STALL_WARN stuck attempts and
# keep blocking. Auto-end only on the owner's stallMax opt-in.
if [ "$STALL_OK" -eq 1 ]; then
  FP="$TICKED:$(ns_gate_progress_token)"
  prev_fp=""
  prev_n=0
  if [ -f "$STALL" ] && [ ! -L "$STALL" ]; then
    prev_fp="$(sed -n '1p' "$STALL")"
    prev_n="$(sed -n '2p' "$STALL")"
    prev_n="${prev_n:-0}"
  fi
  if [ "$prev_fp" = "$FP" ]; then
    attempts=$((prev_n + 1))
  else
    attempts=1
  fi
  if [ "$STALL_MAX" -gt 0 ] 2>/dev/null; then
    if [ "$attempts" -ge "$STALL_MAX" ]; then
      log_line "stalled — auto-ended, $attempts attempts no progress, $TICKED/$TOTAL done, items left open"
      printf 'stalled\n' >"$STOP"
      end_and_stop "stalled: $TICKED/$TOTAL done, $attempts attempts no progress"
    fi
  elif [ "$attempts" -ge "$STALL_WARN" ]; then
    log_line "stall warning — session active, no durable checkpoint since the last $attempts stop attempts, $TICKED/$TOTAL done; keeping shift open"
    attempts=0
    if ns_gate_worker_blocked "$FP"; then BLOCKED_WORKER=1; fi
  fi
  [ -L "$STALL" ] && rm -f "$STALL"
  printf '%s\n%s\n' "$FP" "$attempts" >"$STALL"
else
  log_line "stall guard down — stallMax/stallWarnEvery unreadable ($(ns_layout_name "$NS" rules) absent or incomplete); run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex or Cursor)"
fi

if ns_long_unit_warn_due "$PROJECT_DIR" "$LONG_UNIT_WARN"; then
  log_line "long unit warning — live unit has run ${LONG_UNIT_WARN}m without a durable checkpoint; keeping shift open"
fi

if [ "${BLOCKED_WORKER:-0}" -eq 1 ]; then
  ns_gate_hold_worker_revival
  log_line "blocked worker — nothing moved since its launch; told to park what blocks it, released at its next stop"
  hold "$(ns_gate_blocked_worker_message)"
fi

# 4. Block, and re-inject the contract so the next turn resumes the shift. The reinjection text
# lives in the rules file (clockOutMessage) — the one copy, shipped in the template setup copies.
# The block itself never depends on config: an unreadable message still blocks, fail closed, with
# the repair named. A block that repeats a message the model read a few calls ago can say so in
# one line instead; the gate only shortens when it positively knows nothing moved. A list the
# owner changed is recorded in the shift log and answered with the whole reminder.
ns_punch_list_note "$NS" "$PUNCH" || :
NS_GATE_FP="$(ns_gate_reminder_fingerprint "$OPEN" "$TICKED" "$(ns_gate_open_item "$PUNCH")" \
  "$([ -f "$STOP" ] && printf yes || printf no)" \
  "$(deadline_passed && printf passed || printf pending)" \
  "$(ns_gate_stall_state "$STALL" "$STALL_WARN")" "$(ns_gate_list_fingerprint "$PUNCH")")"
if [ -z "$GATE_MESSAGE" ]; then
  GATE_MESSAGE="$(ns_expand_injected_paths "$PROJECT_DIR" "DO NOT STOP — the punch list ($(ns_layout_name "$NS" punch-list)) still has open items. Work them one at a time per its contract, run each item's gate, and tick only after completion; park owner decisions in $(ns_layout_name "$NS" parking-lot) and keep working. (nightshift: the full contract reinjection lives in $(ns_layout_name "$NS" rules) clockOutMessage — unreadable here; run Setup again: /nightshift:setup on Claude Code, or ask Nightshift to set up on Codex.)")"
fi
hold "$(ns_gate_reminder_text "$PROJECT_DIR" "$GATE_MESSAGE" "$OPEN" "$TICKED" \
  "$(ns_gate_open_item "$PUNCH")" "$NS_GATE_FP")"
