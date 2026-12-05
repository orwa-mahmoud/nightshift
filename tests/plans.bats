#!/usr/bin/env bats
# Plans: each one a complete punch list in its own file, waiting its turn. The plan room creates and
# lists them, Start counts them, and Status and Doctor report them, the same on both runtimes.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
RUNTIME="$PLUGIN/runtime"

# site <name> — a current-layout workspace, unarmed, with a punch list that has a contract, gates
# and no open item.
site() {
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '2\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/staging" "$p/.nightshift/run"
  printf '# Punch List\n\n## Contract\n\nWork each item to done.\n\n## Gates\n\n- `make test`\n\n## Items\n\n' \
    >"$p/.nightshift/punch-list.md"
  printf '%s' "$p"
}

plans_dir() { printf '%s/.nightshift/staging/plans' "$1"; }

@test "a new plan starts from the shipped contract and empty gates under its own title, with no items" {
  p="$(site plans-new)"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --name "Session export"
  [ "$status" -eq 0 ]
  [ "$output" = 'wrote .nightshift/staging/plans/session-export.md' ]
  f="$(plans_dir "$p")/session-export.md"
  [ "$(sed -n 1p "$f")" = '# Punch List — Session export' ]
  grep -qxF '## Never idle, never ask, never wait' "$f"
  grep -qxF '_None configured._' "$f"
  grep -qF "$(cd -P "$p" && pwd)/.nightshift/STOP" "$f"
  ! grep -q '\$NS' "$f" || false
  ! grep -qxF 'Work each item to done.' "$f" || false
  ! grep -qxF -- '- `make test`' "$f" || false
  [ "$(tail -n 2 "$f" | head -n 1)" = '## Items' ]
  ! grep -q '^- \[' "$f" || false
}

@test "a plan that already has the name is kept exactly as it is" {
  p="$(site plans-keep)"
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Dark mode" >/dev/null
  f="$(plans_dir "$p")/dark-mode.md"
  printf -- '- [ ] **1. Theme tokens.**\n' >>"$f"
  before="$(cksum <"$f")"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --name "dark mode"
  [ "$status" -eq 0 ]
  [ "$output" = 'kept .nightshift/staging/plans/dark-mode.md' ]
  [ "$(cksum <"$f")" = "$before" ]
}

@test "a new plan inherits nothing from the last shift's punch list" {
  p="$(site plans-notes)"
  printf '# Punch List — Old\n\n## Contract\n\nWork on the branch shift/old-campaign.\nItem 9 pushes it and opens the pull request.\n\n## Gates\n\n- `make sonar`\n\n## Plan\n\nWhy: the old reason.\n\n## Items\n\n- [x] **1. done.**\n' \
    >"$p/.nightshift/punch-list.md"
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Next" >/dev/null
  f="$(plans_dir "$p")/next.md"
  ! grep -qF 'shift/old-campaign' "$f" || false
  ! grep -qF 'opens the pull request' "$f" || false
  ! grep -qF 'make sonar' "$f" || false
  ! grep -qF 'the old reason' "$f" || false
  ! grep -qxF '## Plan' "$f" || false
}

@test "a workspace on the older layout keeps plans in its drafting table and is told how to move" {
  p="$(new_project plans-legacy)"
  rm -f "$p/.nightshift/.shift-armed"
  printf '## Items\n' >"$p/.nightshift/punch-list.md"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --name "Anything"
  [ "$status" -eq 2 ]
  [[ "$output" == *'ns migrate-state moves it to the layout with plan files'* ]] || false
  [ ! -e "$p/.nightshift/staging/plans" ]
}

@test "a name with no letters or digits is refused, and nothing is written" {
  p="$(site plans-empty-name)"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --name "---"
  [ "$status" -eq 1 ]
  [ ! -e "$(plans_dir "$p")" ]
}

@test "entering the plan room lists every plan with its open items, or says there are none" {
  p="$(site plans-enter)"
  run bash "$RUNTIME/plan-enter.sh" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'plan file: none'
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Session export" >/dev/null
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Dark mode" >/dev/null
  printf -- '- [ ] **1. Stream it.**\n- [ ] **2. CLI flag.**\n' >>"$(plans_dir "$p")/session-export.md"
  bash "$RUNTIME/plan-exit.sh" --project "$p" >/dev/null 2>&1 || :
  run bash "$RUNTIME/plan-enter.sh" --project "$p"
  printf '%s\n' "$output" | grep -qxF 'plan file: dark-mode · Dark mode · 0 open'
  printf '%s\n' "$output" | grep -qxF 'plan file: session-export · Session export · 2 open'
}

@test "Start counts the waiting plans and offers them when the punch list is empty" {
  p="$(site plans-start)"
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Session export" >/dev/null
  run bash "$RUNTIME/start-preflight.sh" --project "$p"
  printf '%s\n' "$output" | grep -qF 'ok staged orders=0 drafts=0 plans=1'
  printf '%s\n' "$output" | grep -qF 'warn punch-list empty - offer the staged orders, drafts and plans'
}

@test "Status and Doctor report the waiting plans" {
  p="$(site plans-report)"
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Session export" >/dev/null
  run bash "$RUNTIME/status.sh" --project "$p"
  printf '%s\n' "$output" | grep -qF 'drafts=0 orders=0 plans=1'
  run bash "$RUNTIME/doctor.sh" --project "$p"
  printf '%s\n' "$output" | grep -qF 'plans waiting=1'
  printf '%s\n' "$output" | grep -qF 'start to choose one of the waiting plans'
}

@test "native Windows writes the same plan file and lists plans the same way" {
  command -v pwsh >/dev/null || skip 'pwsh is not installed'
  p="$(site plans-parity)"
  bash "$RUNTIME/plan-new.sh" --project "$p" --name "Session export" >/dev/null
  run pwsh -NoProfile -File "$RUNTIME/windows/plan-new.ps1" -Project "$p" -Name "Retry budget"
  [ "$status" -eq 0 ]
  [ "$output" = 'wrote .nightshift/staging/plans/retry-budget.md' ]
  # The two resolvers spell a symlinked temp dir differently (the POSIX one canonicalises), so the
  # workspace prefix is normalised out before comparing, as the scaffold parity case does.
  real="$(cd -P "$p" && pwd)"
  diff <(sed "1d;s|$real|WS|g" "$(plans_dir "$p")/session-export.md") \
    <(sed "1d;s|$real|WS|g;s|$p|WS|g" "$(plans_dir "$p")/retry-budget.md")
  [ "$(sed -n 1p "$(plans_dir "$p")/retry-budget.md")" = '# Punch List — Retry budget' ]
  bash_list="$(bash "$RUNTIME/plan-enter.sh" --project "$p" | grep '^plan file:')"
  bash "$RUNTIME/plan-exit.sh" --project "$p" >/dev/null 2>&1 || :
  ps_list="$(pwsh -NoProfile -File "$RUNTIME/windows/plan-enter.ps1" -Project "$p" | grep '^plan file:')"
  [ "$bash_list" = "$ps_list" ]
}

# paused_list <project> <run> — a version-3 run whose punch list has a contract, gates, one ticked
# item, one stopped item and one open item. The run is not armed. Echoes nothing.
paused_list() {
  local p="$1" r="$2"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/runs/$r/run"
  cat >"$p/.nightshift/runs/$r/punch-list.md" <<'EOF'
# Punch List - Retry the export

## Contract

Work on the branch shift/retry.

## Gates

- `make test`

## Items

- [x] **1. Done.**
  - Verify: shipped

- [-] **2. Stopped.**
  - Stopped: hard budget

- [ ] **3. Still open.**
  - Verify: the flag writes the plan
  - Commit: `feat: x`

## Notes

Leave this.
EOF
}

@test "a paused run's open items become a plan with its contract and gates" {
  p="$(new_project plan-from-run)"
  paused_list "$p" retry
  list="$p/.nightshift/runs/retry/punch-list.md"
  before="$(cksum <"$list")"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry
  [ "$status" -eq 0 ]
  [ "$output" = 'wrote .nightshift/staging/plans/retry-the-export.md' ]
  ! grep -q 'Still open' "$list" || false
  grep -q '1. Done' "$list"
  grep -q '2. Stopped' "$list"
  grep -q 'Verify: shipped' "$list"
  ! grep -q 'the flag writes the plan' "$list" || false
  after="$(cksum <"$list")"
  [ "$after" != "$before" ]
  f="$(plans_dir "$p")/retry-the-export.md"
  cat >"$p/expected.md" <<'EOF'
# Punch List - Retry the export

## Contract

Work on the branch shift/retry.

## Gates

- `make test`

## Items

- [ ] **3. Still open.**
  - Verify: the flag writes the plan
  - Commit: `feat: x`

## Notes

Leave this.
EOF
  diff -u "$p/expected.md" "$f"
  # A second call keeps the plan, so a later yes does not rewrite it.
  printf 'changed\n' >>"$f"
  kept="$(cksum <"$f")"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry
  [ "$status" -eq 0 ]
  [ "$output" = 'kept .nightshift/staging/plans/retry-the-export.md' ]
  [ "$(cksum <"$f")" = "$kept" ]
  [ "$(cksum <"$list")" = "$after" ]
}

@test "an armed run is refused and nothing is written" {
  p="$(new_project plan-from-armed)"
  paused_list "$p" retry
  list="$p/.nightshift/runs/retry/punch-list.md"
  before="$(cksum <"$list")"
  : >"$p/.nightshift/runs/retry/run/.shift-armed"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry
  [ "$status" -eq 2 ]
  [[ "$output" == *'retry is armed'* ]] || false
  [ ! -e "$(plans_dir "$p")" ]
  [ "$(cksum <"$list")" = "$before" ]
  # Ended, the same marker is not a running shift: the plan is written.
  printf 'shiftId=abc\n' >"$p/.nightshift/runs/retry/run/.ended"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry
  [ "$status" -eq 0 ]
  [ "$output" = 'wrote .nightshift/staging/plans/retry-the-export.md' ]
  ! grep -q '^- \[[xX-]\]' "$(plans_dir "$p")/retry-the-export.md" || false
  ! grep -q 'Still open' "$list" || false
  grep -q '1. Done' "$list"
  grep -q '2. Stopped' "$list"
}

@test "a missing run, a layout without runs, and both flags are refused" {
  p="$(new_project plan-from-missing)"
  paused_list "$p" retry
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run missing
  [ "$status" -eq 2 ]
  [[ "$output" == *'no run named missing'* ]] || false
  [ ! -e "$(plans_dir "$p")" ]
  run bash "$RUNTIME/plan-new.sh" --project "$p" --name "Retry the export" --from-run retry
  [ "$status" -eq 1 ]
  [[ "$output" == *'pass --name or --from-run, not both'* ]] || false
  q="$(site plan-from-flat)"
  run bash "$RUNTIME/plan-new.sh" --project "$q" --from-run retry
  [ "$status" -eq 2 ]
  [[ "$output" == *'keeps named runs'* ]] || false
  [ ! -e "$(plans_dir "$q")" ]
}

@test "a helper run is not staged from its parent's punch list" {
  p="$(new_project plan-from-helper)"
  paused_list "$p" retry
  mkdir -p "$p/.nightshift/runs/retry-helper-q3re/run"
  printf 'parent=retry\nitem=q3re\n' >"$p/.nightshift/runs/retry-helper-q3re/run/helper"
  run bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry-helper-q3re
  [ "$status" -eq 2 ]
  [[ "$output" == *'has no punch list'* ]] || false
  [ ! -e "$(plans_dir "$p")" ]
  ! grep -q 'Still open' "$p/.nightshift/staging/plans/"*.md 2>/dev/null || false
}

@test "native Windows stages the same open items from a paused run" {
  command -v pwsh >/dev/null || skip 'pwsh is not installed'
  p="$(new_project plan-from-parity)"
  paused_list "$p" retry
  list="$p/.nightshift/runs/retry/punch-list.md"
  cp "$list" "$p/list-before.md"
  bash "$RUNTIME/plan-new.sh" --project "$p" --from-run retry >/dev/null
  cp "$(plans_dir "$p")/retry-the-export.md" "$p/bash-plan.md"
  cp "$list" "$p/bash-list.md"
  rm "$(plans_dir "$p")/retry-the-export.md"
  cp "$p/list-before.md" "$list"
  run pwsh -NoProfile -File "$RUNTIME/windows/plan-new.ps1" -Project "$p" -FromRun retry
  [ "$status" -eq 0 ]
  [ "$output" = 'wrote .nightshift/staging/plans/retry-the-export.md' ]
  diff -u "$p/bash-plan.md" "$(plans_dir "$p")/retry-the-export.md"
  diff -u "$p/bash-list.md" "$list"
  : >"$p/.nightshift/runs/other/run/.shift-armed" 2>/dev/null || mkdir -p "$p/.nightshift/runs/other/run"
  cp "$p/.nightshift/runs/retry/punch-list.md" "$p/.nightshift/runs/other/punch-list.md"
  : >"$p/.nightshift/runs/other/run/.shift-armed"
  run pwsh -NoProfile -File "$RUNTIME/windows/plan-new.ps1" -Project "$p" -FromRun other
  [ "$status" -eq 2 ]
  [[ "$output" == *'other is armed'* ]] || false
  [ ! -e "$(plans_dir "$p")/other.md" ]
}

@test "Archive and the plan room offer a paused run's open items once" {
  archive="$PLUGIN/skills/archive/SKILL.md"
  plan="$PLUGIN/skills/plan/SKILL.md"
  flat() { tr '\n' ' ' <"$1" | tr -s ' '; }
  for f in "$archive" "$plan"; do
    flat "$f" | grep -qF 'offer this once'
    flat "$f" | grep -qF 'An armed run is never offered'
    flat "$f" | grep -qF 'plan-new --from-run'
    flat "$f" | grep -qF 'On a no, do not run'
    flat "$f" | grep -qF 'Filing goes on as usual'
  done
  flat "$archive" | grep -qF 'carries the open records and then files the rest'
  flat "$plan" | grep -qF 'file the rest as usual'
  flat "$archive" | grep -qF 'carries them forward on its own'
  flat "$plan" | grep -qF 'the review continues'
}

@test "the plan room opens on a site that keeps runs with no run chosen, on both runtimes" {
  w="$(runs_site plans-runs)"
  run env -u NIGHTSHIFT_RUN bash "$RUNTIME/plan-enter.sh" --project "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q '^plan room open: '
  bash "$RUNTIME/plan-exit.sh" --project "$w" >/dev/null 2>&1 || :
  command -v pwsh >/dev/null || skip 'pwsh is not installed'
  run env -u NIGHTSHIFT_RUN pwsh -NoProfile -File "$RUNTIME/windows/plan-enter.ps1" -Project "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q '^plan room open: '
}
