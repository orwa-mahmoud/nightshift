#!/usr/bin/env bats
# Role defaults: workers.coordinator, workers.helper and workers.reviewer record a host, a model,
# an effort and an ordered fallback. start-helper fills a model or effort the command omitted
# from the role it is starting. An explicit flag wins, and a member file wins over the team file.
# The fallback list is stored and shown; nothing here walks it.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
RUNTIME="$PLUGIN/runtime"
START_HELPER="$RUNTIME/start-helper.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }

start_run() { # <workspace> <plan> [extra args]
  local w="$1" plan="$2"
  shift 2
  (cd "$w" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$w" \
    bash "$RUNTIME/start-run.sh" --project "$w" --plan "$plan" --host claude "$@")
}

start_helper() { # <workspace> [extra args]
  local w="$1"
  shift
  (cd "$w" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$w" \
    bash "$START_HELPER" --project "$w" --host claude "$@")
}

# stop_run_processes <workspace> <run> — the run's watchman and worker, ended after the test.
stop_run_processes() {
  local f pid rel base
  rel="$(lib ns_layout_run_dir "$1/.nightshift" "$2" 2>/dev/null)" || rel="runs/$2"
  base="$1/.nightshift/$rel"
  for f in "$base/run/.watchman" "$base/run/.shift-lease"; do
    [ -f "$f" ] || continue
    if [ "${f##*/}" = .watchman ]; then pid="$(sed -n 1p "$f")"; else pid="$(sed -n 5p "$f")"; fi
    case "$pid" in '' | *[!0-9]*) ;; *) pkill -P "$pid" 2>/dev/null || :; kill "$pid" 2>/dev/null || : ;; esac
  done
}

teardown() {
  [ -n "${PARENT_SITE:-}" ] || return 0
  stop_run_processes "$PARENT_SITE" export-csv
  stop_run_processes "$PARENT_SITE" export-csv-helper-ab12
  stop_run_processes "$PARENT_SITE" export-csv-helper-cd34
  stop_run_processes "$PARENT_SITE" export-csv-helper-ef56
  stop_run_processes "$PARENT_SITE" export-csv-review-ab12
}

table() { # <workspace>
  NIGHTSHIFT_RUN="${2:-}" bash -c '. "$1"; ns_policy_resolve_table "$2"' _ "$LIB" "$1"
}

# arm_parent <name> — Export CSV on shift, its one item renamed ab12. Echoes the workspace.
arm_parent() {
  local w="$1"
  start_run "$w" "Export CSV" >/dev/null || return 1
  sed -i.bak 's/<!-- id: [a-z0-9]* -->/<!-- id: ab12 -->/' "$w/.nightshift/runs/export-csv/punch-list.md"
  : >"$w/.nightshift/runs/export-csv/run/.shift-armed"
}

watch_agent() {
  local bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  : >"$FAKE_AGENT_CALLS"
  cat >"$bin/watch-agent" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$FAKE_AGENT_CALLS"
sleep 30
STUB
  chmod +x "$bin/watch-agent"
  export FAKE_AGENT_CALLS NIGHTSHIFT_WATCH_AGENT="$bin/watch-agent"
}

wait_calls() { # <count>
  local n="$1" i
  for i in $(seq 1 50); do
    [ "$(wc -l <"$FAKE_AGENT_CALLS" | tr -d ' ')" -ge "$n" ] && return 0
    sleep 0.1
  done
  echo "agent calls so far:"
  cat "$FAKE_AGENT_CALLS"
  return 1
}

fill_helper() { # <rules-file>
  jq '.workers.helper.model = "sonnet"
    | .workers.helper.effort = "low"
    | .workers.helper.fallback = [{"model":"gpt-5","host":"codex","effort":"medium"}]
    | .workers.reviewer.model = "rev-model"
    | .workers.reviewer.effort = "xhigh"' "$1" >"$1.tmp"
  mv "$1.tmp" "$1"
}

@test "an empty workers block is the shipped default and shows where it came from" {
  p="$(new_project workers-empty)"
  run table "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model= (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.effort= (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.fallback=[] (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.coordinator.host= (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.reviewer.model= (rules, permanent)'
  jq 'del(.workers)' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.json.tmp"
  mv "$p/.nightshift/rules.json.tmp" "$p/.nightshift/rules.json"
  run table "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model= (built-in, -)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.fallback=[] (built-in, -)'
}

@test "a fallback list of choice objects is kept in order and a bad entry is refused" {
  p="$(new_project workers-fallback)"
  fill_helper "$p/.nightshift/rules.json"
  run table "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model=sonnet (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.effort=low (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.fallback=[{"effort":"medium","host":"codex","model":"gpt-5"}] (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.reviewer.model=rev-model (rules, permanent)'
  run lib ns_rules_check "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' '{ "workers": { "helper": { "fallback": ["codex"] } } }' >"$p/.nightshift/rules.json"
  run lib ns_rules_check "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "unknown type" ]
  printf '%s\n' '{ "workers": { "helper": { "fallback": [{ "host": { "name": "codex" } }] } } }' >"$p/.nightshift/rules.json"
  run lib ns_rules_check "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "unexpected nesting" ]
}

@test "an empty block launches with no model and no effort" {
  PARENT_SITE="$(runs_site "workers empty launch")"
  arm_parent "$PARENT_SITE"
  watch_agent
  run start_helper "$PARENT_SITE" --item ab12
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  wait_calls 1
  [[ "$(cat "$FAKE_AGENT_CALLS")" != *"--model"* ]] || false
  [[ "$(cat "$FAKE_AGENT_CALLS")" != *"--effort"* ]] || false
  run table "$PARENT_SITE" export-csv
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model= (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.fallback=[] (one-shift, shift)'
}

@test "a filled block reaches the host command line, and an explicit flag replaces only itself" {
  PARENT_SITE="$(runs_site "workers filled launch")"
  fill_helper "$PARENT_SITE/.nightshift/rules.json"
  arm_parent "$PARENT_SITE"
  printf '\n- [ ] **2. Second.** <!-- id: cd34 -->\n  - Verify: true\n  - Commit: `feat: y`\n' \
    >>"$PARENT_SITE/.nightshift/runs/export-csv/punch-list.md"
  printf '\n- [ ] **3. Third.** <!-- id: ef56 -->\n  - Verify: true\n  - Commit: `feat: z`\n' \
    >>"$PARENT_SITE/.nightshift/runs/export-csv/punch-list.md"
  watch_agent
  run table "$PARENT_SITE" export-csv
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model=sonnet (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.fallback=[{"effort":"medium","host":"codex","model":"gpt-5"}] (one-shift, shift)'
  run start_helper "$PARENT_SITE" --item ab12
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  run start_helper "$PARENT_SITE" --item cd34 --effort max
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  run start_helper "$PARENT_SITE" --item ef56 -- --model other
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  wait_calls 3
  [[ "$(sed -n 1p "$FAKE_AGENT_CALLS")" == *"--model sonnet --effort low"* ]] || false
  [[ "$(sed -n 2p "$FAKE_AGENT_CALLS")" == *"--model sonnet --effort max"* ]] || false
  [[ "$(sed -n 3p "$FAKE_AGENT_CALLS")" == *"--model other"* ]] || false
  [[ "$(sed -n 3p "$FAKE_AGENT_CALLS")" == *"--effort low"* ]] || false
  [[ "$(sed -n 3p "$FAKE_AGENT_CALLS")" != *sonnet* ]] || false
}

@test "a member file overrides the team, and an explicit flag beats both" {
  PARENT_SITE="$(runs_site "workers member")"
  fill_helper "$PARENT_SITE/.nightshift/rules.json"
  mkdir -p "$PARENT_SITE/.nightshift/settings"
  printf '%s\n' '{ "workers": { "helper": { "model": "opus", "effort": "high" } } }' \
    >"$PARENT_SITE/.nightshift/settings/alice.json"
  start_run "$PARENT_SITE" "Export CSV" --settings alice >/dev/null
  sed -i.bak 's/<!-- id: [a-z0-9]* -->/<!-- id: ab12 -->/' "$PARENT_SITE/.nightshift/runs/export-csv/punch-list.md"
  printf '\n- [ ] **2. Second.** <!-- id: cd34 -->\n  - Verify: true\n  - Commit: `feat: y`\n' \
    >>"$PARENT_SITE/.nightshift/runs/export-csv/punch-list.md"
  : >"$PARENT_SITE/.nightshift/runs/export-csv/run/.shift-armed"
  watch_agent
  run table "$PARENT_SITE" export-csv
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model=opus (one-shift, shift)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.effort=high (one-shift, shift)'
  run start_helper "$PARENT_SITE" --item ab12
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  run start_helper "$PARENT_SITE" --item cd34 --model haiku --effort max
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  wait_calls 2
  [[ "$(sed -n 1p "$FAKE_AGENT_CALLS")" == *"--model opus --effort high"* ]] || false
  [[ "$(sed -n 2p "$FAKE_AGENT_CALLS")" == *"--model haiku --effort max"* ]] || false
  [[ "$(sed -n 2p "$FAKE_AGENT_CALLS")" != *opus* ]] || false
}

@test "a reviewer reads the reviewer role, not the helper role" {
  PARENT_SITE="$(runs_site "workers review")"
  fill_helper "$PARENT_SITE/.nightshift/rules.json"
  arm_parent "$PARENT_SITE"
  watch_agent
  run start_helper "$PARENT_SITE" --item ab12 --review
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  wait_calls 1
  [[ "$(cat "$FAKE_AGENT_CALLS")" == *"--model rev-model --effort xhigh"* ]] || false
  [[ "$(cat "$FAKE_AGENT_CALLS")" != *sonnet* ]] || false
}
