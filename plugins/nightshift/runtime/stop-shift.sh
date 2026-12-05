#!/usr/bin/env bash
# stop-shift.sh — issue a stop-work order. Hardhat stays until clock-out writes ENDED.
#
#   stop-shift.sh --project DIR [--reason TEXT] [--run NAME]
#
# --project is required. Does not use the current working directory. In a workspace that keeps
# runs, the stop-work order goes to the run named with --run, by NIGHTSHIFT_RUN, or the only one;
# with several runs and none named, nothing is stopped and the runs are listed. The shift log
# line is that reason, or "stopped by owner" when none was given. When the named run is a helper,
# its recorded worker is ended the way a shift ends its helpers, and this command waits until
# that process is gone. A shift's own worker is left to see the stop-work order.
#
# Exit: 0 stopped · 1 usage/resolve · 2 a watchman or helper worker could not be verified
# (the stop-work order is still written)
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"
# shellcheck source=plugins/nightshift/lib/control.sh
. "$_here/../lib/control.sh"

PROJECT=""
REASON="stopped by owner"
RUN_NAME=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'stop-shift: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    --run)
      [ $# -ge 2 ] || { printf 'stop-shift: --run needs a value\n' >&2; exit 1; }
      RUN_NAME="$2"
      shift 2
      ;;
    --reason)
      [ $# -ge 2 ] || { printf 'stop-shift: --reason needs a value\n' >&2; exit 1; }
      REASON="$2"
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'stop-shift: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done
[ -n "$PROJECT" ] || { printf 'stop-shift: --project is required\n' >&2; exit 1; }

# 0 once <pid> has exited, including a zombie this shell has not reaped yet. A live process,
# or one whose state cannot be read, is not exited.
ns_worker_exited() {
  local stat rc
  ns_pid_alive "$1"
  rc=$?
  case "$rc" in
    1 | 2) return 0 ;;
    0) ;;
    *) return 1 ;;
  esac
  stat="$(ps -o stat= -p "$1" 2>/dev/null | tr -d '[:space:]' || true)"
  case "$stat" in '' | Z*) return 0 ;; esac
  return 1
}

# Wait until the recorded worker has exited. A worker that ignores the stop signal is killed
# after a short grace, so the command does not return while that process is still running.
# 0 when it is gone. Never signals pid 0 or 1.
ns_wait_recorded_worker() {
  local pid="$1" n=0 pgid=""
  case "$pid" in '' | *[!0-9]* | 0 | 1) return 0 ;; esac
  # $_ is the last argument of the previous command, not a counter. A worker that has
  # already exited is the end state of this wait.
  if ns_worker_exited "$pid"; then
    printf 'already done: worker %s was already gone\n' "$pid"
    return 0
  fi
  while [ "$n" -lt 20 ]; do
    ns_worker_exited "$pid" && return 0
    sleep 0.1
    n=$((n + 1))
  done
  pgid="$(ps -o pgid= -p "$pid" 2>/dev/null | tr -d '[:space:]' || true)"
  if [ -n "$pgid" ] && [ "$pgid" = "$pid" ]; then
    kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || :
  else
    kill -KILL "$pid" 2>/dev/null || :
  fi
  n=0
  while [ "$n" -lt 20 ]; do
    ns_worker_exited "$pid" && return 0
    sleep 0.1
    n=$((n + 1))
  done
  return 1
}

# When <run> is a helper, end its recorded worker the way a shift ends its helpers, and wait
# until that process is gone. A helper whose worker is gone will not clock out, so the run is
# closed. 0 when the run is not a helper, or its worker is gone. 2 when the worker cannot be
# shown to be the one recorded, or it is still alive.
ns_stop_named_helper() {
  local ns="$1" run="$2" reason="$3" state="" pid=""
  [ -n "$run" ] || return 0
  # A workspace that keeps one shift has no helper run to end. A name in the environment is not one.
  ns_layout_per_run "$ns" punch-list || return 0
  ns_layout_helper_field "$ns" "$run" parent >/dev/null || return 0
  if NIGHTSHIFT_RUN="$run" ns_lease_valid "$ns" && [ -n "${NS_LEASE_PID:-}" ]; then
    if NIGHTSHIFT_RUN="$run" ns_recorded_process "$NS_LEASE_PID" "${NS_LEASE_START:-}"; then
      pid="$NS_LEASE_PID"
    fi
  fi
  state="$(ns_helper_stop "$ns" "$run" "$reason")" || return 2
  case "$state" in
    stopped | absent) ns_helper_close "$ns" "$run" || return 2 ;;
  esac
  if [ "$state" != stopped ]; then
    printf 'already done: helper %s was already stopped\n' "$run"
    return 0
  fi
  ns_wait_recorded_worker "$pid"
}

ns_control_stop "$PROJECT" "$REASON" "$RUN_NAME"
rc=$?
if [ "$rc" -eq 0 ] || [ "$rc" -eq 2 ]; then
  ns_stop_named_helper "${NS_CONTROL_NS:-}" "${NIGHTSHIFT_RUN:-}" "$REASON" || rc=2
fi
exit "$rc"
