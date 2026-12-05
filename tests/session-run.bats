#!/usr/bin/env bats
# A conversation stays on the run its session record names only while that run is armed and has
# not ended. Once the run has ended, selection falls through to the one armed run no session has
# bound yet, and the finished run's record is left as it is.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"

# site <name> — a version-3 state directory with no runs yet. Echoes the .nightshift path.
site() {
  local ns="$BATS_TEST_TMPDIR/$1/.nightshift"
  mkdir -p "$ns"
  printf '3\n' >"$ns/state-version"
  printf '%s' "$ns"
}

# selected <ns> <sid> — the run ns_select_session_run names, or empty when it names none.
selected() {
  bash -c 'unset NIGHTSHIFT_RUN
    . "$1"
    ns_select_session_run "$2" "$3"
    printf "%s" "${NIGHTSHIFT_RUN-}"' _ "$LIB" "$1" "$2"
}

# arm <ns> <run> — an armed run with no session record.
arm() {
  mkdir -p "$1/runs/$2/run"
  : >"$1/runs/$2/run/.shift-armed"
}

# bind <ns> <run> — the session record a finished or live run keeps. Echoes nothing.
bind() {
  mkdir -p "$1/runs/$2/run"
  printf 'this-session\n/tmp/t.jsonl\n\nstart\nclaude\n' >"$1/runs/$2/run/.shift-session"
}

@test "a finished run gives the conversation to the newly armed run, and keeps its record" {
  ns="$(site finished-next)"
  bind "$ns" old
  printf 'shiftId=done\n' >"$ns/runs/old/run/.ended"
  arm "$ns" new
  before="$(cksum "$ns/runs/old/run/.shift-session")"
  [ "$(selected "$ns" this-session)" = new ]
  [ "$(cksum "$ns/runs/old/run/.shift-session")" = "$before" ]
  [ ! -e "$ns/runs/new/run/.shift-session" ]
}

@test "an ended run that is still armed is not the conversation's run" {
  ns="$(site ended-still-armed)"
  bind "$ns" old
  : >"$ns/runs/old/run/.shift-armed"
  printf 'shiftId=done\n' >"$ns/runs/old/run/.ended"
  arm "$ns" new
  [ "$(selected "$ns" this-session)" = new ]
}

@test "a run that is still armed keeps the conversation" {
  ns="$(site still-armed)"
  bind "$ns" old
  : >"$ns/runs/old/run/.shift-armed"
  arm "$ns" new
  [ "$(selected "$ns" this-session)" = old ]
}
