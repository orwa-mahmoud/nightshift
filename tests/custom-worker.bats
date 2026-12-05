#!/usr/bin/env bats
# A custom worker is an agent CLI named in workers.custom. The command is that template.
# An item line is never a command. Tokens come only from the usage definition.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
RUNTIME="$PLUGIN/runtime"
START_HELPER="$RUNTIME/start-helper.sh"
START_RUN="$RUNTIME/start-run.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }

start_run() { # <workspace> <plan> [extra args]
  local w="$1" plan="$2"
  shift 2
  (cd "$w" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$w" \
    bash "$START_RUN" --project "$w" --plan "$plan" --host claude "$@")
}

start_helper() { # <workspace> [extra args] — no --host; the caller passes --worker
  local w="$1"
  shift
  (cd "$w" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$w" \
    bash "$START_HELPER" --project "$w" "$@")
}

stop_run_processes() {
  local f pid rel base
  rel="$(lib ns_layout_run_dir "$1/.nightshift" "$2" 2>/dev/null)" || rel="runs/$2"
  base="$1/.nightshift/$rel"
  for f in "$base/run/.watchman" "$base/run/.shift-lease"; do
    [ -f "$f" ] || continue
    if [ "${f##*/}" = .watchman ]; then pid="$(sed -n 1p "$f")"; else pid="$(sed -n 5p "$f")"; fi
    case "$pid" in '' | *[!0-9]*) ;; *) pkill -P "$pid" 2>/dev/null || :; kill "$pid" 2>/dev/null || : ;; esac
  done
  if [ -f "$base/run/worker-result" ]; then
    pid="$(sed -n 's/^pid=//p' "$base/run/worker-result" | tail -n 1)"
    case "$pid" in '' | *[!0-9]*) ;; *) pkill -P "$pid" 2>/dev/null || :; kill "$pid" 2>/dev/null || : ;; esac
  fi
}

teardown() {
  [ -n "${PARENT_SITE:-}" ] || return 0
  stop_run_processes "$PARENT_SITE" export-csv
  stop_run_processes "$PARENT_SITE" export-csv-helper-ab12
  stop_run_processes "$PARENT_SITE" export-csv-helper-cd34
}

arm_parent() {
  local w="$1"
  start_run "$w" "Export CSV" >/dev/null || return 1
  sed -i.bak 's/<!-- id: [a-z0-9]* -->/<!-- id: ab12 -->/' "$w/.nightshift/runs/export-csv/punch-list.md"
  : >"$w/.nightshift/runs/export-csv/run/.shift-armed"
}

put_custom() { # <rules.json> <custom-object-json>
  jq --argjson custom "$2" '.workers.custom = $custom' "$1" >"$1.tmp"
  mv "$1.tmp" "$1"
}

install_fake() { # <name> <body>
  local bin="$BATS_TEST_TMPDIR/bin" name="$1"
  mkdir -p "$bin"
  printf '%s\n' "$2" >"$bin/$name"
  chmod +x "$bin/$name"
  export PATH="$bin:$PATH"
}

wait_ended() { # <worker-result>
  local i
  for i in $(seq 1 50); do
    grep -q '^ended=' "$1" && return 0
    sleep 0.2
  done
  return 1
}

@test "rules accept a custom worker and refuse a nested command or a bad name" {
  p="$(new_project custom-rules)"
  put_custom "$p/.nightshift/rules.json" '{"edit":{"command":"edit {prompt} {workdir}","usage":{"format":"json-line","inputTokens":"usage.inputTokens","outputTokens":"usage.outputTokens"}}}'
  run lib ns_rules_check "$p"
  [ "$status" -eq 0 ]
  run lib ns_rules_get_in "$p/.nightshift/rules.json" workers custom.edit.command
  [ "$status" -eq 0 ]
  [ "$output" = "edit {prompt} {workdir}" ]
  printf '%s\n' '{ "workers": { "custom": { "edit": { "command": { "run": "evil" } } } } }' >"$p/.nightshift/rules.json"
  run lib ns_rules_check "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "unexpected nesting" ]
  printf '%s\n' '{ "workers": { "custom": { "Bad": { "command": "x {prompt} {workdir}" } } } }' >"$p/.nightshift/rules.json"
  run lib ns_rules_check "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "unexpected nesting" ]
}

@test "a Worker line that is not a single name is never run" {
  marker="$BATS_TEST_TMPDIR/marker-line"
  run lib ns_custom_name_from_line "Worker: touch $marker"
  [ "$status" -eq 1 ]
  [ ! -e "$marker" ]
  run lib ns_custom_name_from_line "Worker: edit"
  [ "$status" -eq 0 ]
  [ "$output" = "edit" ]
}

@test "ns hosts lists custom workers and whether the program is on PATH" {
  p="$(new_project custom-hosts)"
  install_fake "ns-custom-fake" "#!/bin/sh"
  put_custom "$p/.nightshift/rules.json" '{"edit":{"command":"ns-custom-fake {prompt} {workdir}"},"missing":{"command":"ns-custom-missing {prompt} {workdir}"}}'
  run bash -c 'cd "$1" && CLAUDE_PROJECT_DIR="$1" . "$2" && ns_hosts_report' _ "$p" "$LIB"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'custom edit'
  printf '%s\n' "$output" | grep -qxF 'command ns-custom-fake'
  printf '%s\n' "$output" | grep -qxF 'installed yes'
  printf '%s\n' "$output" | grep -qxF 'custom missing'
  printf '%s\n' "$output" | grep -qxF 'command ns-custom-missing'
  printf '%s\n' "$output" | grep -qxF 'installed not installed'
  q="$(new_project custom-hosts-empty)"
  run bash -c 'cd "$1" && CLAUDE_PROJECT_DIR="$1" . "$2" && ns_hosts_report' _ "$q" "$LIB"
  [ "$status" -eq 0 ]
  ! printf '%s\n' "$output" | grep -q '^custom ' || false
}

@test "tokens are read from the last JSON line only when the definition names them" {
  log="$BATS_TEST_TMPDIR/usage.log"
  printf '%s\n' 'noise' '{"usage":{"inputTokens":11,"outputTokens":7}}' >"$log"
  run lib ns_custom_usage_text "$log" json-line usage.inputTokens usage.outputTokens
  [ "$status" -eq 0 ]
  [ "$output" = "input=11,output=7" ]
  printf '%s\n' '{"usage":{"inputTokens":0,"outputTokens":0}}' >"$log"
  run lib ns_custom_usage_text "$log" json-line usage.inputTokens usage.outputTokens
  [ "$output" = "input=0,output=0" ]
  printf '%s\n' '{"usage":{"inputTokens":11}}' >"$log"
  run lib ns_custom_usage_text "$log" json-line usage.inputTokens usage.outputTokens
  [ "$output" = "unavailable" ]
  [[ "$output" != *"=0"* ]] || false
  printf '%s\n' '{"usage":{"inputTokens":"11","outputTokens":7}}' >"$log"
  run lib ns_custom_usage_text "$log" json-line usage.inputTokens usage.outputTokens
  [ "$output" = "unavailable" ]
  printf '%s\n' '{"usage":{"inputTokens":11.5,"outputTokens":7}}' >"$log"
  run lib ns_custom_usage_text "$log" json-line usage.inputTokens usage.outputTokens
  [ "$output" = "unavailable" ]
  run lib ns_custom_usage_text "$log" "" usage.inputTokens usage.outputTokens
  [ "$output" = "unavailable" ]
}

@test "a custom helper receives the prompt and workdir, and its edits merge through the gate" {
  PARENT_SITE="$(runs_site "custom launch")"
  arm_parent "$PARENT_SITE"
  punch="$PARENT_SITE/.nightshift/runs/export-csv/punch-list.md"
  awk 'BEGIN{g=0} /^## Gates/{print; print ""; print "- `grep -q '\''custom edit'\'' app.txt`"; print ""; g=1; next} g && /^## Items/{g=0} g{next} {print}' "$punch" >"$punch.tmp"
  mv "$punch.tmp" "$punch"
  printf '%s\n' '- [ ] **2. Leave the tree alone.** <!-- id: cd34 -->' '  - Verify: true' >>"$punch"
  FAKE_CUSTOM_LOG="$BATS_TEST_TMPDIR/custom-edit.log"
  : >"$FAKE_CUSTOM_LOG"
  export FAKE_CUSTOM_LOG
  install_fake "ns-custom-fake" '#!/bin/sh
printf "%s\n" "$1" >>"$FAKE_CUSTOM_LOG"
printf "%s\n" "$2" >>"$FAKE_CUSTOM_LOG"
printf "custom edit\n" >>"$2/app.txt"
printf "%s\n" "{\"usage\":{\"inputTokens\":11,\"outputTokens\":7}}"
'
  install_fake "ns-custom-quiet" '#!/bin/sh
printf "%s\n" "{\"usage\":{\"inputTokens\":4,\"outputTokens\":1}}"
'
  put_custom "$PARENT_SITE/.nightshift/rules.json" '{"edit":{"command":"ns-custom-fake {prompt} {workdir}","usage":{"format":"json-line","inputTokens":"usage.inputTokens","outputTokens":"usage.outputTokens"}},"quiet":{"command":"ns-custom-quiet {prompt} {workdir}"}}'
  run start_helper "$PARENT_SITE" --item ab12 --worker edit
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  result="$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-ab12/run/worker-result"
  wait_ended "$result" || { printf '%s\n' "$(cat "$result" 2>/dev/null)"; return 1; }
  grep -q 'ab12' "$FAKE_CUSTOM_LOG"
  workdir="$(sed -n '2p' "$FAKE_CUSTOM_LOG")"
  [ -d "$workdir" ]
  grep -q '^started=' "$result"
  grep -q '^exit=0$' "$result"
  grep -q '^ended=' "$result"
  [ -f "$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-ab12/run/.ended" ]
  [ ! -f "$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-ab12/run/.shift-armed" ]
  segments="$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-ab12/run/usage/segments.tsv"
  grep -q 'input=11' "$segments"
  grep -q 'output=7' "$segments"
  run bash -c '. "$1"; NIGHTSHIFT_RUN=export-csv-helper-ab12 ns_custom_worker_verdict "$2"' _ "$LIB" "$PARENT_SITE"
  [ "$output" = "edits" ]
  git -C "$workdir" add app.txt
  git -C "$workdir" -c user.name=tester -c user.email=tester@example.com commit -q -m "feat: custom edit"
  parent_wt="$(bash -c '. "$1"; NIGHTSHIFT_RUN=export-csv ns_shift_worktree_field "$2" path' _ "$LIB" "$PARENT_SITE")"
  branch="$(bash -c '. "$1"; NIGHTSHIFT_RUN=export-csv-helper-ab12 ns_shift_worktree_field "$2" branch' _ "$LIB" "$PARENT_SITE")"
  git -C "$parent_wt" merge --no-edit "$branch"
  gate="$(awk '/^## Gates/{g=1; next} /^## /{g=0} g && /`/{s=$0; while (match(s, /`[^`]+`/)) { cmd=substr(s, RSTART+1, RLENGTH-2); if (cmd ~ /[[:space:]]/) print cmd; s=substr(s, RSTART+RLENGTH) }}' "$punch")"
  [ "$gate" = "grep -q 'custom edit' app.txt" ]
  (cd "$parent_wt" && bash -c "$gate")
  run start_helper "$PARENT_SITE" --item cd34 --worker quiet
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  quiet_result="$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-cd34/run/worker-result"
  wait_ended "$quiet_result" || { printf '%s\n' "$(cat "$quiet_result" 2>/dev/null)"; return 1; }
  [ ! -f "$PARENT_SITE/.nightshift/runs/export-csv/helpers/helper-cd34/run/usage/segments.tsv" ]
  run bash -c '. "$1"; NIGHTSHIFT_RUN=export-csv-helper-cd34 ns_custom_worker_verdict "$2"' _ "$LIB" "$PARENT_SITE"
  [ "$output" = "unusable" ]
}

@test "a command passed as a worker name is refused and never run" {
  PARENT_SITE="$(runs_site "custom refuse")"
  arm_parent "$PARENT_SITE"
  marker="$BATS_TEST_TMPDIR/marker-flag"
  run start_helper "$PARENT_SITE" --item ab12 --worker "touch $marker"
  [ "$status" -eq 2 ]
  [ ! -e "$marker" ]
  [[ "$output" == *"needs the name"* ]] || false
}

@test "start-run will not launch a custom worker as the coordinator" {
  p="$(runs_site "custom coordinator")"
  FAKE_CUSTOM_LOG="$BATS_TEST_TMPDIR/custom-host.log"
  : >"$FAKE_CUSTOM_LOG"
  export FAKE_CUSTOM_LOG
  install_fake "ns-custom-fake" '#!/bin/sh
printf "%s\n" "$*" >>"$FAKE_CUSTOM_LOG"
'
  run bash -c 'cd "$1" && env -u NIGHTSHIFT_RUN CLAUDE_PROJECT_DIR="$1" bash "$2" --project "$1" --plan "Export CSV" --host ns-custom-fake' _ "$p" "$START_RUN"
  [ "$status" -eq 2 ]
  [ ! -s "$FAKE_CUSTOM_LOG" ]
  run lib ns_host_known ns-custom-fake
  [ "$status" -ne 0 ]
}
