#!/usr/bin/env bats
# A worker launch carries the model and effort it was given, in each host's own spelling.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"

# choice <host> <model> <effort> [passthrough...] — print status, flags, and the recorded pair.
choice() {
  bash -c '
    . "$1"; shift
    set -u
    host="$1"; model="$2"; effort="$3"; shift 3
    if [ $# -gt 0 ]; then
      ns_worker_launch_choice "$host" "$model" "$effort" "$@"
    else
      ns_worker_launch_choice "$host" "$model" "$effort"
    fi
    st=$?
    if [ ${#NS_WORKER_FLAGS[@]} -eq 0 ]; then printf "flags=\n"; else printf "flags=%s\n" "${NS_WORKER_FLAGS[*]}"; fi
    printf "model=%s\n" "${NS_WORKER_CHOICE_MODEL:-}"
    printf "effort=%s\n" "${NS_WORKER_CHOICE_EFFORT:-}"
    printf "err=%s\n" "${NS_WORKER_ERR:-}"
    exit "$st"
  ' _ "$LIB" "$@"
}

# launch <host> <model> <effort> — run the host command against a fake CLI that records its argv.
launch() {
  local bin="$BATS_TEST_TMPDIR/bin" log="$BATS_TEST_TMPDIR/argv" p
  mkdir -p "$bin"
  : >"$log"
  cat >"$bin/record-argv" <<'EOF'
#!/bin/sh
if [ "$1" = create-chat ]; then printf 'chat-77\n'; exit 0; fi
printf '%s\n' "$*" >>"$NS_ARGV_LOG"
EOF
  chmod +x "$bin/record-argv"
  for name in claude codex agent agy; do cp "$bin/record-argv" "$bin/$name"; done
  p="$(new_project "worker-$1")"
  run env PATH="$bin:$PATH" NS_ARGV_LOG="$log" bash -c '
    . "$1"; shift
    set -u
    ns_host_call "$1" host_worker_command "$2" host-default "$3" prompt "" "$4" "$5" || exit $?
    "${NS_WORKER_ARGV[@]}"
  ' _ "$LIB" "$1" "$p/.nightshift" "$p" "$2" "$3"
  [ "$status" -eq 0 ]
  RECORDED="$(cat "$log")"
}

@test "a passthrough effort is not read from the model beside it" {
  run bash -c '. "$1"; set -u; ns_worker_extra_value effort claude --model foo --effort high' _ "$LIB"
  [ "$status" -eq 0 ]
  [ "$output" = high ]
}

@test "claude spells --model and --effort, and the fake CLI records them" {
  launch claude sonnet high
  [[ "$RECORDED" == --add-dir\ *\ --session-id\ *\ -p\ --model\ sonnet\ --effort\ high\ prompt ]] || false
}

@test "codex spells -m and model_reasoning_effort" {
  launch codex sonnet high
  [[ "$RECORDED" == exec\ --add-dir\ *\ -m\ sonnet\ -c\ model_reasoning_effort=high\ prompt ]] || false
}

@test "cursor joins a base name and an effort, and a full name is passed as written" {
  launch cursor grok-4.7 xhigh
  [[ "$RECORDED" == --resume=chat-77\ -p\ --workspace\ *\ --output-format\ stream-json\ --model\ grok-4.7-xhigh\ prompt ]] || false
  run choice cursor grok-4.7-xhigh ""
  [ "$status" -eq 0 ]
  [[ "$output" == *"flags=--model grok-4.7-xhigh"* ]] || false
  run choice cursor grok-4.7-xhigh xhigh
  [ "$status" -eq 0 ]
  [[ "$output" == *"flags=--model grok-4.7-xhigh"* ]] || false
  [[ "$output" == *"effort=xhigh"* ]] || false
}

@test "antigravity spells --model and --effort" {
  launch antigravity sonnet high
  [[ "$RECORDED" == --add-dir\ *\ --model\ sonnet\ --effort\ high\ -p=prompt ]] || false
}

@test "no model and no effort leaves the command unchanged" {
  launch claude "" ""
  [[ "$RECORDED" == --add-dir\ *\ --session-id\ *\ -p\ prompt ]] || false
  [[ "$RECORDED" != *--model* ]] || false
  [[ "$RECORDED" != *--effort* ]] || false
  launch cursor "" ""
  [[ "$RECORDED" == --resume=chat-77\ -p\ --workspace\ *\ --output-format\ stream-json\ prompt ]] || false
  [[ "$RECORDED" != *--model* ]] || false
}

@test "cursor refuses a model that already carries a different effort" {
  run choice cursor grok-4.7-xhigh high
  [ "$status" -eq 1 ]
  [[ "$output" == *"err=cursor model grok-4.7-xhigh already carries xhigh, and --effort is high"* ]] || false
  run choice cursor 'claude-opus-4-8[effort=high,fast=false]' xhigh
  [ "$status" -eq 1 ]
  [[ "$output" == *"already carries high, and --effort is xhigh"* ]] || false
  run choice cursor 'claude-opus-4-8[effort=high,fast=false]' high
  [ "$status" -eq 0 ]
  [[ "$output" == *'flags=--model claude-opus-4-8[effort=high,fast=false]'* ]] || false
  run choice cursor "" high
  [ "$status" -eq 1 ]
  [[ "$output" == *"err=cursor needs a model to carry --effort high"* ]] || false
  run choice cursor foo-xhigh-fast xhigh
  [ "$status" -eq 1 ]
  [[ "$output" == *"already carries xhigh-fast, and --effort is xhigh"* ]] || false
}

@test "a passthrough option wins over the common spelling" {
  run choice claude sonnet high --model other
  [ "$status" -eq 0 ]
  [[ "$output" == *"flags=--effort high"* ]] || false
  [[ "$output" != *"sonnet"* ]] || false
  run bash -c '
    . "$1"; set -u
    ns_worker_launch_choice claude sonnet high --model other
    ns_worker_note_passthrough claude --model other
    printf "%s\n" "$NS_WORKER_CHOICE_MODEL"
  ' _ "$LIB"
  [ "$output" = other ]
  run choice codex sonnet high -m other
  [ "$status" -eq 0 ]
  [[ "$output" == *"flags=-c model_reasoning_effort=high"* ]] || false
  [[ "$output" != *"-m sonnet"* ]] || false
}

@test "a revival repeats the recorded model and effort" {
  p="$(new_project revival)"
  printf '2\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/run"
  printf 'host=claude\nmodel=sonnet\neffort=high\noutput=x\nstarted=now\n' >"$p/.nightshift/run/worker-result"
  run bash -c '
    . "$1"; set -u
    ns_worker_revival_flags "$2" claude claude --resume id -p prompt
    if [ ${#NS_WORKER_FLAGS[@]} -eq 0 ]; then printf "flags=\n"; else printf "flags=%s\n" "${NS_WORKER_FLAGS[*]}"; fi
  ' _ "$LIB" "$p/.nightshift"
  [ "$status" -eq 0 ]
  [ "$output" = "flags=--model sonnet --effort high" ]
}

@test "a revival does not add a model the command or the cursor launch record already decided" {
  p="$(new_project revival-skip)"
  printf '2\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/run"
  printf 'host=cursor\nmodel=grok-4.7-xhigh\neffort=xhigh\n' >"$p/.nightshift/run/worker-result"
  run bash -c '
    . "$1"; set -u
    ns_worker_revival_flags "$2" cursor agent --resume=id -p --model grok-4.7-xhigh prompt
    printf "%s\n" "${#NS_WORKER_FLAGS[@]}"
  ' _ "$LIB" "$p/.nightshift"
  [ "$output" = 0 ]
  printf 'model=grok-4.7-xhigh\n' >"$p/.nightshift/run/.cursor-launch"
  run bash -c '
    . "$1"; set -u
    ns_worker_revival_flags "$2" cursor agent --resume=id -p prompt
    printf "%s\n" "${#NS_WORKER_FLAGS[@]}"
  ' _ "$LIB" "$p/.nightshift"
  [ "$output" = 0 ]
  run bash -c '
    . "$1"; set -u
    ns_worker_revival_flags "$2" claude my-agent prompt
    printf "%s\n" "${#NS_WORKER_FLAGS[@]}"
  ' _ "$LIB" "$p/.nightshift"
  [ "$output" = 0 ]
}
