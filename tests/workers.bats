#!/usr/bin/env bats
# Who does the work: the project defaults in rules.json, and the Worker, Review and Fallback
# lines on one item. A shift reads the lines; the defaults are what the resolved policy shows.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
RUNTIME="$PLUGIN/runtime"
WORKERS="$RUNTIME/workers.sh"
POLICY="$RUNTIME/shift-policy.sh"
PUNCH="$RUNTIME/punch-list.sh"

site() {
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/staging/plans" "$p/.nightshift/staging/records" "$p/.nightshift/run" "$p/.nightshift/runs/live"
  printf '%s' "$p"
}

plan_file() {
  cat >"$1/.nightshift/staging/plans/alpha.md" <<'EOF'
# Punch List — Alpha

## Contract

Keep the contract.

## Items

- [ ] **1. Keep this.** <!-- id: aa11 -->
  - Verify: stays

- [ ] **2. Move this.** <!-- id: bb22 -->
  - Worker: claude
  - Verify: the flag writes the plan

## Notes

Leave this note.
EOF
}

punch_file() {
  mkdir -p "$1/.nightshift/runs/live"
  cat >"$1/.nightshift/runs/live/punch-list.md" <<'EOF'
# Punch List — Live

## Items

- [ ] **1. Work this.** <!-- id: cc33 -->
  - Verify: a shift reads the line
EOF
}

@test "the defaults print, a role keeps the fields it does not set, and the policy shows the host" {
  p="$(site workers-role)"
  run bash "$WORKERS" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'role helper host  model  effort '
  printf '%s\n' "$output" | grep -qxF 'role coordinator host  model  effort '
  run bash "$WORKERS" --project "$p" --role helper --host cursor --model grok-4.7 --effort xhigh
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok role helper host cursor model grok-4.7 effort xhigh'
  run bash "$WORKERS" --project "$p" --role helper --host codex
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok role helper host codex model grok-4.7 effort xhigh'
  jq -e '.workers.helper.fallback == [] and .workers.coordinator.waitMinutes == 20 and .workers.helper.model == "grok-4.7"' \
    "$p/.nightshift/rules.json" >/dev/null
  run bash "$POLICY" --project "$p" resolve --table
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'workers.helper.host=codex (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.model=grok-4.7 (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'workers.helper.effort=xhigh (rules, permanent)'
}

@test "an empty model clears it, an effort without a model is refused, and an armed shift blocks the default" {
  p="$(site workers-refuse)"
  run bash "$WORKERS" --project "$p" --role reviewer --model opus --effort high
  [ "$status" -eq 0 ]
  run bash "$WORKERS" --project "$p" --role reviewer --model ''
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'an effort needs a model'
  jq -e '.workers.reviewer.model == "opus"' "$p/.nightshift/rules.json" >/dev/null
  run bash "$WORKERS" --project "$p" --role reviewer --effort '' --model ''
  [ "$status" -eq 0 ]
  jq -e '.workers.reviewer.model == "" and .workers.reviewer.effort == ""' "$p/.nightshift/rules.json" >/dev/null
  run bash "$WORKERS" --project "$p" --role helper --host no-such-host
  [ "$status" -eq 2 ]
  mkdir -p "$p/.nightshift/runs/live/run"
  : >"$p/.nightshift/runs/live/run/.shift-armed"
  run bash "$WORKERS" --project "$p" --role helper --host cursor
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'a shift is on'
  jq -e '.workers.helper.host == ""' "$p/.nightshift/rules.json" >/dev/null
}

@test "an item's worker, review and fallback are what the punch list then shows" {
  p="$(site workers-item)"
  plan_file "$p"
  punch_file "$p"
  run bash "$WORKERS" --project "$p" --plan Alpha --item bb22
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'worker claude'
  printf '%s\n' "$output" | grep -qxF 'review '
  printf '%s\n' "$output" | grep -qxF 'fallback '
  run bash "$WORKERS" --project "$p" --plan 'Alpha' --item aa11 \
    --worker 'cursor model grok-4.7 effort xhigh' --review none \
    --fallback 'cursor model gpt-5.6-sol-xhigh then claude'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'worker cursor model grok-4.7 effort xhigh'
  printf '%s\n' "$output" | grep -qxF 'review none'
  printf '%s\n' "$output" | grep -qxF 'fallback cursor model gpt-5.6-sol-xhigh; claude'
  grep -qxF '  - Worker: cursor model grok-4.7 effort xhigh' "$p/.nightshift/staging/plans/alpha.md"
  grep -qxF '  - Review: none' "$p/.nightshift/staging/plans/alpha.md"
  grep -qxF '  - Fallback: cursor model gpt-5.6-sol-xhigh; claude' "$p/.nightshift/staging/plans/alpha.md"
  grep -qxF '  - Verify: stays' "$p/.nightshift/staging/plans/alpha.md"
  grep -qxF '  - Worker: claude' "$p/.nightshift/staging/plans/alpha.md"
  grep -qF 'Leave this note.' "$p/.nightshift/staging/plans/alpha.md"
  run bash "$WORKERS" --project "$p" --run live --item cc33 --worker cursor --review none
  [ "$status" -eq 0 ]
  run env NIGHTSHIFT_RUN=live bash "$PUNCH" --project "$p" item cc33
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF '  - Worker: cursor'
  printf '%s\n' "$output" | grep -qxF '  - Review: none'
  run bash "$WORKERS" --project "$p" --plan Alpha --item aa11 --worker '' --review '' --fallback ''
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'worker '
  grep -qxF '  - Worker: claude' "$p/.nightshift/staging/plans/alpha.md"
  awk '
    /<!-- id: aa11 -->/ { on = 1; next }
    /<!-- id: bb22 -->/ { on = 0 }
    on && /^- |^  - Worker:/ { if ($0 ~ /Worker:/) bad = 1 }
    END { exit bad ? 1 : 0 }
  ' "$p/.nightshift/staging/plans/alpha.md"
}

@test "a missing item and a ticked item are told apart from a bad flag" {
  p="$(site workers-miss)"
  plan_file "$p"
  run bash "$WORKERS" --project "$p" --plan Alpha --item zzzz --worker cursor
  [ "$status" -eq 2 ]
  run bash "$WORKERS" --project "$p" --role helper
  [ "$status" -eq 1 ]
  run bash "$WORKERS" --project "$p" --plan Alpha --item aa11 --worker 'effort high'
  [ "$status" -eq 2 ]
}

@test "bash and PowerShell write the same rules and the same item" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh not installed'
  fi
  a="$(site workers-bash)"
  b="$(site workers-ps)"
  plan_file "$a"
  plan_file "$b"
  python3 - "$a/.nightshift/rules.json" "$b/.nightshift/rules.json" <<'PY'
import json, pathlib, sys
for name in sys.argv[1:]:
    path = pathlib.Path(name)
    doc = json.loads(path.read_text())
    doc["workers"]["helper"]["fallback"] = [{"effort": "", "host": "claude", "model": "opus"}]
    path.write_text(json.dumps(doc, indent=2) + "\n")
PY
  bash "$WORKERS" --project "$a" --role helper --host cursor --model grok-4.7 --effort xhigh
  pwsh -NoProfile -NonInteractive -File "$RUNTIME/windows/workers.ps1" -Project "$b" -Role helper -HostName cursor -Model grok-4.7 -Effort xhigh
  cmp "$a/.nightshift/rules.json" "$b/.nightshift/rules.json"
  bash "$WORKERS" --project "$a" --plan Alpha --item aa11 --worker 'cursor model grok-4.7 effort xhigh' --review none --fallback 'claude; cursor model gpt'
  pwsh -NoProfile -NonInteractive -File "$RUNTIME/windows/workers.ps1" -Project "$b" -Plan Alpha -Item aa11 -Worker 'cursor model grok-4.7 effort xhigh' -Review none -Fallback 'claude; cursor model gpt'
  cmp "$a/.nightshift/staging/plans/alpha.md" "$b/.nightshift/staging/plans/alpha.md"
}
