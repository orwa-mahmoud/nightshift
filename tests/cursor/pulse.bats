load ../helpers

HOOKS="$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks"
RUN="$HOOKS/run.sh"

cursor_pulse() {
  local p="$1" sid="$2"
  hook_payload "$(jq -nc --arg p "$p" --arg sid "$sid" \
    '{hook_event_name:"postToolUse",conversation_id:$sid,session_id:$sid,cwd:$p,tool_name:"Read"}')" \
    env CURSOR_PROJECT_DIR="$p" bash "$RUN" cursor pulse
}

@test "cursor pulse helpers do not write" {
  p="$(new_project)"
  punch_open "$p"
  printf 'bound-id\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  cursor_pulse "$p" helper-id
  [ ! -f "$p/.nightshift/.shift-pulse" ]
  cursor_pulse "$p" bound-id
  grep -qE '^[0-9]+ bound-id$' "$p/.nightshift/.shift-pulse"
}

@test "cursor origin does not write the pulse once a worker exists" {
  p="$(new_project)"
  punch_open "$p"
  printf 'origin-ide\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  cursor_worker_ran "$p" live-cli-worker
  cursor_pulse "$p" origin-ide
  [ ! -f "$p/.nightshift/.shift-pulse" ]
  cursor_pulse "$p" live-cli-worker
  grep -qE '^[0-9]+ live-cli-worker$' "$p/.nightshift/.shift-pulse"
}

@test "cursor pulse overwrites rather than appending" {
  p="$(new_project)"
  punch_open "$p"
  printf 'bound-id\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  printf '1 bound-id\n2 leftover\n' >"$p/.nightshift/.shift-pulse"
  cursor_pulse "$p" bound-id
  [ "$(wc -l <"$p/.nightshift/.shift-pulse" | tr -d ' ')" -eq 1 ]
  grep -qE '^[0-9]+ bound-id$' "$p/.nightshift/.shift-pulse"
  if grep -q leftover "$p/.nightshift/.shift-pulse"; then
    return 1
  fi
}

@test "cursor stop pulse produces no stdout" {
  p="$(new_project)"
  punch_open "$p"
  printf 'bound-id\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  out="$(jq -nc --arg p "$p" \
    '{hook_event_name:"stop",conversation_id:"bound-id",session_id:"bound-id",cwd:$p,status:"completed"}' |
    env CURSOR_PROJECT_DIR="$p" bash "$RUN" cursor pulse)"
  printf '%s' "$out" | grep -qF 'additional_context'
  printf '%s' "$out" | grep -qF 'receipts: item'
}

@test "cursor origin keeps writing the pulse while the recorded worker never ran" {
  p="$(new_project)"
  punch_open "$p"
  printf 'origin-ide\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  printf 'never-ran-worker\n' >"$p/.nightshift/.shift-worker"
  cursor_pulse "$p" origin-ide
  grep -qE '^[0-9]+ origin-ide$' "$p/.nightshift/.shift-pulse"
}

@test "a pulse the host ignores returns at once and still updates the pulse" {
  p="$(new_project)"
  punch_open "$p"
  printf 'bound-id\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  rm -f "$p/.nightshift/.shift-pulse"
  start="$(perl -MTime::HiRes=time -e 'printf "%.6f", time')"
  hook_payload "$(jq -nc --arg p "$p" \
    '{hook_event_name:"afterAgentThought",conversation_id:"bound-id",session_id:"bound-id",cwd:$p}')" \
    env CURSOR_PROJECT_DIR="$p" bash "$RUN" cursor pulse
  end="$(perl -MTime::HiRes=time -e 'printf "%.6f", time')"
  # Well under the two-second stdin alarm, with room for a loaded runner.
  perl -e 'exit(($ARGV[1] - $ARGV[0]) < 1.0 ? 0 : 1)' "$start" "$end" || {
    perl -e 'printf "returned in %.3f seconds\n", $ARGV[1] - $ARGV[0]' "$start" "$end"
    return 1
  }
  pulse="$p/.nightshift/.shift-pulse"
  i=0
  while [ "$i" -lt 50 ]; do
    [ -f "$pulse" ] && break
    i=$((i + 1))
    sleep 0.1
  done
  [ -f "$pulse" ]
  grep -qE '^[0-9]+ bound-id$' "$pulse"
}

@test "a complete payload on an open stdin returns before the alarm and still updates the pulse" {
  p="$(new_project)"
  punch_open "$p"
  printf 'bound-id\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  rm -f "$p/.nightshift/.shift-pulse"
  payload="$(jq -nc --arg p "$p" \
    '{hook_event_name:"afterAgentThought",conversation_id:"bound-id",session_id:"bound-id",cwd:$p}')"
  start="$(perl -MTime::HiRes=time -e 'printf "%.6f", time')"
  # The payload is one JSON value, then the descriptor stays open. Waiting for EOF is the
  # two-second alarm; the hook has to return once the value is complete.
  run env CURSOR_PROJECT_DIR="$p" bash "$RUN" cursor pulse < <(printf '%s' "$payload"; sleep 30)
  end="$(perl -MTime::HiRes=time -e 'printf "%.6f", time')"
  perl -e 'exit(($ARGV[1] - $ARGV[0]) < 1.5 ? 0 : 1)' "$start" "$end" || {
    perl -e 'printf "returned in %.3f seconds\n", $ARGV[1] - $ARGV[0]' "$start" "$end"
    return 1
  }
  pulse="$p/.nightshift/.shift-pulse"
  i=0
  while [ "$i" -lt 50 ]; do
    [ -f "$pulse" ] && break
    i=$((i + 1))
    sleep 0.1
  done
  [ -f "$pulse" ]
  grep -qE '^[0-9]+ bound-id$' "$pulse"
}
