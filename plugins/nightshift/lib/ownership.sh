#!/usr/bin/env bash
# Session, lease, and shift-ownership fencing shared by Nightshift hooks.

# The dispatch shims load this file alone, so it brings the host descriptor reader with it.
# shellcheck source=plugins/nightshift/lib/hosts.sh
declare -F ns_host_known >/dev/null 2>&1 || . "${BASH_SOURCE[0]%/*}/hosts.sh"

# Cross-session mutex over one .nightshift/. The claim is the holder's pid file, created with the
# shell's noclobber redirection: an exclusive create in bash itself, on every platform here (macOS
# has no flock, and a coreutils mkdir is not atomic everywhere — uutils' is not). A lock whose
# holder is provably dead is broken on sight. The wait is bounded because a Stop hook must never
# hang a session over bookkeeping: on timeout the caller proceeds without the lock, and the race
# window is merely what it was before locks existed.
_ns_lock_claim() { # $1 = the lock dir
  mkdir -p "$1" 2>/dev/null || return 1
  (set -o noclobber; printf '%s' "$$" >"$1/pid") 2>/dev/null
}

# ns_pid_lock <lock-dir> [tries] — claim the lock, breaking one whose holder is provably dead. Each
# try waits 0.2s, so the default ten bound the wait to about two seconds. Status 1 when still held.
ns_pid_lock() {
  local dir="$1" tries="${2:-10}" holder n=0
  mkdir -p "${dir%/*}" 2>/dev/null || :
  while [ "$n" -lt "$tries" ]; do
    n=$((n + 1))
    _ns_lock_claim "$dir" && return 0
    holder="$(cat "$dir/pid" 2>/dev/null)"
    case "$holder" in
      '' | *[!0-9]*) ;;
      *) kill -0 "$holder" 2>/dev/null || { rm -rf "$dir" 2>/dev/null; continue; } ;;
    esac
    sleep 0.2
  done
  return 1
}
ns_pid_unlock() { rm -rf "$1" 2>/dev/null; }

ns_lock() { # $1 = the .nightshift dir; bounded ~2s wait
  local dir
  ns_layout_set dir "$1" lock
  ns_pid_lock "$dir"
}
ns_unlock() { rm -rf "$(ns_layout_path "$1" lock)" 2>/dev/null; }

# One active shift may keep one conversation identity across several host processes. The
# conversation record preserves continuity; this lease fences the process that currently owns
# that conversation after a watchman revival. Its six lines are:
#   original session scope · host · generation · revival nonce · process pid · process start time
# The nonce is empty for the original interactive process. A watchman writes a new nonce and
# generation before every spawn, so an older process carrying the same session id is fenced.
ns_lease_lock() { # $1 = the .nightshift dir; bounded ~2s wait
  local dir
  ns_layout_set dir "$1" lease-lock
  ns_pid_lock "$dir"
}
ns_lease_unlock() { rm -rf "$(ns_layout_path "$1" lease-lock)" 2>/dev/null; }

ns_lease_safe_line() {
  case "$1" in
    *$'\n'* | *$'\r'*) return 1 ;;
  esac
  return 0
}

ns_session_write() { # <ns> <sid> <transcript> <pid> <start> <host> <tmp>; validates and writes tmp
  local ns="$1" sid="$2" transcript="$3" pid="$4" start="$5" host="$6" tmp="$7"
  [ -d "$ns" ] && [ -n "$sid" ] || return 1
  ns_lease_safe_line "$sid" && ns_lease_safe_line "$transcript" \
    && ns_lease_safe_line "$pid" && ns_lease_safe_line "$start" || return 1
  case "$pid" in *[!0-9]*) return 1 ;; esac
  ns_host_known "$host" || return 1
  (umask 077; printf '%s\n%s\n%s\n%s\n%s\n' \
    "$sid" "$transcript" "$pid" "$start" "$host" >"$tmp") || {
    rm -f "$tmp"
    return 1
  }
}

ns_session_claim() { # <ns> <sid> <transcript> <pid> <start> <host>; complete file appears atomically
  local ns="$1" rec tmp rc
  ns_layout_set rec "$ns" session
  mkdir -p "${rec%/*}" 2>/dev/null || :
  tmp="$rec.tmp.$$.$RANDOM"
  ns_session_write "$ns" "$2" "$3" "$4" "$5" "$6" "$tmp" || return 1
  [ -L "$rec" ] && rm -f "$rec"
  ln "$tmp" "$rec" 2>/dev/null
  rc=$?
  rm -f "$tmp"
  return "$rc"
}

# Replace an existing conversation record. Claim creates; this updates the bound session
# after a revival or interactive reclaim without losing the race to a second first-writer.
ns_session_replace() { # <ns> <sid> <transcript> <pid> <start> <host>
  local ns="$1" rec tmp
  ns_layout_set rec "$ns" session
  tmp="$rec.tmp.$$.$RANDOM"
  ns_session_write "$ns" "$2" "$3" "$4" "$5" "$6" "$tmp" || return 1
  mv -f "$tmp" "$rec"
}

# Prefer the recorded host pid when it is still the same process; otherwise walk ancestry.
# Sets NS_CURRENT_PID and NS_CURRENT_START for the caller.
# shellcheck disable=SC2034
ns_host_process() { # <host> <ns> <fallback-pid>
  local rec_pid rec_start live
  NS_CURRENT_PID=""
  NS_CURRENT_START=""
  # A revival is a second process for the recorded conversation; the recorded pid is the first one,
  # which may still be alive. It finds its own process.
  rec_pid=""
  [ "${NIGHTSHIFT_REVIVAL:-}" = "1" ] || rec_pid="$(ns_session_line "$2" 3 | tr -d '[:space:]')"
  rec_start="$(ns_session_line "$2" 4)"
  case "$rec_pid" in
    '' | *[!0-9]*) ;;
    *)
      if [ "$rec_pid" -gt 1 ] && kill -0 "$rec_pid" 2>/dev/null; then
        live="$(ns_process_start "$rec_pid" 2>/dev/null || true)"
        if [ -n "$live" ] && [ "$live" = "$rec_start" ]; then
          NS_CURRENT_PID="$rec_pid"
          NS_CURRENT_START="$rec_start"
          return 0
        fi
      fi
      ;;
  esac
  NS_CURRENT_PID="$(ns_ancestor_pid "$1" "$3" 2>/dev/null || true)"
  [ -z "$NS_CURRENT_PID" ] || NS_CURRENT_START="$(ns_process_start "$NS_CURRENT_PID" 2>/dev/null || true)"
}

ns_lease_load() { # $1 = the .nightshift dir; one descriptor gives one coherent snapshot
  local f _
  ns_layout_set f "$1" lease
  NS_LEASE_SID=""
  NS_LEASE_HOST=""
  NS_LEASE_GENERATION=""
  NS_LEASE_NONCE=""
  NS_LEASE_PID=""
  NS_LEASE_START=""
  [ -f "$f" ] && [ ! -L "$f" ] && [ -r "$f" ] || return 1
  {
    IFS= read -r NS_LEASE_SID &&
      IFS= read -r NS_LEASE_HOST &&
      IFS= read -r NS_LEASE_GENERATION &&
      IFS= read -r NS_LEASE_NONCE &&
      IFS= read -r NS_LEASE_PID &&
      IFS= read -r NS_LEASE_START || return 1
    if IFS= read -r _; then return 1; fi
  } <"$f"
  # Native Windows writers use CRLF; read -r keeps the CR and the line checks refuse it.
  NS_LEASE_SID="${NS_LEASE_SID%$'\r'}"
  NS_LEASE_HOST="${NS_LEASE_HOST%$'\r'}"
  NS_LEASE_GENERATION="${NS_LEASE_GENERATION%$'\r'}"
  NS_LEASE_NONCE="${NS_LEASE_NONCE%$'\r'}"
  NS_LEASE_PID="${NS_LEASE_PID%$'\r'}"
  NS_LEASE_START="${NS_LEASE_START%$'\r'}"
  ns_lease_safe_line "$NS_LEASE_SID" && ns_lease_safe_line "$NS_LEASE_HOST" \
    && ns_lease_safe_line "$NS_LEASE_GENERATION" && ns_lease_safe_line "$NS_LEASE_NONCE" \
    && ns_lease_safe_line "$NS_LEASE_PID" && ns_lease_safe_line "$NS_LEASE_START" || return 1
  ns_host_known "$NS_LEASE_HOST" || return 1
  case "$NS_LEASE_GENERATION" in '' | *[!0-9]*) return 1 ;; esac
  [ "$NS_LEASE_GENERATION" -gt 0 ] 2>/dev/null || return 1
  ns_ascii_only "$NS_LEASE_NONCE" lower upper digit ._- || return 1
  case "$NS_LEASE_PID" in *[!0-9]*) return 1 ;; esac
  [ -n "$NS_LEASE_PID" ] || [ -z "$NS_LEASE_START" ] || return 1
  [ -n "$NS_LEASE_SID" ] || [ -n "$NS_LEASE_NONCE" ] || return 1
  return 0
}
ns_lease_valid() { ns_lease_load "$1"; }

ns_lease_write_unlocked() { # <ns> <sid> <host> <generation> <nonce> <pid> <start>
  local ns="$1" sid="$2" host="$3" generation="$4" nonce="$5" pid="$6" start="$7" lease tmp
  ns_layout_set lease "$ns" lease
  ns_lease_safe_line "$sid" && ns_lease_safe_line "$start" || return 1
  ns_host_known "$host" || return 1
  case "$generation" in '' | *[!0-9]*) return 1 ;; esac
  [ "$generation" -gt 0 ] 2>/dev/null || return 1
  ns_ascii_only "$nonce" lower upper digit ._- || return 1
  case "$pid" in *[!0-9]*) return 1 ;; esac
  [ -n "$sid" ] || [ -n "$nonce" ] || return 1
  [ -n "$pid" ] || [ -z "$start" ] || return 1
  tmp="$lease.tmp.$$.$RANDOM"
  (umask 077; printf '%s\n%s\n%s\n%s\n%s\n%s\n' \
    "$sid" "$host" "$generation" "$nonce" "$pid" "$start" >"$tmp") || {
    rm -f "$tmp"
    return 1
  }
  mv -f "$tmp" "$lease" || {
    rm -f "$tmp"
    return 1
  }
}

ns_lease_claim_initial() { # <ns> <sid> <host> <pid> <start>
  local ns="$1" sid="$2" host="$3" pid="$4" start="$5" rc lease
  [ -n "$sid" ] || return 1
  ns_layout_set lease "$ns" lease
  ns_lease_lock "$ns" || return 2
  if [ -e "$lease" ] || [ -L "$lease" ]; then
    ns_lease_valid "$ns"
    rc=$?
    ns_lease_unlock "$ns"
    return "$rc"
  fi
  ns_lease_write_unlocked "$ns" "$sid" "$host" 1 "" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

ns_lease_takeover() { # <ns> <possibly-empty-sid> <host>; prints: generation nonce
  local ns="$1" sid="$2" host="$3" generation=0 nonce rc existing_sid lease
  ns_layout_set lease "$ns" lease
  ns_lease_lock "$ns" || return 2
  if [ -e "$lease" ] || [ -L "$lease" ]; then
    if ! ns_lease_valid "$ns"; then
      ns_lease_unlock "$ns"
      return 1
    fi
    existing_sid="$NS_LEASE_SID"
    [ -z "$existing_sid" ] || sid="$existing_sid"
    generation="$NS_LEASE_GENERATION"
  fi
  generation=$((generation + 1))
  nonce="$host.$generation.$$.$RANDOM.$RANDOM"
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$generation" "$nonce" "" ""
  rc=$?
  ns_lease_unlock "$ns"
  [ "$rc" -eq 0 ] || return "$rc"
  printf '%s %s' "$generation" "$nonce"
}

ns_lease_nonce_matches() { # <ns> <host> <nonce> <generation>; ignores sid for fresh fallback
  local ns="$1" host="$2" nonce="$3" generation="$4"
  [ -n "$nonce" ] && [ -n "$generation" ] || return 1
  ns_lease_load "$ns" || return 1
  [ "$NS_LEASE_HOST" = "$host" ] || return 1
  [ "$NS_LEASE_GENERATION" = "$generation" ] || return 1
  [ "$NS_LEASE_NONCE" = "$nonce" ]
}

ns_lease_rebind_session() { # <ns> <sid> <host> <nonce> <generation>; fills an empty scope
  local ns="$1" sid="$2" host="$3" nonce="$4" generation="$5" scope pid start rc
  [ -n "$sid" ] || return 1
  ns_lease_lock "$ns" || return 2
  if ! ns_lease_nonce_matches "$ns" "$host" "$nonce" "$generation"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  scope="$NS_LEASE_SID"
  [ -n "$scope" ] || scope="$sid"
  pid="$NS_LEASE_PID"
  start="$NS_LEASE_START"
  ns_lease_write_unlocked "$ns" "$scope" "$host" "$generation" "$nonce" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

ns_lease_attach_process() { # <ns> <host> <nonce> <generation> <pid> <start>
  local ns="$1" host="$2" nonce="$3" generation="$4" pid="$5" start="$6" sid rc
  ns_lease_lock "$ns" || return 2
  if ! ns_lease_nonce_matches "$ns" "$host" "$nonce" "$generation"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  sid="$NS_LEASE_SID"
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$generation" "$nonce" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

ns_lease_reclaim_interactive() { # <ns> <sid> <host> <old-generation> <pid> <start>
  local ns="$1" sid="$2" host="$3" old_generation="$4" pid="$5" start="$6"
  local lease_sid lease_host generation nonce old_pid old_start rc
  [ -n "$pid" ] || return 1
  ns_lease_lock "$ns" || return 2
  if ! ns_lease_valid "$ns"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  lease_sid="$NS_LEASE_SID"
  lease_host="$NS_LEASE_HOST"
  generation="$NS_LEASE_GENERATION"
  nonce="$NS_LEASE_NONCE"
  old_pid="$NS_LEASE_PID"
  old_start="$NS_LEASE_START"
  if [ "$lease_sid" != "$sid" ] || [ "$lease_host" != "$host" ] \
    || [ "$generation" != "$old_generation" ] || [ -n "$nonce" ]; then
    ns_lease_unlock "$ns"
    return 1
  fi
  ns_recorded_process "$old_pid" "$old_start"
  rc=$?
  if [ "$rc" -ne 1 ]; then
    ns_lease_unlock "$ns"
    return 1
  fi
  generation=$((generation + 1))
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$generation" "" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

# Take back a lease whose recovery holder is gone. A revival carries a nonce and the pid of
# the process it fenced the site for; when that process is provably dead the site has no owner,
# and the conversation the record names may resume it at the next generation with an empty
# nonce and its own process. Provable death only, under the lease lock: an unreadable pid, an
# empty one, or a process the host cannot classify all leave the lease alone. A recovery lease
# that names the caller's own process holds nothing against it either: that is the recorded
# conversation itself, and waiting for it to die would fence it for good.
ns_lease_reclaim_recorded() { # <ns> <sid> <host> <pid> <start>
  local ns="$1" sid="$2" host="$3" pid="$4" start="$5" generation reclaimed rc why
  [ -n "$sid" ] || return 1
  ns_lease_lock "$ns" || return 1
  if ! ns_lease_valid "$ns"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  if [ "$NS_LEASE_HOST" != "$host" ] || [ -z "$NS_LEASE_NONCE" ] || [ -z "$NS_LEASE_PID" ]; then
    ns_lease_unlock "$ns"
    return 1
  fi
  why="after a dead recovery attempt"
  if [ -n "$pid" ] && [ "$NS_LEASE_PID" = "$pid" ] && [ "$NS_LEASE_START" = "$start" ]; then
    why="from a recovery lease that named its own process"
  else
    ns_recorded_process "$NS_LEASE_PID" "$NS_LEASE_START"
    rc=$?
    if [ "$rc" -ne 1 ]; then
      ns_lease_unlock "$ns"
      return 1
    fi
  fi
  generation="$NS_LEASE_GENERATION"
  reclaimed=$((generation + 1))
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$reclaimed" "" "$pid" "$start"
  rc=$?
  ns_lease_unlock "$ns"
  [ "$rc" -eq 0 ] || return 1
  ns_shift_log "$ns" "lease reclaimed by the recorded conversation $why (generation $generation → $reclaimed)"
  return 0
}

ns_lease_allows() { # <ns> <sid> <host> <pid> <start> <nonce> <generation>
  local ns="$1" sid="$2" host="$3" pid="$4" start="$5" nonce="$6" generation="$7"
  local lease_sid lease_host lease_generation lease_nonce lease_pid lease_start rc
  ns_lease_load "$ns" || return 2
  lease_sid="$NS_LEASE_SID"
  lease_host="$NS_LEASE_HOST"
  lease_generation="$NS_LEASE_GENERATION"
  lease_nonce="$NS_LEASE_NONCE"
  lease_pid="$NS_LEASE_PID"
  lease_start="$NS_LEASE_START"
  [ "$lease_host" = "$host" ] || return 1
  if [ -n "$lease_nonce" ]; then
    if [ "$nonce" = "$lease_nonce" ] && [ "$generation" = "$lease_generation" ]; then
      return 0
    fi
    return 1
  fi
  [ "$lease_sid" = "$sid" ] || return 1
  [ -z "$nonce" ] && [ -z "$generation" ] || return 1
  [ -n "$lease_pid" ] || return 0 # Codex cannot vouch for an interactive process pid.
  if [ -n "$pid" ] && [ "$pid" = "$lease_pid" ]; then
    ns_recorded_process "$lease_pid" "$lease_start"
    return
  fi
  [ -n "$pid" ] || return 1
  ns_recorded_process "$lease_pid" "$lease_start"
  rc=$?
  [ "$rc" -eq 1 ] || return 1
  ns_lease_reclaim_interactive "$ns" "$sid" "$host" "$lease_generation" "$pid" "$start"
}

ns_lease_release() { # $1 = the .nightshift dir
  local ns="$1" rc
  ns_lease_lock "$ns" || return 1
  rm -f "$(ns_layout_path "$ns" lease)"
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

ns_lease_release_retry() { # $1 = the .nightshift dir
  ns_lease_release "$1" && return 0
  sleep 0.2
  ns_lease_release "$1"
}

# One ownership protocol for every host hook. Wrappers claim the first session and emit
# the host-specific deny/pass. Unbound runs before that claim; rebind runs after it;
# authorize runs after Start's binding probe so a losing Start cannot pass as a helper.
# Uses NS, SID, TPATH, LEASE_NONCE, LEASE_GENERATION, NIGHTSHIFT_REVIVAL.
# Sets NS_SHIFT_REC and NS_SHIFT_FAIL.
# Returns 0 = continue as owner, 1 = pass through, 2 = fail closed.
# shellcheck disable=SC2034
ns_shift_unbound() { # <host> <mode:hardhat|gate> [binding-probe:0|1]
  local host="$1" mode="$2" probe="${3:-0}" bound scope=""
  : "${LEASE_NONCE:=}" "${LEASE_GENERATION:=}"
  NS_SHIFT_FAIL=""
  bound="$(ns_session_line "$NS" 1)"
  [ -z "$bound" ] || return 0
  if ns_lease_load "$NS"; then
    if [ -n "$NS_LEASE_NONCE" ]; then
      local recovering="BLOCKED: this shift is being recovered before its new conversation is bound. Reopen the recorded conversation and retry after recovery."
      # A recovery worker is on its way and has not bound yet. Only what could be that worker is
      # held: the conversation the lease resumes, an older revival child, and a payload that names
      # no conversation. Every other conversation in the project is not the shift's and works.
      if [ "${NIGHTSHIFT_REVIVAL:-}" != "1" ]; then
        if [ "$mode" = hardhat ] && { [ -z "${SID:-}" ] || [ "$SID" = "$NS_LEASE_SID" ]; }; then
          NS_SHIFT_FAIL="$recovering"
          return 2
        fi
        return 1
      fi
      if ! ns_lease_nonce_matches "$NS" "$host" "$LEASE_NONCE" "$LEASE_GENERATION"; then
        if [ "$mode" = hardhat ]; then
          NS_SHIFT_FAIL="$recovering"
          return 2
        fi
        return 1
      fi
      return 0
    fi
    scope="$NS_LEASE_SID"
  fi
  # No conversation is recorded. Start's binding probe writes that record right after arming, so a
  # Stop or a tool call from any other conversation is not the shift's: a Start interrupted before
  # its probe, or a stop-work order that dropped the record, leaves the site to no one. The
  # conversation the lease still names may record itself again, and rebind judges a revival child.
  # A payload that names no conversation cannot be told apart, so rebind and authorize judge it.
  [ -n "${SID:-}" ] || return 0
  [ "$probe" = 1 ] && return 0
  [ "${NIGHTSHIFT_REVIVAL:-}" = "1" ] && return 0
  [ -n "$scope" ] && [ "$scope" = "$SID" ] && return 0
  return 1
}

# 0 when the recorded pid is not another live worker: nobody was recorded, the pid is
# this caller, or the process is provably dead. 1 when it is alive, or the host cannot say.
_ns_lease_pid_clear() { # <recorded-pid> <recorded-start> <caller-pid>
  local recorded="$1" recorded_start="$2" self="$3" rc=0
  [ -n "$recorded" ] || return 0
  if [ -n "$self" ] && [ "$recorded" = "$self" ]; then
    return 0
  fi
  ns_recorded_process "$recorded" "$recorded_start"
  rc=$?
  [ "$rc" -eq 1 ]
}

# Rebuild a lease the shift can no longer use. Proves, from the pids recorded in the lease,
# .shift-session and the watchman, that no other worker is alive. A live pid that is not this
# caller, a pid the host cannot classify, or a record that cannot be read leaves the lease
# untouched. Otherwise the existing stale reset and the initial claim write a new lease, and
# one shift-log line records it.
# 0 rebuilt · 1 left alone
ns_lease_recover() { # <ns> <sid> <host> <pid> <start>
  local ns="$1" sid="$2" host="$3" self="$4" self_start="$5"
  local lease session watchman pid="" start="" fields
  [ -n "$sid" ] || return 1
  ns_host_known "$host" || return 1

  ns_layout_set lease "$ns" lease
  if [ -e "$lease" ] || [ -L "$lease" ]; then
    if [ -L "$lease" ]; then
      :
    elif [ ! -r "$lease" ]; then
      return 1
    elif ns_lease_load "$ns"; then
      _ns_lease_pid_clear "$NS_LEASE_PID" "$NS_LEASE_START" "$self" || return 1
    fi
  fi

  ns_layout_set session "$ns" session
  if [ -e "$session" ] || [ -L "$session" ]; then
    if [ -L "$session" ] || [ ! -r "$session" ]; then
      return 1
    fi
    pid="$(ns_session_line "$ns" 3 | tr -d '[:space:]')"
    start="$(ns_session_line "$ns" 4 | tr -d '\r')"
    _ns_lease_pid_clear "$pid" "$start" "$self" || return 1
  fi

  ns_layout_set watchman "$ns" watchman
  if [ -e "$watchman" ] || [ -L "$watchman" ]; then
    if [ -L "$watchman" ] || [ ! -f "$watchman" ] || [ ! -r "$watchman" ]; then
      return 1
    fi
    fields="$(ns_watchman_pidfile_read "$watchman" 2>/dev/null)" || return 1
    pid="${fields%%$'\t'*}"
    fields="${fields#*$'\t'}"
    start="${fields%%$'\t'*}"
    start="${start%$'\r'}"
    _ns_lease_pid_clear "$pid" "$start" "$self" || return 1
  fi

  ns_lease_reset_stale "$ns" || return 1
  ns_lease_claim_initial "$ns" "$sid" "$host" "$self" "$self_start" || return 1
  ns_shift_log "$ns" "lease rebuilt; no other worker was alive"
  return 0
}

# 0 when the lease was rebuilt and the caller should continue. Otherwise the refusal stands:
# hardhat fails closed, and the clock-out gate lets the turn end.
# shellcheck disable=SC2034 # NS_SHIFT_FAIL is read by the caller
ns_shift_recover_or_refuse() { # <mode> <hardhat-message> <host> <pid> <start> <sid>
  if ns_lease_recover "$NS" "$6" "$3" "$4" "$5"; then
    return 0
  fi
  if [ "$1" = hardhat ]; then
    NS_SHIFT_FAIL="$2"
    return 2
  fi
  return 1
}

# shellcheck disable=SC2034
ns_shift_rebind() { # <host> <pid> <start> <mode:hardhat|gate>
  local host="$1" pid="$2" start="$3" mode="$4"
  local rec session_pid transcript
  : "${LEASE_NONCE:=}" "${LEASE_GENERATION:=}"
  NS_SHIFT_REC=""
  NS_SHIFT_FAIL=""

  rec="$(ns_session_line "$NS" 1)"
  if [ "${NIGHTSHIFT_REVIVAL:-}" = "1" ]; then
    if ! ns_lease_nonce_matches "$NS" "$host" "$LEASE_NONCE" "$LEASE_GENERATION"; then
      if [ "$mode" = hardhat ]; then
        NS_SHIFT_FAIL="BLOCKED: this recovered worker no longer owns the shift. Reopen the recorded conversation instead of continuing an older process."
        return 2
      fi
      return 1
    fi
    if [ -n "${SID:-}" ]; then
      if [ -z "$NS_LEASE_SID" ]; then
        if ! ns_lease_rebind_session "$NS" "$SID" "$host" "$LEASE_NONCE" "$LEASE_GENERATION"; then
          ns_shift_recover_or_refuse "$mode" \
            "BLOCKED: the shift process lease could not bind the recovered conversation. Issue STOP from another session, then run Start again." \
            "$host" "$pid" "$start" "$SID" || return $?
        fi
      fi
      session_pid="$(ns_session_line "$NS" 3 | tr -d '[:space:]')"
      if [ "$rec" != "$SID" ] || { [ -n "$pid" ] && [ "$session_pid" != "$pid" ]; }; then
        transcript="${TPATH:-$(ns_session_line "$NS" 2)}"
        if ! ns_session_replace "$NS" "$SID" "$transcript" "$pid" "$start" "$host"; then
          ns_shift_recover_or_refuse "$mode" \
            "BLOCKED: the recovered conversation could not update .shift-session. Issue STOP from another session, then run Start again." \
            "$host" "$pid" "$start" "$SID" || return $?
        fi
      fi
      if [ -n "$pid" ]; then
        if ! ns_lease_load "$NS"; then
          ns_shift_recover_or_refuse "$mode" \
            "BLOCKED: the recovered process lease became unreadable. Issue STOP from another session, then run Start again." \
            "$host" "$pid" "$start" "$SID" || return $?
          if ! ns_lease_load "$NS"; then
            if [ "$mode" = hardhat ]; then
              NS_SHIFT_FAIL="BLOCKED: the recovered process lease became unreadable. Issue STOP from another session, then run Start again."
              return 2
            fi
            return 1
          fi
        fi
        if [ "$NS_LEASE_PID" != "$pid" ]; then
          if ! ns_lease_attach_process "$NS" "$host" "$LEASE_NONCE" "$LEASE_GENERATION" "$pid" "$start"; then
            if [ "$mode" = hardhat ]; then
              NS_SHIFT_FAIL="BLOCKED: the recovered process could not refresh its shift lease. Reopen the recorded conversation."
              return 2
            fi
            return 1
          fi
        fi
      fi
      rec="$SID"
    fi
  fi

  NS_SHIFT_REC="$rec"
  return 0
}

# shellcheck disable=SC2034
ns_shift_authorize() { # <host> <pid> <start> <mode:hardhat|gate>
  local host="$1" pid="$2" start="$3" mode="$4"
  local rec session_pid lease_scope check_sid lease_rc transcript worker lease_file adopt
  : "${LEASE_NONCE:=}" "${LEASE_GENERATION:=}"
  NS_SHIFT_FAIL=""
  rec="${NS_SHIFT_REC:-$(ns_session_line "$NS" 1)}"

  lease_scope=""
  if ns_lease_valid "$NS"; then lease_scope="$NS_LEASE_SID"; fi
  worker=""
  if [ "$(ns_host_field "$host" CLI_WORKER)" = 1 ]; then
    worker="$(ns_cursor_worker_id "$NS")"
  fi
  if [ -n "$rec" ] && [ -n "${SID:-}" ] && [ "$SID" != "$rec" ] \
    && [ "$SID" != "$lease_scope" ] && [ "$SID" != "$worker" ] \
    && [ "${NIGHTSHIFT_REVIVAL:-}" != "1" ]; then
    return 1
  fi

  if [ -z "$rec" ]; then
    return 0
  fi

  check_sid="${SID:-$rec}"
  ns_layout_set lease_file "$NS" lease
  if [ ! -e "$lease_file" ] && [ ! -L "$lease_file" ]; then
    if ! ns_lease_claim_initial "$NS" "$rec" "$host" "$pid" "$start"; then
      ns_shift_recover_or_refuse "$mode" \
        "BLOCKED: the shift process lease could not be created. Issue STOP from another session, then run Start again." \
        "$host" "$pid" "$start" "$rec" || return $?
    fi
  elif adopt="$(ns_host_field "$host" ADOPTS_LEASE_FROM)" && [ -n "$adopt" ] && ns_lease_valid "$NS" \
    && [ "$NS_LEASE_HOST" = "$adopt" ] && [ "$NS_LEASE_SID" = "$rec" ] \
    && [ -z "$NS_LEASE_NONCE" ] && [ -z "${LEASE_NONCE:-}" ]; then
    # Another host's hooks also ran in this conversation and leased under that host's name while
    # .shift-session already names this one (Cursor IDE runs the Claude marketplace hooks).
    # Reclaim so this host's own hardhat owns the shift.
    if ! ns_lease_lock "$NS"; then
      ns_shift_recover_or_refuse "$mode" \
        "BLOCKED: the shift process lease could not be reclaimed for $(ns_host_field "$host" TITLE). Issue STOP from another session, then run Start again." \
        "$host" "$pid" "$start" "$rec" || return $?
    elif ! ns_lease_write_unlocked "$NS" "$rec" "$host" 1 "" "$pid" "$start"; then
      ns_lease_unlock "$NS"
      ns_shift_recover_or_refuse "$mode" \
        "BLOCKED: the shift process lease could not be reclaimed for $(ns_host_field "$host" TITLE). Issue STOP from another session, then run Start again." \
        "$host" "$pid" "$start" "$rec" || return $?
    else
      ns_lease_unlock "$NS"
    fi
  fi

  ns_lease_allows "$NS" "$check_sid" "$host" "$pid" "$start" \
    "$LEASE_NONCE" "$LEASE_GENERATION"
  lease_rc=$?
  # A recovery attempt that died holds nothing. The conversation the record names takes the
  # lease back here rather than waiting for a worker that will never report; a live holder,
  # a scope the record no longer names, and a process the host cannot classify keep the fence.
  if [ "$lease_rc" -eq 1 ] && [ -n "${SID:-}" ] && [ "$SID" = "$rec" ] \
    && [ -z "$LEASE_NONCE" ] \
    && ns_lease_reclaim_recorded "$NS" "$rec" "$host" "$pid" "$start"; then
    lease_rc=0
  fi
  if [ "$lease_rc" -eq 1 ]; then
    if [ "$mode" = hardhat ]; then
      if ns_lease_load "$NS" && [ -n "$NS_LEASE_NONCE" ] && [ -n "$NS_LEASE_PID" ] \
        && [ "$NS_LEASE_PID" != "$pid" ] && ns_recorded_process "$NS_LEASE_PID" "$NS_LEASE_START"; then
        NS_SHIFT_FAIL="BLOCKED: this shift is being recovered in another process. Wait or issue STOP from a separate session; reopening the recorded conversation stays blocked while that worker holds the lease."
      else
        NS_SHIFT_FAIL="BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here."
      fi
      return 2
    fi
    return 1
  fi
  if [ "$lease_rc" -ne 0 ]; then
    ns_shift_recover_or_refuse "$mode" \
      "BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here." \
      "$host" "$pid" "$start" "$rec" || return $?
  fi

  if [ -n "${SID:-}" ] && [ -n "$pid" ] && [ -z "$LEASE_NONCE" ]; then
    if ! ns_lease_load "$NS"; then
      ns_shift_recover_or_refuse "$mode" \
        "BLOCKED: the shift process lease became unreadable. Issue STOP from another session, then run Start again." \
        "$host" "$pid" "$start" "$rec" || return $?
      if ! ns_lease_load "$NS"; then
        if [ "$mode" = hardhat ]; then
          NS_SHIFT_FAIL="BLOCKED: the shift process lease became unreadable. Issue STOP from another session, then run Start again."
          return 2
        fi
        return 1
      fi
    fi
    session_pid="$(ns_session_line "$NS" 3 | tr -d '[:space:]')"
    if [ "$NS_LEASE_PID" = "$pid" ] && [ "$session_pid" != "$pid" ]; then
      transcript="${TPATH:-$(ns_session_line "$NS" 2)}"
      if ! ns_session_replace "$NS" "$SID" "$transcript" "$pid" "$start" "$host"; then
        ns_shift_recover_or_refuse "$mode" \
          "BLOCKED: the reclaimed interactive process could not refresh .shift-session. Issue STOP from another session, then run Start again." \
          "$host" "$pid" "$start" "$rec" || return $?
      fi
    fi
  fi

  NS_SHIFT_REC="$rec"
  return 0
}

# Gate wrappers have no Start probe between rebind and authorize.
ns_shift_ownership() { # <host> <pid> <start> <mode:hardhat|gate>
  ns_shift_rebind "$1" "$2" "$3" "$4" || return "$?"
  ns_shift_authorize "$1" "$2" "$3" "$4"
}

# Fence a recovery child: take the lease, export the capability, attach the pid, wait.
# Remaining arguments are the command line. Returns 3 when takeover fails.
ns_watchman_run_child() { # <ns> <host> <sid> <work_target> <project_env> <project> <cmd...>
  local ns="$1" host="$2" sid="$3" work="$4" env_name="$5" project="$6"
  local lease generation nonce child start rc child_log mark n
  shift 6
  ns_worker_revival_flags "$ns" "$host" "$@"
  if [ ${#NS_WORKER_FLAGS[@]} -gt 0 ]; then
    n=$(($# - 1))
    if [ "$n" -eq 0 ]; then
      set -- "${NS_WORKER_FLAGS[@]}" "$1"
    else
      set -- "${@:1:$n}" "${NS_WORKER_FLAGS[@]}" "${@:$#:1}"
    fi
  fi
  lease="$(ns_lease_takeover "$ns" "$sid" "$host")" || return 3
  generation="${lease%% *}"
  nonce="${lease#* }"
  mark="$(ns_worker_progress_mark "$ns" "$project")"
  child_log=""
  if [ "$(ns_host_field "$host" CLI_WORKER)" = 1 ]; then
    child_log="$(ns_layout_path "$ns" worker-output)"
    mkdir -p "${child_log%/*}" 2>/dev/null || true
  fi
  (
    cd "$work" || exit 1
    if [ -n "$child_log" ]; then
      env "${env_name}=${project}" \
        NIGHTSHIFT_REVIVAL=1 \
        NIGHTSHIFT_LEASE_GENERATION="$generation" \
        NIGHTSHIFT_LEASE_NONCE="$nonce" \
        NIGHTSHIFT_WORKER_MARK="$mark" \
        NIGHTSHIFT_WORKER_MODEL="${NS_WORKER_CHOICE_MODEL:-}" \
        NIGHTSHIFT_WORKER_EFFORT="${NS_WORKER_CHOICE_EFFORT:-}" \
        "$@" >>"$child_log" 2>&1
    else
      env "${env_name}=${project}" \
        NIGHTSHIFT_REVIVAL=1 \
        NIGHTSHIFT_LEASE_GENERATION="$generation" \
        NIGHTSHIFT_LEASE_NONCE="$nonce" \
        NIGHTSHIFT_WORKER_MARK="$mark" \
        NIGHTSHIFT_WORKER_MODEL="${NS_WORKER_CHOICE_MODEL:-}" \
        NIGHTSHIFT_WORKER_EFFORT="${NS_WORKER_CHOICE_EFFORT:-}" \
        "$@" >/dev/null 2>&1
    fi
  ) &
  child=$!
  start="$(ns_process_start "$child" 2>/dev/null || true)"
  ns_lease_attach_process "$ns" "$host" "$nonce" "$generation" "$child" "$start" || true
  wait "$child"
  rc=$?
  # The child's stream is complete. A host that records a CLI worker reads it now, before the
  # lease is handed back and before a relaunch appends the next run.
  if [ -n "$child_log" ]; then
    ns_worker_usage_record "$ns" "$host" "$child_log" || true
  fi
  # A revival that finished cleanly leaves a lease that fences nobody: it goes back to the recorded
  # conversation unless a later revival already took it. A Cursor CLI worker is the exception. Its
  # recovery lease stays until the watchman sees whether the shift moved: a tick keeps the worker
  # as the owner, and a run that moved nothing hands the lease back itself. A failed attempt on
  # any other host leaves the lease to the watchman's own restore and to the dead-holder reclaim.
  if [ "$(ns_host_field "$host" CLI_WORKER)" != 1 ]; then
    [ "$rc" -ne 0 ] || ns_lease_hand_back "$ns" "$host" "$nonce" "$generation" || :
  fi
  return "$rc"
}

# ns_lease_hand_back <ns> <host> <nonce> <generation> — return a finished revival's lease to the
# recorded conversation: the next generation, no nonce and no pid, so that conversation's next
# process claims it. Only while the lease still carries that revival's nonce and generation.
ns_lease_hand_back() {
  local ns="$1" host="$2" nonce="$3" generation="$4" sid rc
  ns_lease_lock "$ns" || return 1
  if ! ns_lease_nonce_matches "$ns" "$host" "$nonce" "$generation"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  sid="$(ns_session_line "$ns" 1)"
  [ -n "$sid" ] || sid="$NS_LEASE_SID"
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$((generation + 1))" "" "" ""
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

# ns_detach <output> <cmd...> — start <cmd> in a session of its own, with its output appended to
# <output>, and set NS_DETACHED_PID to its pid. A host that tears down the process group of the
# session that started it (Codex does, when its app restarts or reloads) must not take the process
# with it; nohup alone only survives a hangup. setsid where the system has it, perl's setsid on
# macOS, which ships perl and no setsid; both exec, so the pid stays the command's own.
ns_detach() {
  local out="$1"
  shift
  # Close inherited descriptors past stderr before the command runs, and start a new
  # session so a caller waiting on a pipe, or a host tearing its session down, cannot
  # keep or kill the child. A bash that has closed those descriptors cannot then exec
  # a script: bash 3.2 exits 1 and the script never runs. Perl closes them and execs.
  if command -v perl >/dev/null 2>&1; then
    # shellcheck disable=SC2016 # the one-liner runs in perl; nothing here expands
    set -- perl -MPOSIX -e 'POSIX::setsid(); for my $fd (3..31) { POSIX::close($fd); } exec @ARGV or die "exec: $!\n"' "$@"
  else
    # shellcheck disable=SC2016 # the closer runs in the child; nothing here expands
    set -- bash -c '
      i=3
      while [ "$i" -le 31 ]; do
        eval "exec $i>&-" 2>/dev/null || true
        i=$((i + 1))
      done
      exec "$@"
    ' ns-detach "$@"
    if command -v setsid >/dev/null 2>&1; then
      set -- setsid "$@"
    fi
  fi
  nohup "$@" >>"$out" 2>&1 </dev/null &
  NS_DETACHED_PID=$!
}

# ns_run_helpers <ns> <parent> — every helper run whose record names <parent>, one per line, sorted.
ns_run_helpers() {
  local r
  while IFS= read -r r; do
    [ -n "$r" ] || continue
    [ "$(ns_layout_helper_field "$1" "$r" parent 2>/dev/null)" = "$2" ] && printf '%s\n' "$r"
  done <<RUNS
$(ns_layout_runs "$1")
RUNS
}

# ns_helper_running <ns> <helper> — status 0 while the helper's run has not ended and the worker its
# lease names is alive. A custom worker has no lease; its worker-result pid counts while that
# process is alive and the host is not one this plugin ships.
ns_helper_running() {
  local ended pid host
  ended="$(NIGHTSHIFT_RUN="$2" ns_layout_path "$1" ended)" || return 1
  [ ! -f "$ended" ] || return 1
  if NIGHTSHIFT_RUN="$2" ns_lease_valid "$1" && [ -n "${NS_LEASE_PID:-}" ] &&
    ns_recorded_process "$NS_LEASE_PID" "${NS_LEASE_START:-}"; then
    return 0
  fi
  pid="$(ns_worker_result_field "$1" "$2" pid 2>/dev/null || true)"
  host="$(ns_worker_result_field "$1" "$2" host 2>/dev/null || true)"
  [ -n "$pid" ] || return 1
  ns_host_known "$host" && return 1
  kill -0 "$pid" 2>/dev/null
}

# ns_run_held_items <ns> <run> — the ids of the items helpers of <run> are working now, one per line.
ns_run_held_items() {
  local h
  [ -n "$2" ] || return 0
  while IFS= read -r h; do
    [ -n "$h" ] || continue
    # In a subshell: the lease it reads must not replace the caller's own.
    (ns_helper_running "$1" "$h") || continue
    ns_layout_helper_field "$1" "$h" item && printf '\n'
  done <<HELPERS
$(ns_run_helpers "$1" "$2")
HELPERS
}

# ns_helper_stop <ns> <helper> <reason> — stop one helper run: a stop-work order in its own folder,
# then its worker, when its lease names one that is still the recorded process, is ended with its
# whole process group (a detached worker leads one), so the tools it started stop with it. Work the
# helper left in its worktree stays on disk. Prints `stopped`, `absent` (no live worker) or
# `unverified` (a pid that cannot be shown to be the worker is left running); status 1 only for
# unverified.
ns_helper_stop() {
  local ns="$1" helper="$2" reason="$3" stop rc pid host
  stop="$(NIGHTSHIFT_RUN="$helper" ns_layout_path "$ns" stop)" || return 1
  if [ ! -e "$stop" ] || [ -L "$stop" ]; then
    rm -f "$stop"
    printf '%s · %s\n' "$reason" "$(ns_local_now second)" >"$stop" || :
  fi
  if ! NIGHTSHIFT_RUN="$helper" ns_lease_valid "$ns" || [ -z "${NS_LEASE_PID:-}" ]; then
    pid="$(ns_worker_result_field "$ns" "$helper" pid 2>/dev/null || true)"
    host="$(ns_worker_result_field "$ns" "$helper" host 2>/dev/null || true)"
    if [ -n "$pid" ] && ! ns_host_known "$host" && kill -0 "$pid" 2>/dev/null; then
      kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || :
      printf stopped
      return 0
    fi
    printf absent
    return 0
  fi
  ns_recorded_process "$NS_LEASE_PID" "${NS_LEASE_START:-}"
  rc=$?
  case "$rc" in
    1) printf absent; return 0 ;;
    0) ;;
    *) printf unverified; return 1 ;;
  esac
  kill -TERM -- "-$NS_LEASE_PID" 2>/dev/null || kill -TERM "$NS_LEASE_PID" 2>/dev/null || :
  printf stopped
}

# ns_session_launch_effort <ns> — the effort on this run's launch record, or empty.
# The host transcript does not carry effort, so a session copies this instead of guessing
# one from the model id. Status 0 either way.
ns_session_launch_effort() {
  local ns="$1" run="${NIGHTSHIFT_RUN-}" f v=""
  if [ -n "$run" ]; then
    v="$(ns_worker_result_field "$ns" "$run" effort 2>/dev/null)" || v=""
    printf '%s' "$v"
    return 0
  fi
  f="$(ns_layout_path "$ns" worker-result 2>/dev/null)" || return 0
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  v="$(sed -n 's/^effort=//p' "$f" | tail -n 1)"
  printf '%s' "$v"
}

# ns_worker_result_field <ns> <run> <field> — one `field=value` line of <run>'s worker-result record,
# the last when there are several. Status 1 when there is none.
ns_worker_result_field() {
  local f v
  f="$(NIGHTSHIFT_RUN="$2" ns_layout_path "$1" worker-result)" || return 1
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  v="$(sed -n "s/^$3=//p" "$f" | tail -n 1)"
  [ -n "$v" ] || return 1
  printf '%s' "$v"
}

# ns_helper_progress <ns> <helper> — what a running helper has to show, each part led by a comma: the
# commits on its branch, whether its worktree is clean, and how long since its last tool call. A host
# can keep a process alive after the work is done, and only these tell the two apart.
ns_helper_progress() {
  local ws="${1%/.nightshift}" wt base n pulse at
  wt="$(NIGHTSHIFT_RUN="$2" ns_shift_worktree_field "$ws" path 2>/dev/null)" || wt=""
  base="$(NIGHTSHIFT_RUN="$2" ns_shift_worktree_field "$ws" base 2>/dev/null)" || base=""
  if [ -n "$base" ] && [ -d "$wt" ] && n="$(git -C "$wt" rev-list --count "$base..HEAD" 2>/dev/null)"; then
    printf ', %s commit(s)' "$n"
    if [ -n "$(git -C "$wt" status --porcelain 2>/dev/null)" ]; then
      printf ', uncommitted changes'
    else
      printf ', clean worktree'
    fi
  fi
  pulse="$(NIGHTSHIFT_RUN="$2" ns_layout_path "$1" pulse)" || return 0
  [ -f "$pulse" ] && [ ! -L "$pulse" ] || return 0
  at="$(ns_mtime "$pulse")"
  case "$at" in '' | *[!0-9]*) return 0 ;; esac
  printf ', last tool call %sm ago' "$((($(date +%s) - at) / 60))"
}

# ns_helper_status <ns> <helper> — one line for Status: the helper, its item, its branch, and
# `running (pid N)` with its progress while the worker its lease names is alive, `ended` once its run
# has clocked out, or `not running`. A worker that has ended adds how (`exit N`, and the signal when one ended it),
# and its output log; a helper no longer running whose item is still open says so.
ns_helper_status() {
  local ns="$1" h="$2" state ended branch item code sig out
  item="$(ns_layout_helper_field "$ns" "$h" item)"
  ended="$(NIGHTSHIFT_RUN="$h" ns_layout_path "$ns" ended)"
  if [ -f "$ended" ] && [ ! -L "$ended" ]; then
    state=ended
  elif ns_helper_running "$ns" "$h"; then
    state="running (pid $NS_LEASE_PID)$(ns_helper_progress "$ns" "$h")"
  else
    state="not running"
  fi
  case "$state" in
    running*) ;;
    *)
      if code="$(ns_worker_result_field "$ns" "$h" exit)"; then
        sig="$(ns_worker_result_field "$ns" "$h" signal)" || sig=""
        state="$state, worker exit $code${sig:+ (signal $sig)}"
      fi
      out="$(NIGHTSHIFT_RUN="$h" ns_layout_path "$ns" worker-output)"
      [ ! -s "$out" ] || state="$state, log $(NIGHTSHIFT_RUN="$h" ns_layout_name "$ns" worker-output)"
      ns_item_rows "$(NIGHTSHIFT_RUN="$h" ns_layout_path "$ns" punch-list)" open | cut -f2 | grep -qx "$item" &&
        state="$state, item still open"
      ;;
  esac
  branch="$(NIGHTSHIFT_RUN="$h" ns_shift_worktree_field "${ns%/.nightshift}" branch 2>/dev/null)" || branch=""
  printf '%s, item %s, %s%s' "$h" "$item" "$state" "${branch:+, branch $branch}"
}

# ns_helper_close <ns> <helper> — close a helper run whose worker is gone: its ended marker written,
# its armed marker removed. Status 1 when the marker cannot be written.
ns_helper_close() {
  local ended armed
  ended="$(NIGHTSHIFT_RUN="$2" ns_layout_path "$1" ended)" || return 1
  armed="$(NIGHTSHIFT_RUN="$2" ns_layout_path "$1" armed)" || return 1
  if [ -L "$ended" ]; then rm -f "$ended"; fi
  [ -f "$ended" ] || : >"$ended" || return 1
  rm -f "$armed"
}

# ns_stop_run_helpers <ns> <run> <reason> — stop every helper run of <run> that has not ended, with
# a line in <run>'s shift log for each. Prints `helper <name> <item> <stopped|absent|unverified>`
# per helper; status 1 when any worker could not be verified.
ns_stop_run_helpers() {
  local ns="$1" run="$2" reason="$3" h ended state rc=0
  [ -n "$run" ] || return 0
  while IFS= read -r h; do
    [ -n "$h" ] || continue
    ended="$(NIGHTSHIFT_RUN="$h" ns_layout_path "$ns" ended)"
    [ ! -f "$ended" ] || continue
    state="$(ns_helper_stop "$ns" "$h" "$reason")" || rc=1
    # A helper whose worker is gone will never clock out: its run is closed here, so nothing of it
    # stays armed once its shift has ended.
    case "$state" in stopped | absent) ns_helper_close "$ns" "$h" || rc=1 ;; esac
    NIGHTSHIFT_RUN="$run" ns_shift_log "$ns" "helper $h $state: $reason"
    printf 'helper %s %s %s\n' "$h" "$(ns_layout_helper_field "$ns" "$h" item)" "$state"
  done <<HELPERS
$(ns_run_helpers "$ns" "$run")
HELPERS
  return "$rc"
}

# ns_background_worker_program <workspace> <host> <scope> — the program a background worker on <host>
# runs at launch scope <scope>: the owner's watchAgent when set, as it is for the watchman, else the
# host's own CLI. Status 1 when this host has no headless launch at that scope, with the reason in
# NS_WORKER_ERR. Sets NS_WORKER_ERR for the caller.
# shellcheck disable=SC2034
ns_background_worker_program() {
  local ws="$1" host="$2" scope="$3" agent
  NS_WORKER_ERR=""
  case "$scope" in
    unavailable:*)
      NS_WORKER_ERR="$(ns_recovery_refusal "$scope")"
      return 1
      ;;
  esac
  agent="$(rule "$ws" watchAgent "${NIGHTSHIFT_WATCH_AGENT:-}")"
  if [ -n "$agent" ]; then
    # The first word of the owner's command line, as the watchman splits it.
    # shellcheck disable=SC2086
    set -- $agent
    printf '%s' "$1"
    return 0
  fi
  # The host's own command line, planned without starting anything.
  if ! (ns_host_call "$host" host_worker_command "" "$scope" "$ws" "" plan && printf '%s' "${NS_WORKER_ARGV[0]}"); then
    NS_WORKER_ERR="$host has no headless launch at launch scope $scope"
    return 1
  fi
}

# ns_progress_token <workspace> — what moves when work moves, after the tick count: the work target's
# HEAD in repository mode, and the last substantive checkpoint. Artifact mode has no HEAD to read,
# and hashing what the shift wrote about itself would make writing about the work look like doing
# it — a report update, a usage line, a rendered morning page or an archive pass would all read as
# progress. So artifact mode leans on the tick count and the checkpoint alone.
ns_progress_token() {
  local ws="$1" mode mark r ckpt
  mode="$(ns_work_mode "$ws" 2>/dev/null)" || mode=repository
  if [ "$mode" = artifact ]; then
    mark=artifact
  elif r="$(ns_work_target "$ws")"; then
    mark="$(git -C "$r" rev-parse HEAD 2>/dev/null || printf 'nohead')"
  else
    mark=nohead
  fi
  ckpt="$(ns_gate_checkpoint_token "$ws")"
  printf '%s:%s' "$mark" "${ckpt:-none}"
}

# ns_worker_progress_mark <ns> <workspace> — the clock-out gate's stall fingerprint as it stands at a
# headless worker's launch. The launcher hands it to the worker as NIGHTSHIFT_WORKER_MARK, so the gate
# can tell a worker that moved nothing from one that worked and then stalled.
ns_worker_progress_mark() {
  local ticked
  ticked="$(ns_ticked_boxes "$(ns_layout_path "$1" punch-list)" 2>/dev/null)" || ticked=0
  printf '%s:%s' "${ticked:-0}" "$(ns_progress_token "$2")"
}

# ns_new_uuid — a random UUID in lower case, or nothing when the system cannot make one.
ns_new_uuid() {
  local u=""
  if command -v uuidgen >/dev/null 2>&1; then
    u="$(uuidgen 2>/dev/null)"
  elif [ -r /proc/sys/kernel/random/uuid ]; then
    u="$(cat /proc/sys/kernel/random/uuid 2>/dev/null)"
  fi
  printf '%s' "$u" | tr '[:upper:]' '[:lower:]'
}

# ns_worker_cli_text <log> — the CLI's own output, every non-empty line on one line, or
# "it printed nothing" when the log is missing or empty. A stream-json log contributes its
# human text and never the JSON around it, so a Trust refusal and an ordinary error still
# read as a sentence.
ns_worker_cli_text() {
  local msg="" awkf bin
  if [ -n "${1:-}" ] && [ -f "$1" ] && [ ! -L "$1" ]; then
    if grep -q '^[[:space:]]*{' "$1" 2>/dev/null; then
      awkf="${_NS_USAGE_CURSOR_STREAM_AWK:-${BASH_SOURCE[0]%/*}/usage-cursor-stream.awk}"
      bin=""
      if declare -F ns_usage_awk_bin >/dev/null 2>&1; then bin="$(ns_usage_awk_bin 2>/dev/null || true)"; fi
      [ -n "$bin" ] || bin="$(command -v awk 2>/dev/null || true)"
      if [ -n "$bin" ] && [ -f "$awkf" ]; then
        msg="$("$bin" -v mode=text -f "$awkf" "$1" 2>/dev/null | tr -s ' \n' ' ' | sed 's/^ //; s/ $//' || true)"
      else
        msg="$(grep -v '^[[:space:]]*{' "$1" 2>/dev/null | grep -v '^[[:space:]]*$' | tr -s ' \n' ' ' | sed 's/^ //; s/ $//' || true)"
      fi
    else
      msg="$(grep -v '^[[:space:]]*$' "$1" 2>/dev/null | tr -s ' \n' ' ' | sed 's/^ //; s/ $//' || true)"
    fi
  fi
  [ -n "$msg" ] || msg="it printed nothing"
  printf '%s' "$msg"
}

# ns_watchman_child_last_line <ns> — the last non-empty line of the revival child's output, cut to
# 200 characters. Empty when this layout keeps no child output, or the child printed nothing. A
# failed revival quotes that line; it does not guess why.
ns_watchman_child_last_line() {
  local log
  log="$(ns_layout_path "$1" worker-output 2>/dev/null || true)"
  [ -n "$log" ] && [ -f "$log" ] && [ ! -L "$log" ] || return 0
  awk '
    BEGIN { last = "" }
    {
      line = $0
      sub(/\r$/, "", line)
      if (line ~ /[^[:space:]]/) last = line
    }
    END {
      if (length(last) > 200) last = substr(last, 1, 200)
      printf "%s", last
    }
  ' "$log"
}

# ns_worker_usage_record <ns> [host] [log] — when the host knows how, record a finished CLI
# worker's model and tokens from its log. Silent when the host has no such reading.
ns_worker_usage_record() {
  local ns="$1" host="${2:-}" log="${3:-}" result
  if [ -z "$host" ] || [ -z "$log" ]; then
    result="$(ns_layout_path "$ns" worker-result 2>/dev/null || true)"
    if [ -n "$result" ] && [ -f "$result" ] && [ ! -L "$result" ]; then
      [ -n "$host" ] || host="$(sed -n 's/^host=//p' "$result" | tail -n 1)"
      [ -n "$log" ] || log="$(sed -n 's/^output=//p' "$result" | tail -n 1)"
    fi
  fi
  [ -n "$host" ] || host="$(ns_session_line "$ns" 5 2>/dev/null || true)"
  [ -n "$log" ] || log="$(ns_layout_path "$ns" worker-output 2>/dev/null || true)"
  [ -n "$host" ] && [ -n "$log" ] && [ -f "$log" ] && [ ! -L "$log" ] || return 0
  ns_host_call "$host" host_worker_usage "$ns" "$log" || true
}

# ns_worker_name_ok <value> — a model or effort name that can be one argv word. Empty, a leading
# dash, or anything outside the host CLIs' token alphabet fails.
ns_worker_name_ok() {
  local v="${1:-}"
  [ -n "$v" ] && [ "${#v}" -le 120 ] || return 1
  case "$v" in -*) return 1 ;; esac
  v="${v//\[/}"
  v="${v//\]/}"
  v="${v//=/}"
  v="${v//,/}"
  ns_ascii_only "$v" lower upper digit '._:+-'
}

# ns_worker_extra_value <model|effort> <host> [arg...] — the value of that option in the passthrough
# arguments, or status 1 when they do not set it. Codex spells them -m and -c model_reasoning_effort=.
ns_worker_extra_value() {
  local kind="$1" host="$2" tok="" want=""
  shift 2
  for tok in "$@"; do
    if [ "$want" = model ] || [ "$want" = effort ]; then
      if [ "$want" = "$kind" ]; then printf '%s' "$tok"; return 0; fi
      want=""
      continue
    fi
    if [ "$want" = config ]; then
      want=""
      case "$tok" in
        model_reasoning_effort=*)
          [ "$kind" = effort ] && { printf '%s' "${tok#model_reasoning_effort=}"; return 0; }
          ;;
      esac
    fi
    case "$tok" in
      --) return 1 ;;
      --model=*) [ "$kind" = model ] && { printf '%s' "${tok#--model=}"; return 0; } ;;
      --model) want=model ;;
      --effort=*) [ "$kind" = effort ] && { printf '%s' "${tok#--effort=}"; return 0; } ;;
      --effort) want=effort ;;
      -m) [ "$host" = codex ] && [ "$kind" = model ] && want=model ;;
      -c) [ "$host" = codex ] && [ "$kind" = effort ] && want=config ;;
    esac
  done
  return 1
}

# ns_worker_carried_effort <model> — the effort a Cursor model id already names, or empty.
# A bracket override wins; otherwise the longest known suffix, so -xhigh is not read as -high.
ns_worker_carried_effort() {
  local name="$1" rest=""
  case "$name" in
    *'[effort='*)
      rest="${name#*\[effort=}"
      rest="${rest%%]*}"
      printf '%s' "${rest%%,*}"
      return 0
      ;;
  esac
  case "$name" in
    *-xhigh-fast) printf 'xhigh-fast' ;;
    *-high-fast) printf 'high-fast' ;;
    *-medium-fast) printf 'medium-fast' ;;
    *-low-fast) printf 'low-fast' ;;
    *-max-fast) printf 'max-fast' ;;
    *-xhigh) printf 'xhigh' ;;
    *-high) printf 'high' ;;
    *-medium) printf 'medium' ;;
    *-low) printf 'low' ;;
    *-max) printf 'max' ;;
  esac
}

# ns_worker_note_passthrough <host> [arg...] — record a model or effort the passthrough set, when
# the common spelling was not placed on the command.
ns_worker_note_passthrough() {
  local host="$1" val=""
  shift
  val="$(ns_worker_extra_value model "$host" "$@")" || val=""
  [ -z "$val" ] || NS_WORKER_CHOICE_MODEL="$val"
  val="$(ns_worker_extra_value effort "$host" "$@")" || val=""
  [ -z "$val" ] || NS_WORKER_CHOICE_EFFORT="$val"
}

# ns_worker_launch_choice <host> <model> <effort> [passthrough...]
# — the host's own spelling of --model and --effort, in NS_WORKER_FLAGS, and the values to record
# in NS_WORKER_CHOICE_MODEL and NS_WORKER_CHOICE_EFFORT. A passthrough option wins, so that flag is
# left out. Cursor joins a base name and an effort into the id its CLI lists; a name that already
# carries a different effort fails with both values in NS_WORKER_ERR. Status 1 on that refusal or
# on a name that is not one argv word. With neither value, the flags stay empty.
ns_worker_launch_choice() {
  local host="$1" model="${2:-}" effort="${3:-}" carried="" joined=""
  shift 3
  NS_WORKER_FLAGS=()
  NS_WORKER_CHOICE_MODEL=""
  NS_WORKER_CHOICE_EFFORT=""
  NS_WORKER_ERR=""
  if [ $# -gt 0 ]; then
    ns_worker_extra_value model "$host" "$@" >/dev/null && model=""
    ns_worker_extra_value effort "$host" "$@" >/dev/null && effort=""
    if [ "$host" = cursor ]; then
      ns_worker_extra_value model cursor "$@" >/dev/null && effort=""
    fi
  fi
  [ -n "$model" ] || [ -n "$effort" ] || return 0
  if [ -n "$model" ] && ! ns_worker_name_ok "$model"; then
    NS_WORKER_ERR="$host model $model is not a model name"
    return 1
  fi
  if [ -n "$effort" ] && ! ns_worker_name_ok "$effort"; then
    NS_WORKER_ERR="$host effort $effort is not an effort name"
    return 1
  fi
  case "$host" in
    cursor)
      if [ -z "$model" ]; then
        NS_WORKER_ERR="cursor needs a model to carry --effort $effort"
        return 1
      fi
      if [ -n "$effort" ]; then
        carried="$(ns_worker_carried_effort "$model")"
        if [ -n "$carried" ] && [ "$carried" != "$effort" ]; then
          NS_WORKER_ERR="cursor model $model already carries $carried, and --effort is $effort"
          return 1
        fi
        if [ -z "$carried" ]; then
          joined="${model}-${effort}"
          if ! ns_worker_name_ok "$joined"; then
            NS_WORKER_ERR="cursor model $joined is not a model name"
            return 1
          fi
          model="$joined"
        fi
      fi
      NS_WORKER_FLAGS=(--model "$model")
      NS_WORKER_CHOICE_MODEL="$model"
      NS_WORKER_CHOICE_EFFORT="$effort"
      ;;
    codex)
      [ -z "$model" ] || NS_WORKER_FLAGS+=(-m "$model")
      [ -z "$effort" ] || NS_WORKER_FLAGS+=(-c "model_reasoning_effort=$effort")
      NS_WORKER_CHOICE_MODEL="$model"
      NS_WORKER_CHOICE_EFFORT="$effort"
      ;;
    *)
      [ -z "$model" ] || NS_WORKER_FLAGS+=(--model "$model")
      [ -z "$effort" ] || NS_WORKER_FLAGS+=(--effort "$effort")
      NS_WORKER_CHOICE_MODEL="$model"
      NS_WORKER_CHOICE_EFFORT="$effort"
      ;;
  esac
}

# ns_worker_choice_insert — put NS_WORKER_FLAGS just before the prompt, the last word of
# NS_WORKER_ARGV. Nothing changes when there are no flags.
ns_worker_choice_insert() {
  local n prompt
  [ ${#NS_WORKER_FLAGS[@]} -gt 0 ] || return 0
  n=$((${#NS_WORKER_ARGV[@]} - 1))
  prompt="${NS_WORKER_ARGV[$n]}"
  if [ "$n" -eq 0 ]; then
    NS_WORKER_ARGV=("${NS_WORKER_FLAGS[@]}" "$prompt")
  else
    NS_WORKER_ARGV=("${NS_WORKER_ARGV[@]:0:$n}" "${NS_WORKER_FLAGS[@]}" "$prompt")
  fi
}

# ns_worker_revival_flags <ns> <host> <command...> — flags that repeat the model and effort in
# the run's worker-result, in NS_WORKER_FLAGS. Empty when the command is not that host's CLI,
# when it already carries a model, or when Cursor's launch record already decided the model.
ns_worker_revival_flags() {
  local ns="$1" host="$2" f="" model="" effort="" known="" base=""
  shift 2
  NS_WORKER_FLAGS=()
  NS_WORKER_ERR=""
  NS_WORKER_CHOICE_MODEL=""
  NS_WORKER_CHOICE_EFFORT=""
  [ $# -gt 0 ] || return 0
  base="${1##*/}"
  case "$base" in
    claude | codex | agent | cursor-agent | agy | antigravity) ;;
    *) return 0 ;;
  esac
  f="$(ns_layout_path "$ns" worker-result 2>/dev/null || true)"
  [ -n "$f" ] && [ -f "$f" ] && [ ! -L "$f" ] || return 0
  model="$(sed -n 's/^model=//p' "$f" | tail -n 1)"
  effort="$(sed -n 's/^effort=//p' "$f" | tail -n 1)"
  NS_WORKER_CHOICE_MODEL="$model"
  NS_WORKER_CHOICE_EFFORT="$effort"
  [ -n "$model" ] || [ -n "$effort" ] || return 0
  ns_worker_extra_value model "$host" "$@" >/dev/null && return 0
  if [ "$host" = cursor ]; then
    known="$(ns_cursor_launch_read "$ns" | awk -F '\t' '{ print $4 }')"
    [ "$known" = 1 ] && return 0
  fi
  if ! ns_worker_launch_choice "$host" "$model" "$effort"; then
    NS_WORKER_FLAGS=()
    NS_WORKER_CHOICE_MODEL="$model"
    NS_WORKER_CHOICE_EFFORT="$effort"
  fi
}

# ns_start_background_worker <ns> <host> <work_target> <project_env> <project> <output> <scope> <prompt> [arg...]
# — start a headless worker on a run nobody works yet, the way a revival starts one: the command each
# host's watchman uses for a fresh revival at the same launch scope (or the owner's watchAgent), with
# the lease taken for it first and its pid attached, so the worker's hooks bind it to the run and
# anything that asks finds it alive. --model and --effort before a -- are the common spelling, put
# on the command in the host's own flags. Arguments after -- are the caller's own, placed just
# before the prompt, and they win over that spelling. With none of either, the command is the one
# the host wrote.
# Cursor gets a CLI chat minted first, recorded where its watchman
# resumes it. A run working in its own worktree gets the link there that leads the worker's hooks
# back to the workspace, and the workspace that holds the run folder is added as a working folder of
# the session on each host whose CLI has the option (Cursor's --workspace already is the workspace).
# Detached, so it outlives the conversation that started it. The run's worker-result record says
# which host worked it and its session when the host lets one be named, and gets the worker's exit
# status, the signal that ended it, and when, once it ends. Prints the pid. Status 4
# when there is no command to run (ns_background_worker_program says why, Cursor minted no chat,
# or the model and effort disagree), 3 when the lease cannot be taken, 1 when the worker does not
# start. A model refusal prints its reason on stdout and returns 4.
ns_start_background_worker() {
  local ns="$1" host="$2" work="$3" env_name="$4" project="$5" out="$6" scope="$7" prompt="$8"
  local agent lease generation nonce pid start mark result worker_script session="" lib
  local model="" effort="" mod_pass="" eff_pass="" n="" hrec=""
  local -a extra=()
  shift 8
  while [ $# -gt 0 ]; do
    case "$1" in
      --model) [ $# -ge 2 ] || break; model="$2"; shift 2 ;;
      --effort) [ $# -ge 2 ] || break; effort="$2"; shift 2 ;;
      --) shift; break ;;
      *) break ;;
    esac
  done
  if [ $# -gt 0 ]; then extra=("$@"); fi
  mod_pass="$model"
  eff_pass="$effort"
  if [ ${#extra[@]} -gt 0 ]; then
    ns_worker_extra_value model "$host" "${extra[@]}" >/dev/null && mod_pass=""
    ns_worker_extra_value effort "$host" "${extra[@]}" >/dev/null && eff_pass=""
    if [ "$host" = cursor ]; then
      ns_worker_extra_value model cursor "${extra[@]}" >/dev/null && eff_pass=""
    fi
  fi
  ns_background_worker_program "$project" "$host" "$scope" >/dev/null || return 4
  agent="$(rule "$project" watchAgent "${NIGHTSHIFT_WATCH_AGENT:-}")"
  if [ -n "$agent" ]; then
    # The owner's command line is word-split, exactly as the watchman splits it.
    # shellcheck disable=SC2086
    set -- $agent "$prompt"
    ns_worker_launch_choice "$host" "$mod_pass" "$eff_pass" || {
      printf '%s' "$NS_WORKER_ERR"
      return 4
    }
    if [ ${#NS_WORKER_FLAGS[@]} -gt 0 ]; then
      n=$(($# - 1))
      prompt="${*:$#:1}"
      if [ "$n" -eq 0 ]; then
        set -- "${NS_WORKER_FLAGS[@]}" "$prompt"
      else
        set -- "${@:1:$n}" "${NS_WORKER_FLAGS[@]}" "$prompt"
      fi
    fi
  else
    # The host's own command line: NS_WORKER_ARGV, and NS_WORKER_SESSION when it names the session.
    NS_WORKER_ERR=""
    if ! ns_host_call "$host" host_worker_command "$ns" "$scope" "$project" "$prompt" "" "$mod_pass" "$eff_pass"; then
      if [ -n "${NS_WORKER_ERR:-}" ]; then printf '%s' "$NS_WORKER_ERR"; fi
      return 4
    fi
    set -- "${NS_WORKER_ARGV[@]}"
    session="${NS_WORKER_SESSION:-}"
  fi
  if [ ${#extra[@]} -gt 0 ]; then
    ns_worker_note_passthrough "$host" "${extra[@]}"
    if [ "$host" = cursor ]; then
      ns_worker_extra_value model cursor "${extra[@]}" >/dev/null && NS_WORKER_CHOICE_EFFORT=""
    fi
  fi
  # Just before the prompt. Nothing here when the caller passed nothing, so the command is unchanged.
  if [ "${#extra[@]}" -gt 0 ]; then
    if [ $# -eq 0 ]; then
      set -- "${extra[@]}" "$prompt"
    elif [ $# -eq 1 ]; then
      set -- "${extra[@]}" "${@:$#:1}"
    else
      set -- "${@:1:$(($# - 1))}" "${extra[@]}" "${@:$#:1}"
    fi
  fi
  # The host names the worker's working folder as its project, so a run working in its own
  # worktree needs the link there that leads its hooks back to the workspace, as a revival has.
  ns_ensure_work_target_link "$project" || return 1
  lease="$(ns_lease_takeover "$ns" "" "$host")" || return 3
  generation="${lease%% *}"
  nonce="${lease#* }"
  mark="$(ns_worker_progress_mark "$ns" "$project")"
  mkdir -p "${out%/*}" 2>/dev/null || :
  result="$(ns_layout_path "$ns" worker-result)"
  mkdir -p "${result%/*}" || return 1
  {
    printf 'host=%s\n' "$host"
    [ -z "$session" ] || printf 'session=%s\n' "$session"
    [ -z "${NS_WORKER_CHOICE_MODEL:-}" ] || printf 'model=%s\n' "$NS_WORKER_CHOICE_MODEL"
    [ -z "${NS_WORKER_CHOICE_EFFORT:-}" ] || printf 'effort=%s\n' "$NS_WORKER_CHOICE_EFFORT"
    printf 'output=%s\n' "$out"
    printf 'started=%s\n' "$(ns_local_now second)"
  } >"$result" || return 1
  hrec="$(ns_layout_path "$ns" helper 2>/dev/null || true)"
  if [ -n "$hrec" ] && [ -f "$hrec" ] && [ ! -L "$hrec" ]; then
    {
      [ -z "${NS_WORKER_CHOICE_MODEL:-}" ] || printf 'model=%s\n' "$NS_WORKER_CHOICE_MODEL"
      [ -z "${NS_WORKER_CHOICE_EFFORT:-}" ] || printf 'effort=%s\n' "$NS_WORKER_CHOICE_EFFORT"
    } >>"$hrec" || return 1
  fi
  # Keep the wrapper local to launches. It records the foreground command's result even when
  # a stop signal reaches the whole process group, and a host that can read the worker's stream
  # records it before this process exits, so the log is complete and the watchman has not yet
  # seen the worker die. A helper whose command exits 0, and whose run has not ended, is closed
  # here. A command that exits with an error leaves the run open, so its status names that exit.
  lib="${BASH_SOURCE[0]%/*}/lib.sh"
  worker_script="$(cat <<'WORKER'
result="$1"; nsdir="$2"; host="$3"; log="$4"; lib="$5"; _ns_run="$6"; shift 6
trap : TERM INT HUP
"$@"; rc=$?
if [ -f "$lib" ]; then
  # shellcheck disable=SC1090
  . "$lib" >/dev/null 2>&1 || :
  ns_worker_usage_record "$nsdir" "$host" "$log" >/dev/null 2>&1 || :
  if [ "$rc" -eq 0 ] && [ -n "$_ns_run" ] && command -v ns_layout_helper_field >/dev/null 2>&1; then
    NIGHTSHIFT_RUN="$_ns_run"
    export NIGHTSHIFT_RUN
    _ns_parent="$(ns_layout_helper_field "$nsdir" "$_ns_run" parent 2>/dev/null || true)"
    _ns_ended="$(ns_layout_path "$nsdir" ended 2>/dev/null || true)"
    if [ -n "$_ns_parent" ] && [ -n "$_ns_ended" ] && { [ ! -f "$_ns_ended" ] || [ -L "$_ns_ended" ]; }; then
      _ns_usage_ensure_gate >/dev/null 2>&1 || :
      if command -v ns_helper_end >/dev/null 2>&1; then
        ns_helper_end "$nsdir" "$_ns_parent" "the worker finished" >/dev/null 2>&1 || :
      fi
    fi
  fi
fi
{ printf 'exit=%s\n' "$rc"
  [ "$rc" -le 128 ] || printf 'signal=%s\n' "$(kill -l "$((rc - 128))" 2>/dev/null)"
  printf 'ended=%s\n' "$(date '+%Y-%m-%d %H:%M:%S %z')"; } >>"$result" 2>/dev/null
exit "$rc"
WORKER
)" || return 1
  pid="$(
    cd "$work" || exit 1
    ns_detach "$out" bash -c "$worker_script" ns-worker "$result" "$ns" "$host" "$out" "$lib" "${NIGHTSHIFT_RUN-}" env "${env_name}=${project}" \
      NIGHTSHIFT_RUN="${NIGHTSHIFT_RUN-}" \
      NIGHTSHIFT_REVIVAL=1 \
      NIGHTSHIFT_LEASE_GENERATION="$generation" \
      NIGHTSHIFT_LEASE_NONCE="$nonce" \
      NIGHTSHIFT_WORKER_MARK="$mark" \
      NIGHTSHIFT_WORKER_MODEL="${NS_WORKER_CHOICE_MODEL:-}" \
      NIGHTSHIFT_WORKER_EFFORT="${NS_WORKER_CHOICE_EFFORT:-}" \
      "$@"
    printf '%s' "$NS_DETACHED_PID"
  )" || return 1
  case "$pid" in '' | *[!0-9]*) return 1 ;; esac
  start="$(ns_process_start "$pid" 2>/dev/null || true)"
  ns_lease_attach_process "$ns" "$host" "$nonce" "$generation" "$pid" "$start" || return 1
  printf '%s' "$pid"
}

# Exit 0 from a revival child is not proof it worked — a denied claude -p still quits clean.
# 0 = a box moved, the pulse is fresh, or the lease holder is still alive. A turn that ended at a
# usage limit, with nothing moved, is not proof: that revival failed and is tried again after the
# reset.
ns_watchman_revival_proved() { # <ns> <sentinel> <interval_min> <open_before>
  local ns="$1" interval="${3:-0}" before="${4:-}"
  local now_open ended
  ns_layout_set ended "$ns" ended
  if [ -f "$ended" ] && [ ! -L "$ended" ]; then
    return 0
  fi
  now_open="$(ns_open_boxes "$(ns_layout_path "$ns" punch-list)" 2>/dev/null)" || now_open=""
  case "$before" in
    '' | *[!0-9]*) ;;
    *)
      case "$now_open" in
        '' | *[!0-9]*) ;;
        *) [ "$now_open" -lt "$before" ] && return 0 ;;
      esac
      ;;
  esac
  if ns_limit_turn_ended "$(ns_session_host "$ns")" "$(ns_session_line "$ns" 2)"; then
    return 1
  fi
  if ns_pulse_fresh "$ns" "$interval"; then
    return 0
  fi
  ns_lease_pid_live "$ns"
}

# ns_watchman_hook_last <ns> <host> — epoch of the newest hook-copies row for <host>, or 0.
ns_watchman_hook_last() {
  local copies last=0
  ns_layout_set copies "$1" hook-copies || { printf '0'; return 0; }
  if [ -f "$copies" ] && [ ! -L "$copies" ]; then
    last="$(awk -F '\t' -v h="$2" '$2 == h && $1 ~ /^[0-9]+$/ { e = $1 } END { print e + 0 }' "$copies" 2>/dev/null)"
  fi
  case "$last" in '' | *[!0-9]*) last=0 ;; esac
  printf '%s' "$last"
}

# ns_watchman_hooks_silent <ns> <host> <since-epoch> <growth-seconds> — status 0 when the
# transcript has been growing for at least 10 minutes and no hook of <host> has run for that
# stretch. <since> is the start of that growth. A hook records at most once a minute, so a run in
# the minute before <since> still counts as the worker's own. A hook that then goes quiet for 10
# minutes counts as silent too: the host stopped running the plugin's hooks. This never says the
# worker should stop.
ns_watchman_hooks_silent() {
  local ns="$1" host="$2" since="$3" growth="$4" last now
  case "$since" in '' | *[!0-9]*) return 1 ;; esac
  case "$growth" in '' | *[!0-9]*) return 1 ;; esac
  [ "$growth" -ge 600 ] || return 1
  last="$(ns_watchman_hook_last "$ns" "$host")"
  now="$(date +%s)"
  if [ "$last" -lt $((since - 60)) ]; then
    return 0
  fi
  [ "$last" -lt $((now - 600)) ]
}

# After a clock-out spawn: 0 = the shift ended, 1 = still armed (sentinel refreshed,
# recovery nonce restored to interactive when the child is proven dead). Callers stand
# down on 1 — production must not retry terminal clock-out. Extra args are ignored.
ns_watchman_clockout_pending() { # <ns> <sentinel> [ignored-max-wakes] [ignored-wake]
  local ended
  ns_layout_set ended "$1" ended
  if [ -f "$ended" ] && [ ! -L "$ended" ]; then
    ns_lease_release "$1" || true
    return 0
  fi
  : >"$2" 2>/dev/null || true
  ns_lease_restore_interactive "$1" || true
  return 1
}

# Convert a dead recovery nonce back to the recorded interactive session. Proves the
# lease-holder pid is dead (or never attached) under the lease lock. Empty sid with a
# nonce releases instead of writing an unowned interactive lease.
ns_lease_restore_interactive() { # <ns>
  local ns="$1" sid host generation rc
  ns_lease_lock "$ns" || return 1
  if ! ns_lease_valid "$ns"; then
    ns_lease_unlock "$ns"
    return 1
  fi
  if [ -z "$NS_LEASE_NONCE" ]; then
    ns_lease_unlock "$ns"
    return 0
  fi
  if [ -n "$NS_LEASE_PID" ]; then
    ns_recorded_process "$NS_LEASE_PID" "$NS_LEASE_START"
    rc=$?
    if [ "$rc" -ne 1 ]; then
      ns_lease_unlock "$ns"
      return 1
    fi
  fi
  sid="$NS_LEASE_SID"
  host="$NS_LEASE_HOST"
  generation=$((NS_LEASE_GENERATION + 1))
  if [ -z "$sid" ]; then
    rm -f "$(ns_layout_path "$ns" lease)"
    rc=$?
    ns_lease_unlock "$ns"
    return "$rc"
  fi
  # Empty pid: the recorded session id may reclaim. Copying a still-live
  # recorded pid would fence that conversation's next tool process.
  ns_lease_write_unlocked "$ns" "$sid" "$host" "$generation" "" "" ""
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

ns_lease_reset_stale() { # $1 = .nightshift; caller has proved no process or watchman owns it
  local ns="$1" rc lease
  ns_layout_set lease "$ns" lease
  rm -rf "$(ns_layout_path "$ns" lease-lock)" 2>/dev/null
  ns_lease_lock "$ns" || return 1
  rm -f "$lease" "$lease".tmp.*
  rc=$?
  ns_lease_unlock "$ns"
  return "$rc"
}

# ns_installing_host <plugin-root> — the host that installed this copy, or any. A copy whose
# resolved root sits under a host's plugin directory in the user profile (its descriptor's
# NS_HOST_PLUGIN_DIR) was installed by that host. A checkout, a --plugin-dir load, and any other
# root serve every host.
ns_installing_host() {
  local root home name base
  root="$1"
  if [ -d "$root" ]; then
    root="$(cd -P "$root" 2>/dev/null && pwd)" || root="$1"
  fi
  case "$root" in
    */) root="${root%/}" ;;
  esac
  home="${HOME:-${USERPROFILE:-}}"
  if [ -n "$home" ] && [ -d "$home" ]; then
    home="$(cd -P "$home" 2>/dev/null && pwd)" || home="${HOME:-${USERPROFILE:-}}"
  fi
  case "$home" in
    */) home="${home%/}" ;;
  esac
  if [ -n "$home" ]; then
    for name in $(ns_host_names); do
      base="$(ns_host_field "$name" PLUGIN_DIR)"
      [ -n "$base" ] || continue
      base="$home/$base"
      case "$root" in
        "$base" | "$base"/*)
          printf '%s' "$name"
          return 0
          ;;
      esac
    done
  fi
  printf 'any'
}

# ns_copy_serves_host <plugin-root> <host> — true when this copy may answer <host>.
ns_copy_serves_host() {
  local owner
  owner="$(ns_installing_host "$1")"
  [ "$owner" = any ] || [ "$owner" = "$2" ]
}

# ns_ownership_refuse <plugin-root> <host> — the refusal a state-changing verb prints.
# Names the copy to use instead. Exit status is the caller's.
ns_ownership_refuse() {
  local owner root
  owner="$(ns_installing_host "$1")"
  if [ -d "$1" ]; then
    root="$(cd -P "$1" 2>/dev/null && pwd)" || root="$1"
  else
    root="$1"
  fi
  printf 'refuse ownership this copy was installed for %s (%s); this session is %s\n' "$owner" "$root" "$2"
  if [ "$2" = unknown ]; then
    printf 'repair Run this from a checkout, or from the copy installed for the host this session is. Set NIGHTSHIFT_HOST to match the installed copy if the host is not detected.\n'
  else
    printf 'repair Use the copy installed for %s, under the user profile'"'"'s %s directory.\n' "$2" "$(ns_host_field "$2" PLUGIN_DIR)"
  fi
}

# Every tool that speaks Claude Code's plugin interface executes these same hooks, so a hook
# cannot assume Claude is the host it runs in. The transcript path names the writer: Cursor
# keeps its conversations under ~/.cursor, and a record claimed from one belongs to Cursor —
# Claude's watchman must stand down from it rather than fire `claude --resume` at a
# conversation it can never reach. Paths without a known foreign marker stay claude.
ns_claude_session_host() { # <transcript-path>
  case "$1" in
    */.cursor/*) printf 'cursor' ;;
    *) printf 'claude' ;;
  esac
}

# ns_claude_limit_turn <transcript-path> <note|ended> — status 0 when the transcript's turn ended at
# a usage limit and nothing has continued it since: `note` reads Claude Code's limit note alone,
# `ended` also takes its override of a Stop hook that kept blocking. claude-usage-limit-turn.awk
# says how the tail is read. Status 1 for any other tail, and for a transcript that is not there.
ns_claude_limit_turn() {
  [ -n "$1" ] && [ -f "$1" ] && [ ! -L "$1" ] || return 1
  tail -n 400 "$1" | awk -v mode="$2" -f "$NS_STATE_LIB/claude-usage-limit-turn.awk"
}

# ns_limit_turn_ended <host> <record> — status 0 when that host's limit reader says the turn
# ended at a usage limit and nothing has continued it. Claude reads ns_claude_limit_turn's note
# and, when the note is absent, the usage-limited API-error tail. Codex reads ns_codex_turn_error.
# Any other host, Cursor included until its limit is seen in a record, or a record that is not
# there, is not a limit.
ns_limit_turn_ended() {
  local host="$1" record="$2"
  [ -n "$record" ] && [ -f "$record" ] && [ ! -L "$record" ] || return 1
  case "$host" in
    codex) [ "$(ns_codex_turn_error "$record")" = usage_limit_exceeded ] ;;
    claude)
      ns_claude_limit_turn "$record" note && return 0
      tail -n 400 "$record" | awk -f "$NS_STATE_LIB/claude-watchman-usage-limited-tail.awk"
      ;;
    *) return 1 ;;
  esac
}

# ns_claude_limit_reset <transcript> — when the usage limit resets, as epoch seconds from the last
# `resetsAt` in the transcript's tail, or 0 when none is recorded.
ns_claude_limit_reset() {
  local n
  [ -n "$1" ] && [ -f "$1" ] && [ ! -L "$1" ] || { printf 0; return 0; }
  n="$(tail -n 400 "$1" 2>/dev/null | grep -oE '"resetsAt"[[:space:]]*:[[:space:]]*[0-9]+' | tail -n 1 | grep -oE '[0-9]+$')"
  case "$n" in '' | *[!0-9]*) n=0 ;; esac
  [ "${#n}" -le 11 ] || n=$((n / 1000))
  printf '%s' "$n"
}

# What the session's Claude Code settings say for autoContinueAtUsageLimit: true, false, or empty
# when no file sets it. Project local, then project, then the user file. The first one that names
# the key wins, which is how a project's false overrides the user's true.
ns_claude_auto_continue_setting() { # <project>
  local f v
  for f in "$1/.claude/settings.local.json" "$1/.claude/settings.json" \
    "$(ns_claude_user_settings)"; do
    [ -f "$f" ] && [ -r "$f" ] || continue
    v="$(grep -oE '"autoContinueAtUsageLimit"[[:space:]]*:[[:space:]]*(true|false)' "$f" 2>/dev/null | head -n 1)"
    case "$v" in
      *true) printf true; return 0 ;;
      *false) printf false; return 0 ;;
    esac
  done
}

# ns_claude_idle_action <transcript> <project> — idle, auto-continue, or silent.
# silent: the conversation's last turn did not end at a usage limit or a Stop-hook override, or
# something has gone on since. auto-continue: Claude Code continues on its own once the limit
# resets (autoContinueAtUsageLimit is not off), and the reset, plus five minutes for that continue
# to start, is still ahead; a revival before then would meet the same limit. idle: otherwise, so
# the watchman resumes the conversation.
ns_claude_idle_action() {
  local reset now
  ns_claude_limit_turn "$1" ended || { printf 'silent'; return 0; }
  reset="$(ns_claude_limit_reset "$1")"
  now="$(date +%s)"
  if [ "$(ns_claude_auto_continue_setting "$2")" != false ] && [ "$reset" -gt 0 ] && [ "$now" -lt $((reset + 300)) ]; then
    printf 'auto-continue'
  else
    printf 'idle'
  fi
}

# ns_plugin_version <plugin-root> [host] — the version a plugin copy's own manifest declares, or
# `unknown`. The named host's manifest is read first, then every other host's, in name order.
ns_plugin_version() {
  local m v h
  for m in $(for h in ${2:-} $(ns_host_names); do ns_host_field "$h" MANIFEST_DIR; printf '\n'; done); do
    [ -f "$1/$m/plugin.json" ] || continue
    v="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$1/$m/plugin.json" | head -n1)"
    if [ -n "$v" ]; then
      printf '%s' "$v"
      return 0
    fi
  done
  printf 'unknown'
}

# ns_hook_copy_note <ns-dir> <host> <session> <plugin-root> — record that this copy of the plugin
# answered a hook in this session, at most once a minute per copy. Two copies that both run their
# hooks in one session record two roots under one session id, which Start refuses and Doctor names.
# Lines are `epoch<TAB>host<TAB>session<TAB>root<TAB>version`; appending keeps two copies writing at
# once from losing each other's line, and the file is cut back to its last day now and then.
ns_hook_copy_note() {
  local f root now last tmp
  [ -n "$3" ] || return 0
  ns_layout_set f "$1" hook-copies || return 0
  [ ! -L "$f" ] || return 0
  root="$(cd -P "$4" 2>/dev/null && pwd)" || return 0
  now="$(date +%s)"
  if [ -f "$f" ]; then
    last="$(awk -F '\t' -v h="$2" -v s="$3" -v r="$root" '$2 == h && $3 == s && $4 == r { e = $1 } END { print e + 0 }' "$f" 2>/dev/null)"
    [ $((now - ${last:-0})) -ge 60 ] || return 0
  fi
  mkdir -p "${f%/*}" 2>/dev/null || return 0
  printf '%s\t%s\t%s\t%s\t%s\n' "$now" "$2" "$3" "$root" "$(ns_plugin_version "$root" "$2")" >>"$f" 2>/dev/null || return 0
  if [ "$(wc -l <"$f" | tr -d ' ')" -gt 500 ]; then
    tmp="$f.$$"
    if ! { awk -F '\t' -v cut="$((now - 86400))" '$1 >= cut' "$f" >"$tmp" 2>/dev/null && mv "$tmp" "$f"; }; then
      rm -f "$tmp"
    fi
  fi
}

# ns_hook_copies <ns-dir> <host> <window-seconds> — the plugin copies that answered this host's
# hooks in its most recent session within the window, one `root<TAB>version` per line. Nothing when
# no session answered in that time.
ns_hook_copies() {
  local f now dir
  ns_layout_set f "$1" hook-copies || return 0
  # Resolved here, not at load: the /bin/sh dispatchers source this file and only bash calls this.
  dir="${BASH_SOURCE[0]%/*}"
  [ "$dir" != "${BASH_SOURCE[0]}" ] || dir=.
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  now="$(date +%s)"
  awk -F '\t' -v h="$2" -v cut="$((now - $3))" -f "$dir/ownership-hook-copies.awk" "$f" 2>/dev/null | LC_ALL=C sort
}

# True when .shift-session is a real file, not a planted symlink.
ns_session_present() { # <ns-dir>
  local rec
  ns_layout_set rec "$1" session
  [ -f "$rec" ] && [ ! -L "$rec" ]
}

# Prints one line of a real .shift-session file. Empty when the path is missing or a symlink.
ns_session_line() { # <ns-dir> <line>
  ns_session_present "$1" || return 0
  sed -n "$2p" "$(ns_layout_path "$1" session)" 2>/dev/null
}

# Which host owns this shift. Absent means a record written before hosts were distinguished,
# and every such record is Claude's — nothing else could have written one.
# The host that owns the shift: the one its session record names, or, before any conversation has
# recorded itself (a background worker that has not reached its first tool call), the lease's host.
ns_session_host() {
  local h
  h="$(ns_session_line "$1" 5 | tr -d '[:space:]')"
  [ -n "$h" ] || ! ns_lease_load "$1" || h="$NS_LEASE_HOST"
  printf '%s' "${h:-claude}"
}

# Codex `exec resume` accepts a session/thread id, not a rollout path or ChatGPT scratch handle.
# Fail closed on anything that is not a known resumable shape so recovery never claims it
# resumed a thread it did not.
# Prints: missing | resumable | malformed | unsupported
# Return 0 only for resumable.
ns_codex_identity_kind() {
  local id="$1"
  if [ -z "$id" ]; then
    printf 'missing'
    return 1
  fi
  if printf '%s' "$id" | grep -qE '[[:space:]/\\\$`;|&<>*]'; then
    printf 'malformed'
    return 1
  fi
  case "$id" in
    thread_*|conv_*|chatgpt-*|rollout-*|task_*|scratch_*|local|unknown)
      printf 'unsupported'
      return 1
      ;;
  esac
  if printf '%s' "$id" | grep -Eq '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'; then
    printf 'resumable'
    return 0
  fi
  if printf '%s' "$id" | grep -Eq '^[0-9a-fA-F]{32,}$'; then
    printf 'resumable'
    return 0
  fi
  printf 'unsupported'
  return 1
}

# ns_codex_turn_error <rollout> — how the thread's last turn ended, when it ended on an error.
#
# Codex records a failed model request on the turn's closing event: `task_complete` carries an
# `error` object with a `codex_error_info` kind (`usage_limit_exceeded`, `other`, …) and the
# session stays open and quiet. Prints that kind, `error` when the object names none, and nothing
# when the last turn boundary is a start or a clean completion, or the rollout cannot be read. The
# tail is bounded, since one rollout event can be large.
ns_codex_turn_error() {
  local rollout="$1" last kind
  [ -n "$rollout" ] && [ -f "$rollout" ] && [ ! -L "$rollout" ] || return 0
  last="$(tail -c 1048576 "$rollout" 2>/dev/null |
    grep -E '"payload":\{"type":"task_(started|complete)"' | tail -n 1)"
  case "$last" in *'"payload":{"type":"task_complete"'*) ;; *) return 0 ;; esac
  printf '%s' "$last" | grep -qE '[^\\]"error":\{' || return 0
  kind="$(printf '%s' "$last" | grep -oE '"codex_error_info":"[a-z_]+"' | tail -n 1 | cut -d'"' -f4)"
  printf '%s' "${kind:-error}"
}

# ns_codex_turn_error_at <rollout> — the epoch that errored turn completed, or nothing.
ns_codex_turn_error_at() {
  [ -n "$(ns_codex_turn_error "$1")" ] || return 0
  tail -c 1048576 "$1" 2>/dev/null | grep -E '"payload":\{"type":"task_complete"' | tail -n 1 |
    grep -oE '"completed_at":[0-9]+' | cut -d: -f2
}

# _ns_int <value> <min> <max> — that integer, or status 1 when it is not one in range.
_ns_int() {
  local n
  case "$1" in
    [0-9] | [0-9][0-9] | [0-9][0-9][0-9] | [0-9][0-9][0-9][0-9]) ;;
    *) return 1 ;;
  esac
  n=$((10#$1))
  [ "$n" -ge "$2" ] && [ "$n" -le "$3" ] || return 1
  printf '%s' "$n"
}

# _ns_codex_month_number <name> — 1–12 for an English month, or status 1.
_ns_codex_month_number() {
  case "$1" in
    jan | january) printf 1 ;;
    feb | february) printf 2 ;;
    mar | march) printf 3 ;;
    apr | april) printf 4 ;;
    may) printf 5 ;;
    jun | june) printf 6 ;;
    jul | july) printf 7 ;;
    aug | august) printf 8 ;;
    sep | september) printf 9 ;;
    oct | october) printf 10 ;;
    nov | november) printf 11 ;;
    dec | december) printf 12 ;;
    *) return 1 ;;
  esac
}

# _ns_codex_clock_hour <1-12> <am|pm> — the hour on a 24-hour clock, or status 1.
_ns_codex_clock_hour() {
  local h
  h="$(_ns_int "$1" 1 12)" || return 1
  case "$2" in
    am) [ "$h" -eq 12 ] && h=0 ;;
    pm) [ "$h" -eq 12 ] || h=$((h + 12)) ;;
    *) return 1 ;;
  esac
  printf '%s' "$h"
}

# _ns_codex_local_epoch <year> <month> <day> <hour> <minute> — that local minute as an
# epoch. Status 1 when it is not a real minute, so a date date(1) would roll over is
# refused. The first date spelling is BSD, the second GNU.
_ns_codex_local_epoch() {
  local year month day hour minute stamp epoch back
  year="$(_ns_int "$1" 1970 9999)" || return 1
  month="$(_ns_int "$2" 1 12)" || return 1
  day="$(_ns_int "$3" 1 31)" || return 1
  hour="$(_ns_int "$4" 0 23)" || return 1
  minute="$(_ns_int "$5" 0 59)" || return 1
  stamp="$(printf '%04d-%02d-%02d %02d:%02d:00' "$year" "$month" "$day" "$hour" "$minute")"
  epoch="$(LC_ALL=C date -j -f '%Y-%m-%d %H:%M:%S' "$stamp" +%s 2>/dev/null \
    || LC_ALL=C date -d "$stamp" +%s 2>/dev/null)" || return 1
  case "$epoch" in '' | *[!0-9]*) return 1 ;; esac
  back="$(LC_ALL=C date -r "$epoch" '+%Y-%m-%d %H:%M:%S' 2>/dev/null \
    || LC_ALL=C date -d "@$epoch" '+%Y-%m-%d %H:%M:%S' 2>/dev/null)" || return 1
  [ "$back" = "$stamp" ] || return 1
  printf '%s' "$epoch"
}

# _ns_codex_next_date <YYYY-MM-DD> — the next calendar day, so the clock survives a
# daylight-saving change. BSD date, then GNU date.
_ns_codex_next_date() {
  local next
  case "$1" in
    [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
    *) return 1 ;;
  esac
  next="$(LC_ALL=C date -j -v+1d -f '%Y-%m-%d' "$1" '+%Y-%m-%d' 2>/dev/null \
    || LC_ALL=C date -d "$1 + 1 day" '+%Y-%m-%d' 2>/dev/null)" || return 1
  case "$next" in
    [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) printf '%s' "$next" ;;
    *) return 1 ;;
  esac
}

# ns_codex_limit_message_reset <message> <failed-epoch> — the reset Codex names only in
# the error text. "try again at 3:43 PM" is the next such local minute after the failure.
# "try again at Dec 4th, 2026 3:43 PM" is that moment. Prints the epoch, or nothing when
# the text names neither. Mirrors Get-NSCodexLimitMessageReset.
ns_codex_limit_message_reset() {
  local text="$1" failed="${2:-}" lower parsed
  local kind='' f2='' f3='' f4='' f5='' f6='' f7=''
  local hour24 minute month_n ymd rest epoch next
  local IFS=' '
  lower="$(printf '%s' "$text" | LC_ALL=C tr '[:upper:]' '[:lower:]')"
  parsed="$(printf '%s\n' "$lower" | awk '
    {
      if (match($0, /try again at [a-z]+ [0-9][0-9]?(st|nd|rd|th), [0-9][0-9][0-9][0-9] [0-9][0-9]?:[0-9][0-9] [ap]m/)) {
        s = substr($0, RSTART, RLENGTH)
        split(s, a, /[ ,]+/)
        sub(/(st|nd|rd|th)$/, "", a[5])
        split(a[7], hm, ":")
        printf "dated %s %s %s %s %s %s\n", a[4], a[5], a[6], hm[1], hm[2], a[8]
        exit
      }
      if (match($0, /try again at [0-9][0-9]?:[0-9][0-9] [ap]m/)) {
        s = substr($0, RSTART, RLENGTH)
        split(s, a, /[ :]+/)
        printf "clock %s %s %s\n", a[4], a[5], a[6]
        exit
      }
    }
  ')"
  [ -n "$parsed" ] || return 0
  read -r kind f2 f3 f4 f5 f6 f7 <<<"$parsed" || return 0
  case "$kind" in
    dated)
      hour24="$(_ns_codex_clock_hour "$f5" "$f7")" || return 0
      minute="$(_ns_int "$f6" 0 59)" || return 0
      month_n="$(_ns_codex_month_number "$f2")" || return 0
      epoch="$(_ns_codex_local_epoch "$f4" "$month_n" "$f3" "$hour24" "$minute")" || return 0
      printf '%s' "$epoch"
      ;;
    clock)
      hour24="$(_ns_codex_clock_hour "$f2" "$f4")" || return 0
      minute="$(_ns_int "$f3" 0 59)" || return 0
      case "$failed" in '' | *[!0-9]*) return 0 ;; esac
      ymd="$(LC_ALL=C date -r "$failed" '+%Y-%m-%d' 2>/dev/null \
        || LC_ALL=C date -d "@$failed" '+%Y-%m-%d' 2>/dev/null)" || return 0
      case "$ymd" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
        *) return 0 ;;
      esac
      rest="${ymd#*-}"
      epoch="$(_ns_codex_local_epoch "${ymd%%-*}" "${rest%%-*}" "${rest#*-}" "$hour24" "$minute")" || return 0
      if [ "$epoch" -le "$failed" ]; then
        next="$(_ns_codex_next_date "$ymd")" || return 0
        rest="${next#*-}"
        epoch="$(_ns_codex_local_epoch "${next%%-*}" "${rest%%-*}" "${rest#*-}" "$hour24" "$minute")" || return 0
      fi
      [ "$epoch" -gt "$failed" ] || return 0
      printf '%s' "$epoch"
      ;;
  esac
}

# ns_codex_limit_reset <rollout> — when the last failed turn's usage limit clears, or nothing
# when its reset is unknown. A resets_at on the error or an exhausted window wins; otherwise
# a "try again at …" in the error message is read. Mirrors Get-NSCodexLimitReset.
ns_codex_limit_reset() {
  local rollout="$1" bin raw failed
  [ -n "$rollout" ] && [ -f "$rollout" ] && [ ! -L "$rollout" ] || return 0
  bin="$(ns_rules_awk_bin)" || return 0
  raw="$(tail -c 1048576 "$rollout" 2>/dev/null |
    LC_ALL=C "$bin" -v mode=recordfields \
      -v records='"type"[[:space:]]*:[[:space:]]*"(task_started|task_complete|token_count)"' \
      -v key="type payload.type payload.turn_id payload.completed_at \
payload.error.codex_error_info payload.error.resets_at payload.rate_limits.limit_id \
payload.rate_limits.primary.used_percent payload.rate_limits.primary.resets_at \
payload.rate_limits.secondary.used_percent payload.rate_limits.secondary.resets_at \
payload.error.message" \
      -f "$_NS_RULES_AWK_FILE" |
    LC_ALL=C "$bin" -F '\t' -f "${_NS_RULES_AWK_FILE%/*}/codex-limit.awk")" || raw=""
  case "$raw" in
    '' | *[!0-9]*)
      [ -n "$raw" ] || return 0
      failed="$(ns_codex_turn_error_at "$rollout")"
      ns_codex_limit_message_reset "$raw" "$failed"
      ;;
    *) printf '%s' "$raw" ;;
  esac
}

# Cursor CLI worker — the resumable id in ~/.cursor/chats. The origin IDE conversation
# stays on .shift-session; this file is the id agent --resume may legally receive.
ns_cursor_worker_present() { # <ns>
  local rec
  ns_layout_set rec "$1" worker
  [ -f "$rec" ] && [ ! -L "$rec" ]
}

ns_cursor_worker_id() { # <ns>
  ns_cursor_worker_present "$1" || return 0
  sed -n 1p "$(ns_layout_path "$1" worker)" 2>/dev/null
}

ns_cursor_worker_write() { # <ns> <cli_id>
  local ns="$1" id="$2" rec tmp
  [ -d "$ns" ] && [ -n "$id" ] || return 1
  ns_lease_safe_line "$id" || return 1
  case "$id" in
    *[[:space:]/\\\$\`\;\|\&\<\>\*]*) return 1 ;;
  esac
  ns_layout_set rec "$ns" worker
  mkdir -p "${rec%/*}" 2>/dev/null || :
  tmp="$rec.tmp.$$.$RANDOM"
  (umask 077; printf '%s\n' "$id" >"$tmp") || { rm -f "$tmp"; return 1; }
  [ -L "$rec" ] && rm -f "$rec"
  mv -f "$tmp" "$rec"
}

ns_cursor_store_kind() { # <transcript-path>
  case "$1" in
    */agent-transcripts/*) printf 'ide' ;;
    */.cursor/chats/* | */.cursor/chats) printf 'cli' ;;
    *) printf 'unknown' ;;
  esac
}

# The punch list moved under a Cursor worker: the shift ended, or a box is ticked. A quiet
# origin tab's own earlier ticks are not this by themselves; the caller also requires the
# recovery lease the revival took.
ns_cursor_shift_moved() { # <ns>
  local ended ticked punch
  ns_layout_set ended "$1" ended
  if [ -f "$ended" ] && [ ! -L "$ended" ]; then
    return 0
  fi
  punch="$(ns_layout_path "$1" punch-list)"
  ticked="$(ns_ticked_boxes "$punch" 2>/dev/null)" || return 1
  case "$ticked" in
    '' | *[!0-9]*) return 1 ;;
  esac
  [ "$ticked" -gt 0 ]
}

# A recorded worker holds the shift only once a revival ran it: the lease carries a recovery
# nonce and the process that revival fenced the site for, and that process is still alive or
# the shift moved while the worker held it. An id with no such run behind it names a chat that
# never started. A revival that exited without moving the shift leaves the origin tab the owner.
ns_cursor_worker_ran() { # <ns>
  [ -n "$(ns_cursor_worker_id "$1")" ] || return 1
  ns_lease_valid "$1" || return 1
  [ "$NS_LEASE_HOST" = cursor ] && [ -n "$NS_LEASE_NONCE" ] && [ -n "$NS_LEASE_PID" ] || return 1
  ns_lease_pid_live "$1" && return 0
  ns_cursor_shift_moved "$1"
}

# Origin IDE tab while a different CLI worker holds the shift.
ns_cursor_stale_origin() { # <ns> <sid>
  local rec worker
  rec="$(ns_session_line "$1" 1)"
  worker="$(ns_cursor_worker_id "$1")"
  [ -n "$rec" ] && [ -n "$worker" ] && [ -n "${2:-}" ] \
    && [ "$2" = "$rec" ] && [ "$2" != "$worker" ] \
    && ns_cursor_worker_ran "$1"
}

# A model id Cursor will accept as --model. Anything else is not passed.
ns_cursor_model_safe() {
  case "$1" in
    '' | -*) return 1 ;;
  esac
  ns_ascii_only "$1" lower upper digit ._:- || return 1
  [ "${#1}" -le 80 ]
}

# ns_cursor_rules_override <ns> — "1<TAB>force<TAB>trust" when recovery.cursorFlags names a
# permission flag, else "0<TAB>0<TAB>0". --yolo is the documented alias of --force.
# An empty list is not an override: the process argv stands.
ns_cursor_rules_override() {
  local rules raw force=0 trust=0
  ns_layout_set rules "$1" rules || { printf '0\t0\t0'; return 0; }
  [ -f "$rules" ] && [ ! -L "$rules" ] || { printf '0\t0\t0'; return 0; }
  raw="$(ns_rules_get_in "$rules" recovery cursorFlags 2>/dev/null || true)"
  if ! printf '%s' "$raw" | grep -qE '"--(force|yolo|trust)"'; then
    printf '0\t0\t0'
    return 0
  fi
  printf '%s' "$raw" | grep -qE '"--(force|yolo)"' && force=1
  printf '%s' "$raw" | grep -qF '"--trust"' && trust=1
  printf '1\t%s\t%s' "$force" "$trust"
}

# ns_cursor_args_parse <command-line> — 0 when this command is agent or cursor-agent.
# Sets NS_CURSOR_ARG_MODEL, NS_CURSOR_ARG_FORCE, NS_CURSOR_ARG_TRUST, NS_CURSOR_ARG_MODEL_KNOWN.
ns_cursor_args_parse() {
  local tok base found=0 want="" model="" force=0 trust=0 seen=0 noglob=0
  NS_CURSOR_ARG_MODEL=""
  NS_CURSOR_ARG_FORCE=0
  NS_CURSOR_ARG_TRUST=0
  NS_CURSOR_ARG_MODEL_KNOWN=0
  case $- in *f*) noglob=1 ;; esac
  set -f
  # shellcheck disable=SC2086 # ps prints one field per argv; models and flags have no spaces
  set -- $1
  [ "$noglob" -eq 1 ] || set +f
  for tok in "$@"; do
    if [ "$found" -eq 0 ]; then
      base="${tok##*/}"
      case "$base" in
        agent | cursor-agent) found=1 ;;
      esac
      continue
    fi
    if [ "$want" = model ]; then
      want=""
      case "$tok" in
        -*) ;;
        *) ns_cursor_model_safe "$tok" && model="$tok" ;;
      esac
      continue
    fi
    case "$tok" in
      --) break ;;
      --model=*)
        seen=1
        base="${tok#--model=}"
        ns_cursor_model_safe "$base" && model="$base"
        ;;
      --model) want=model; seen=1 ;;
      --force | --yolo) force=1 ;;
      --trust) trust=1 ;;
    esac
  done
  [ "$found" -eq 1 ] || return 1
  NS_CURSOR_ARG_MODEL="$model"
  NS_CURSOR_ARG_FORCE=$force
  NS_CURSOR_ARG_TRUST=$trust
  if [ "$seen" -eq 0 ] || [ -n "$model" ]; then
    NS_CURSOR_ARG_MODEL_KNOWN=1
  fi
  return 0
}

# ns_cursor_cli_observed [start-pid] — the nearest agent or cursor-agent ancestor. 1 when none
# can be read. The hook payload is not a substitute: its model_id is the base model.
ns_cursor_cli_observed() {
  local start="${1:-$$}" p="" hops=0 args=""
  ns_have_cmd ps || return 1
  p="$start"
  while [ "$hops" -lt 16 ]; do
    case "$p" in '' | *[!0-9]*) return 1 ;; esac
    [ "$p" -gt 1 ] || return 1
    args="$(ps -ww -o args= -p "$p" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')"
    if [ -n "$args" ] && ns_cursor_args_parse "$args"; then
      return 0
    fi
    p="$(ps -o ppid= -p "$p" 2>/dev/null | tr -d '[:space:]')"
    hops=$((hops + 1))
  done
  return 1
}

# ns_cursor_launch_read <ns> — model, force, trust, then 1/0 for whether each field was recorded.
# A missing file is an empty model, no flags, and nothing known.
ns_cursor_launch_read() {
  local f model="" force=0 trust=0 model_known=0 force_known=0 trust_known=0 line key val
  f="$(ns_layout_path "$1" cursor-launch 2>/dev/null || true)"
  if [ -n "$f" ] && [ -f "$f" ] && [ ! -L "$f" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
      key="${line%%=*}"
      val="${line#*=}"
      case "$key" in
        model)
          model_known=1
          model=""
          ns_cursor_model_safe "$val" && model="$val"
          ;;
        force)
          force_known=1
          force=0
          [ "$val" = 1 ] && force=1
          ;;
        trust)
          trust_known=1
          trust=0
          [ "$val" = 1 ] && trust=1
          ;;
      esac
    done <"$f"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s' "$model" "$force" "$trust" "$model_known" "$force_known" "$trust_known"
}

_ns_cursor_launch_write_body() { # ns body
  local f dir tmp
  ns_layout_parent "$1" cursor-launch || return 1
  f="$(ns_layout_path "$1" cursor-launch)"
  dir="${f%/*}"
  tmp="$(mktemp "$dir/.cursor-launch.XXXXXX")" || return 1
  printf '%s' "$2" >"$tmp"
  mv -f "$tmp" "$f"
}

# ns_cursor_launch_note <ns> <json>
# The first Cursor hook freezes the CLI ancestor's --model, --force and --trust. A non-empty
# recovery.cursorFlags list replaces the two permission flags. The payload's model is never
# recorded: model_id is the base model, and the variant is the --model the process was started
# with. A field that cannot be read is omitted. A later hook changes nothing.
ns_cursor_launch_note() {
  local ns="$1" rec body="" over force=0 trust=0 model=""
  local model_known=0 force_known=0 trust_known=0
  : "${2:-}"
  [ -d "$ns" ] || return 0
  rec="$(ns_layout_path "$ns" cursor-launch 2>/dev/null || true)"
  [ -n "$rec" ] && [ ! -L "$rec" ] || return 0
  [ -f "$rec" ] && return 0
  if ns_cursor_cli_observed "$$"; then
    model="$NS_CURSOR_ARG_MODEL"
    force="$NS_CURSOR_ARG_FORCE"
    trust="$NS_CURSOR_ARG_TRUST"
    model_known="$NS_CURSOR_ARG_MODEL_KNOWN"
    force_known=1
    trust_known=1
  fi
  over="$(ns_cursor_rules_override "$ns")"
  if [ "${over%%$'\t'*}" = 1 ]; then
    over="${over#*$'\t'}"
    force="${over%%$'\t'*}"
    trust="${over#*$'\t'}"
    force_known=1
    trust_known=1
  fi
  if [ "$model_known" = 1 ]; then
    body="${body}model=${model}"$'\n'
  fi
  if [ "$force_known" = 1 ]; then
    body="${body}force=${force}"$'\n'
  fi
  if [ "$trust_known" = 1 ]; then
    body="${body}trust=${trust}"$'\n'
  fi
  if [ -n "${NIGHTSHIFT_WORKER_EFFORT:-}" ]; then
    body="${body}effort=${NIGHTSHIFT_WORKER_EFFORT}"$'\n'
  fi
  _ns_cursor_launch_write_body "$ns" "$body" || return 0
}

# ns_cursor_model_missing <model> — 0 when `agent --list-models` names a catalog that lacks it.
# An empty or failed listing is not a reason to call the model unavailable.
ns_cursor_model_missing() {
  local model="$1" list line
  [ -n "$model" ] || return 1
  list="$(agent --list-models 2>/dev/null || true)"
  [ -n "$(printf '%s' "$list" | tr -d '[:space:]')" ] || return 1
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%%$'\r'}"
    case "$line" in
      "$model" | "$model"[[:space:]]*) return 1 ;;
    esac
  done <<EOF
$list
EOF
  return 0
}

ns_cursor_resume_command() { # <ns> <workspace>
  local worker workspace
  worker="$(ns_cursor_worker_id "$1")"
  workspace="$2"
  [ -n "$worker" ] && [ -n "$workspace" ] || return 1
  printf 'agent --resume="%s" --workspace "%s"' "$worker" "$workspace"
}

ns_cursor_pointer_message() { # <ns> <workspace>
  local cmd
  cmd="$(ns_cursor_resume_command "$1" "$2")" || return 1
  printf 'BLOCKED: this shift session died and continued in a recovered CLI session. To see it, run this in a terminal: %s. To stop it from this chat, ask Nightshift to stop.' "$cmd"
}

# Owner asking this tab to end the shift — not ordinary work on the dead thread.
ns_cursor_stop_request() { # <prompt>
  printf '%s' "${1:-}" | grep -qiE \
    'ask[[:space:]]+nightshift[[:space:]]+to[[:space:]]+stop|[[:space:]/]nightshift[[:space:]]+stop|/nightshift:stop|stop[[:space:]]+the[[:space:]]+shift'
}


# .shift-pulse — overwrite-only liveness: "epoch session-id" (unix seconds).
# Fresh: epoch within 2 * watchMinutes. Stale: older than that, or never written
# and at least two wake intervals have passed since arm (or the supplied clock).
ns_pulse_epoch() { # <ns>
  local f line epoch
  ns_layout_set f "$1" pulse
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  IFS= read -r line <"$f" || true
  epoch="${line%% *}"
  case "$epoch" in '' | *[!0-9]*) return 0 ;; esac
  printf '%s' "$epoch"
}

ns_pulse_fresh() { # <ns> <interval_min>
  local epoch now window interval="${2:-0}"
  epoch="$(ns_pulse_epoch "$1")"
  [ -n "$epoch" ] || return 1
  case "$interval" in '' | *[!0-9]*) interval=0 ;; esac
  window=$((interval * 120))
  now="$(date +%s)"
  [ $((now - epoch)) -lt "$window" ]
}

ns_pulse_stale() { # <ns> <interval_min> [clock_epoch]
  local ns="$1" interval="${2:-0}" clock="${3:-}" now epoch window armed
  case "$interval" in '' | *[!0-9]*) interval=0 ;; esac
  window=$((interval * 120))
  now="$(date +%s)"
  epoch="$(ns_pulse_epoch "$ns")"
  if [ -n "$epoch" ]; then
    [ $((now - epoch)) -ge "$window" ]
    return
  fi
  ns_layout_set armed "$ns" armed
  if [ -f "$armed" ] && [ ! -L "$armed" ]; then
    clock="$(ns_mtime "$armed")"
  fi
  case "$clock" in '' | *[!0-9]*) clock="$now" ;; esac
  [ $((now - clock)) -ge "$window" ]
}

# Live lease holder pid. Empty pid is not live and does not decide death.
ns_lease_pid_live() { # <ns>
  ns_lease_valid "$1" || return 1
  [ -n "$NS_LEASE_PID" ] || return 1
  ns_recorded_process "$NS_LEASE_PID" "$NS_LEASE_START"
}

ns_fence_print() { # <action> <duplicate> <fenced> <active> <takeover>
  local action="$1" duplicate="$2" fenced="$3" active="$4" takeover="$5"
  local json_true=true json_false=false
  printf '{\n'
  printf '  "action": "%s",\n' "$action"
  printf '  "duplicateWorkerRejected": %s,\n' "$([ "$duplicate" -eq 1 ] && printf '%s' "$json_true" || printf '%s' "$json_false")"
  printf '  "kind": "handoff-fence",\n'
  printf '  "priorOwnerFenced": %s,\n' "$([ "$fenced" -eq 1 ] && printf '%s' "$json_true" || printf '%s' "$json_false")"
  printf '  "priorWorkerActive": %s,\n' "$([ "$active" -eq 1 ] && printf '%s' "$json_true" || printf '%s' "$json_false")"
  printf '  "schemaVersion": 1,\n'
  printf '  "takeoverAllowed": %s,\n' "$([ "$takeover" -eq 1 ] && printf '%s' "$json_true" || printf '%s' "$json_false")"
  printf '  "twoActiveWorkersAllowed": false\n'
  printf '}\n'
}

# Worker fence from on-disk lease / session / pid. Model-authored flags are not consulted.
# Prints a handoff-fence object. 0 proceed · 1 refuse · 2 unavailable
ns_fence_check() { # <ns>
  local ns="$1"
  local prior_fenced=0 prior_active=0 duplicate=0 takeover=0 action=refuse
  local session_exists=0 session_pid="" session_start="" session_host="" session_sid=""
  local lease_rc sess_rc rec

  if [ -z "$ns" ] || [ ! -d "$ns" ] || [ -L "$ns" ]; then
    ns_fence_print refuse 0 0 0 0
    return 2
  fi

  if ! ns_lease_load "$ns"; then
    ns_fence_print refuse 0 0 0 0
    return 2
  fi

  ns_layout_set rec "$ns" session
  if [ -e "$rec" ] || [ -L "$rec" ]; then
    if ! ns_session_present "$ns"; then
      ns_fence_print refuse 0 0 0 0
      return 2
    fi
    session_exists=1
    session_sid="$(ns_session_line "$ns" 1)"
    session_pid="$(ns_session_line "$ns" 3 | tr -d '[:space:]')"
    session_start="$(ns_session_line "$ns" 4)"
    session_host="$(ns_session_line "$ns" 5 | tr -d '[:space:]')"
    [ -n "$session_host" ] || session_host=claude
    if ! ns_host_known "$session_host"; then
      ns_fence_print refuse 0 0 0 0
      return 2
    fi
    [ -n "$session_sid" ] || {
      ns_fence_print refuse 0 0 0 0
      return 2
    }
  fi

  if [ -z "$NS_LEASE_PID" ]; then
    prior_fenced=1
  else
    ns_recorded_process "$NS_LEASE_PID" "$NS_LEASE_START"
    lease_rc=$?
    case "$lease_rc" in
      0) prior_active=1 ;;
      1) prior_fenced=1 ;;
      *)
        ns_fence_print refuse 0 0 0 0
        return 2
        ;;
    esac
  fi

  if [ "$session_exists" -eq 1 ] && [ -n "$session_pid" ]; then
    ns_recorded_process "$session_pid" "$session_start"
    sess_rc=$?
    case "$sess_rc" in
      0)
        if [ -n "$NS_LEASE_PID" ] && [ "$session_pid" != "$NS_LEASE_PID" ]; then
          duplicate=1
        fi
        prior_active=1
        prior_fenced=0
        ;;
      1) ;;
      *)
        ns_fence_print refuse 0 0 0 0
        return 2
        ;;
    esac
  fi

  if [ "$prior_active" -eq 0 ] && [ "$duplicate" -eq 0 ] && [ "$prior_fenced" -eq 1 ]; then
    takeover=1
    action=proceed
    ns_fence_print "$action" "$duplicate" "$prior_fenced" "$prior_active" "$takeover"
    return 0
  fi
  ns_fence_print refuse "$duplicate" "$prior_fenced" "$prior_active" 0
  return 1
}

# A coordinator that cannot continue walks workers.coordinator.fallback forward, never back.
# The wait is read live, so a run's own rules file beats the shared one. An empty fallback, or
# no entry after the host that owns the shift, leaves today's revival untouched.

ns_coordinator_fallback_rows() {
  printf '%s' "$1" | LC_ALL=C awk '
    function skip() { while (i <= n && substr(s, i, 1) ~ /[[:space:]]/) i++ }
    function parse_string(    c, out) {
      if (substr(s, i, 1) != "\"") return ""
      i++
      out = ""
      while (i <= n) {
        c = substr(s, i, 1)
        if (c == "\\") { i += 2; out = out substr(s, i - 1, 1); continue }
        if (c == "\"") { i++; return out }
        out = out c
        i++
      }
      return out
    }
    { s = s $0 }
    END {
      n = length(s)
      i = 1
      skip()
      if (substr(s, i, 1) != "[") exit
      i++
      while (i <= n) {
        skip()
        if (substr(s, i, 1) == "]") exit
        if (substr(s, i, 1) != "{") exit
        i++
        host = ""
        model = ""
        effort = ""
        while (i <= n) {
          skip()
          if (substr(s, i, 1) == "}") { i++; break }
          key = parse_string()
          skip()
          if (substr(s, i, 1) == ":") i++
          skip()
          val = parse_string()
          if (key == "host") host = val
          else if (key == "model") model = val
          else if (key == "effort") effort = val
          skip()
          if (substr(s, i, 1) == ",") i++
        }
        printf "%s\t%s\t%s\n", host, model, effort
        skip()
        if (substr(s, i, 1) == ",") i++
      }
    }
  '
}

# The next fallback entry after the host that owns the shift. The first entry when this host
# is not in the list. Nothing when the list is empty or this host is its last entry.
ns_coordinator_next() { # <ns> <project>
  local ns="$1" project="$2" file="" json="" current="" host="" model="" effort=""
  local -a hosts=() models=() efforts=()
  local i=0 pos=-1 next=0
  file="$(ns_layout_path "$ns" rules 2>/dev/null || true)"
  [ -n "$file" ] || return 1
  json="$(ns_rules_get_in "$file" workers coordinator.fallback 2>/dev/null || true)"
  case "$json" in '' | null | '[]') return 1 ;; esac
  current="$(ns_session_host "$ns")"
  while IFS=$'\t' read -r host model effort; do
    [ -n "$host" ] || continue
    ns_host_known "$host" || continue
    hosts+=("$host")
    models+=("$model")
    efforts+=("$effort")
  done <<EOF
$(ns_coordinator_fallback_rows "$json")
EOF
  [ "${#hosts[@]}" -gt 0 ] || return 1
  for i in "${!hosts[@]}"; do
    if [ "${hosts[$i]}" = "$current" ]; then
      pos=$i
      break
    fi
  done
  if [ "$pos" -lt 0 ]; then
    printf '%s\t%s\t%s' "${hosts[0]}" "${models[0]}" "${efforts[0]}"
    return 0
  fi
  next=$((pos + 1))
  [ "$next" -lt "${#hosts[@]}" ] || return 1
  printf '%s\t%s\t%s' "${hosts[$next]}" "${models[$next]}" "${efforts[$next]}"
}

# How many hours ahead a usage-limit reset may be for the watchman to wait for it. Past that, it
# does not revive the limited shift and stands by for the owner. 0 waits for any reset.
NS_LIMIT_MAX_WAIT_HOURS_DEFAULT=5

# ns_limit_max_wait_hours <project> — watchLimitMaxWaitHours, which NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS
# overrides. Missing or not whole hours is the default.
ns_limit_max_wait_hours() {
  local v
  v="$(rule "$1" watchLimitMaxWaitHours "${NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS:-}")"
  case "$v" in
    '' | *[!0-9]*) printf '%s' "$NS_LIMIT_MAX_WAIT_HOURS_DEFAULT" ;;
    *) printf '%s' "$((10#$v))" ;;
  esac
}

# ns_limit_reset_too_far <project> <reset-epoch> [now] — status 0 when the reset is further ahead
# than ns_limit_max_wait_hours. An unknown reset (empty or 0) is never too far.
ns_limit_reset_too_far() {
  local reset="$2" now="${3:-}" hours
  case "$reset" in '' | *[!0-9]*) return 1 ;; esac
  [ "$reset" -gt 0 ] || return 1
  case "$now" in '' | *[!0-9]*) now="$(date +%s)" ;; esac
  hours="$(ns_limit_max_wait_hours "$1")"
  [ "$hours" -gt 0 ] || return 1
  [ $((reset - now)) -gt $((hours * 3600)) ]
}

ns_coordinator_wait_minutes() { # <project>
  local file="" value=""
  file="$(ns_layout_path "$1/.nightshift" rules 2>/dev/null || true)"
  [ -n "$file" ] || { printf '20'; return 0; }
  value="$(ns_rules_get_in "$file" workers coordinator.waitMinutes 2>/dev/null || true)"
  case "$value" in
    '' | *[!0-9]*) printf '20' ;;
    *) printf '%s' "$((10#$value))" ;;
  esac
}

ns_coordinator_stall_read() { # <ns>
  local file="" line=""
  NS_COORD_UNREPORTED=0
  NS_COORD_REFUSED=0
  file="$(ns_layout_path "$1" coordinator-stall 2>/dev/null || true)"
  [ -n "$file" ] && [ -f "$file" ] && [ ! -L "$file" ] || return 0
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    case "$line" in
      unreported=*[!0-9]*) ;;
      unreported=*) NS_COORD_UNREPORTED="${line#unreported=}" ;;
      refused=*[!0-9]*) ;;
      refused=*) NS_COORD_REFUSED="${line#refused=}" ;;
    esac
  done <"$file"
}

ns_coordinator_stall_write() { # <ns> <unreported> <refused>
  local file="" tmp=""
  file="$(ns_layout_path "$1" coordinator-stall 2>/dev/null || true)"
  [ -n "$file" ] || return 1
  mkdir -p "${file%/*}" 2>/dev/null || :
  tmp="$file.tmp.$$.$RANDOM"
  printf 'unreported=%s\nrefused=%s\n' "$2" "$3" >"$tmp" || { rm -f "$tmp"; return 1; }
  mv -f "$tmp" "$file"
}

ns_coordinator_clear() { # <ns>
  local file=""
  file="$(ns_layout_path "$1" coordinator-stall 2>/dev/null || true)"
  [ -n "$file" ] || return 0
  rm -f "$file"
}

# A reset a host wrote into its own record. Codex and Claude use the readers that already
# know their records. Cursor and Antigravity are read where they report the same fields.
ns_coordinator_reported_reset() { # <record>
  local record="$1" best="" line="" failed=""
  [ -n "$record" ] && [ -f "$record" ] && [ ! -L "$record" ] || { printf '0'; return 0; }
  best="$(tail -c 1048576 "$record" 2>/dev/null | LC_ALL=C awk '
    {
      s = $0
      while (match(s, /"resetsAt"[[:space:]]*:[[:space:]]*[0-9]+/) || match(s, /"resets_at"[[:space:]]*:[[:space:]]*[0-9]+/)) {
        n = substr(s, RSTART, RLENGTH)
        sub(/^[^0-9]*/, "", n)
        if (length(n) > 11) n = substr(n, 1, length(n) - 3)
        if (n + 0 > best) best = n + 0
        s = substr(s, RSTART + RLENGTH)
      }
    }
    END { print best + 0 }
  ')"
  case "$best" in '' | *[!0-9]*) best=0 ;; esac
  if [ "$best" != 0 ]; then
    printf '%s' "$best"
    return 0
  fi
  # tolower, not IGNORECASE: the system awk on macOS has no IGNORECASE variable.
  line="$(tail -c 1048576 "$record" 2>/dev/null | LC_ALL=C awk 'tolower($0) ~ /try again at/ { kept = $0 } END { print kept }')"
  [ -n "$line" ] || { printf '0'; return 0; }
  failed="$(stat -c %Y "$record" 2>/dev/null || stat -f %m "$record" 2>/dev/null || printf '0')"
  best="$(ns_codex_limit_message_reset "$line" "$failed" 2>/dev/null || true)"
  case "$best" in '' | *[!0-9]*) printf '0' ;; *) printf '%s' "$best" ;; esac
}

ns_coordinator_limit_reset() { # <host> <record>
  local reset=""
  case "$1" in
    codex) reset="$(ns_codex_limit_reset "$2" 2>/dev/null || true)" ;;
    claude) reset="$(ns_claude_limit_reset "$2" 2>/dev/null || true)" ;;
    cursor | antigravity) reset="$(ns_coordinator_reported_reset "$2")" ;;
    *) reset=0 ;;
  esac
  case "$reset" in '' | *[!0-9]*) printf '0' ;; *) printf '%s' "$reset" ;; esac
}

ns_coordinator_record() { # <ns> [record]
  local record="${2-}"
  if [ -z "$record" ] && declare -F limit_record >/dev/null 2>&1; then
    record="$(limit_record)"
  fi
  if [ -z "$record" ]; then
    record="$(ns_session_line "$1" 2)"
  fi
  printf '%s' "${record%$'\r'}"
}

# stay — the wake goes on as it does today.
# hold<TAB>line — stand by this wake; the line is logged once.
# switch<TAB>host<TAB>model<TAB>effort<TAB>why<TAB>reset — start the next host.
ns_coordinator_decide() { # <ns> <project> <verdict> [record]
  local ns="$1" project="$2" verdict="$3" record="" host="" reset="" now="" wait="" since="" next=""
  record="$(ns_coordinator_record "$ns" "${4-}")"
  host="$(ns_session_host "$ns")"
  case "$verdict" in
    auto-continue | usage-limit | limited | idle) ;;
    wait | wedge)
      if ! ns_limit_turn_ended "$host" "$record"; then
        reset="$(ns_coordinator_limit_reset "$host" "$record")"
        [ "$reset" != 0 ] || { printf 'stay'; return 0; }
      fi
      ;;
    *) printf 'stay'; return 0 ;;
  esac
  next="$(ns_coordinator_next "$ns" "$project" || true)"
  [ -n "$next" ] || { printf 'stay'; return 0; }
  reset="$(ns_coordinator_limit_reset "$host" "$record")"
  now="$(date +%s)"
  wait="$(ns_coordinator_wait_minutes "$project")"
  ns_coordinator_stall_read "$ns"
  if [ "$reset" -gt "$now" ]; then
    ns_coordinator_stall_write "$ns" 0 "$NS_COORD_REFUSED" || true
    if [ $((reset - now)) -le $((wait * 60)) ]; then
      case "$verdict" in
        wait | auto-continue | usage-limit) printf 'stay' ;;
        *) printf 'hold\ta usage limit on %s resets inside the %s minute wait — standing by\n' "$host" "$wait" ;;
      esac
      return 0
    fi
    printf 'switch\t%s\tlater\t%s\n' "$next" "$reset"
    return 0
  fi
  if [ "$reset" -gt 0 ]; then
    ns_coordinator_stall_write "$ns" 0 "$NS_COORD_REFUSED" || true
    printf 'stay'
    return 0
  fi
  since="$NS_COORD_UNREPORTED"
  if [ "$since" -eq 0 ]; then
    since="$now"
    ns_coordinator_stall_write "$ns" "$since" "$NS_COORD_REFUSED" || true
  fi
  if [ "$now" -ge $((since + wait * 60)) ]; then
    printf 'switch\t%s\tunreported\tnone\n' "$next"
    return 0
  fi
  printf 'hold\tno reset reported for %s — waiting %s minutes before moving the coordinator\n' "$host" "$wait"
}

ns_coordinator_dest() { # <host> <model> <effort>
  if [ -n "$2" ] && [ -n "$3" ]; then
    printf '%s (%s, %s)' "$1" "$2" "$3"
  elif [ -n "$2" ]; then
    printf '%s (%s)' "$1" "$2"
  elif [ -n "$3" ]; then
    printf '%s (%s)' "$1" "$3"
  else
    printf '%s' "$1"
  fi
}

ns_coordinator_because() { # <why> <wait>
  case "$1" in
    later) printf 'the reset is later than the %s minute wait' "$2" ;;
    unreported) printf 'no reset in the record and the limit had not cleared after %s minutes' "$2" ;;
    refused) printf 'the host refused the revival twice' ;;
    *) printf '%s' "$1" ;;
  esac
}

# Start the next host's worker, take the lease, and hand the watch to that host.
# Status 0 exits the watchman. Status 1 leaves this wake on today's path.
ns_coordinator_switch() { # <ns> <project> <switch-line>
  local ns="$1" project="$2" line="$3"
  local _tag="" host="" model="" effort="" why="" reset="" left="" dest="" because="" message=""
  local wait="" scope="" env_name="" out="" prompt="" work="" pid="" sid="" start="" result=""
  local -a args=()
  IFS=$'\t' read -r _tag host model effort why reset <<EOF
$line
EOF
  [ -n "$host" ] || return 1
  left="$(ns_session_host "$ns")"
  wait="$(ns_coordinator_wait_minutes "$project")"
  scope="$(ns_recovery_effective_scope "$project" "$host")"
  env_name="$(ns_host_field "$host" PROJECT_ENV 2>/dev/null || true)"
  env_name="${env_name%% *}"
  [ -n "$env_name" ] || env_name="NIGHTSHIFT_PROJECT_DIR"
  out="$(ns_layout_path "$ns" worker-output 2>/dev/null || true)"
  [ -n "$out" ] || out="$ns/worker-output.log"
  prompt="${PROMPT_FRESH:-}"
  if [ -z "$prompt" ]; then
    prompt="$(ns_expand_injected_paths "$project" "$(rule "$project" freshRevivalPrompt "")")"
  fi
  work="${WORK_TARGET:-}"
  if [ -z "$work" ]; then
    work="$(ns_work_target "$project" 2>/dev/null || true)"
  fi
  [ -n "$work" ] || work="$project"
  [ -z "$model" ] || args+=(--model "$model")
  [ -z "$effort" ] || args+=(--effort "$effort")
  pid="$(ns_start_background_worker "$ns" "$host" "$work" "$env_name" "$project" "$out" "$scope" "$prompt" ${args[@]+"${args[@]}"})" || {
    ns_lease_restore_interactive "$ns" || true
    log_line "watchman: could not start the coordinator on $host"
    return 1
  }
  result="$(ns_layout_path "$ns" worker-result 2>/dev/null || true)"
  sid=""
  if [ -n "$result" ] && [ -f "$result" ] && [ ! -L "$result" ]; then
    sid="$(sed -n 's/^session=//p' "$result" | tail -n 1)"
  fi
  [ -n "$sid" ] || sid="switched"
  ns_lease_load "$ns" || true
  start="${NS_LEASE_START:-}"
  if ! ns_session_replace "$ns" "$sid" "" "$pid" "$start" "$host"; then
    kill "$pid" 2>/dev/null || true
    ns_lease_restore_interactive "$ns" || true
    log_line "watchman: could not start the coordinator on $host"
    return 1
  fi
  dest="$(ns_coordinator_dest "$host" "$model" "$effort")"
  because="$(ns_coordinator_because "$why" "$wait")"
  case "$reset" in '' | 0) reset="none" ;; esac
  message="moved the coordinator from $left to $dest — $because — reset $reset"
  log_line "watchman: $message"
  ns_parking_add "$ns" "$(printf -- '- [notice] %s — %s' "$(ts)" "$message")" || true
  ns_coordinator_clear "$ns" || true
  ns_coordinator_release_watch "$ns" "$project" "$host"
  exit 0
}

ns_coordinator_release_watch() { # <ns> <project> <host>
  local runtime="" starter=""
  [ -n "${NS_WATCHMAN_SCRIPT:-}" ] || return 0
  runtime="${NS_WATCHMAN_SCRIPT%/*/*}"
  starter="$runtime/start-watchman.sh"
  [ -f "$starter" ] || return 0
  # start-watchman will not arm while this process still holds the pid file, so a
  # detached waiter starts the new host's watchman once this process is gone.
  # shellcheck disable=SC2016 # the waiter runs in the child; nothing here expands
  ns_detach /dev/null bash -c '
    old="$1"; project="$2"; host="$3"; starter="$4"; run="$5"
    while kill -0 "$old" 2>/dev/null; do sleep 0.2; done
    if [ -n "$run" ]; then export NIGHTSHIFT_RUN="$run"; else unset NIGHTSHIFT_RUN; fi
    unset NIGHTSHIFT_WATCH_AGENT
    exec "$starter" --project "$project" --host "$host"
  ' ns-coordinator-watch "$$" "$2" "$3" "$starter" "${NIGHTSHIFT_RUN-}"
  if [ -n "${PIDFILE:-}" ]; then
    rm -f "$PIDFILE"
  fi
  trap - EXIT
}

# One failed revival. The second in a row, with a host left to try, switches.
ns_coordinator_refuse() { # <ns> <project>
  local ns="$1" project="$2" next="" count="" reset="" record="" host=""
  next="$(ns_coordinator_next "$ns" "$project" || true)"
  [ -n "$next" ] || return 1
  ns_coordinator_stall_read "$ns"
  count=$((NS_COORD_REFUSED + 1))
  ns_coordinator_stall_write "$ns" "$NS_COORD_UNREPORTED" "$count" || true
  [ "$count" -ge 2 ] || return 1
  host="$(ns_session_host "$ns")"
  record="$(ns_coordinator_record "$ns")"
  reset="$(ns_coordinator_limit_reset "$host" "$record")"
  [ "$reset" != 0 ] || reset="none"
  ns_coordinator_switch "$ns" "$project" "$(printf 'switch\t%s\trefused\t%s' "$next" "$reset")"
}
