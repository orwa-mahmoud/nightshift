#!/usr/bin/env bats
# A receipt session names the host, the model and the effort it ran with. The effort comes from
# the launch record. A model id is not one: grok-4.7-xhigh with nothing recorded reads unavailable.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
CORE="$PLUGIN/hooks/shared/gate-core.sh"
MODULE="$PLUGIN/lib/Nightshift.psm1"
MORNING="$PLUGIN/runtime/morning-receipt.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
core() { bash -c '. "$1"; . "$2"; shift 2; "$@"' _ "$LIB" "$CORE" "$@"; }

dot="$(printf '\302\267')"

# Four hosts, each with the effort the launch recorded, and one cursor session whose model id
# looks like an effort and has none recorded.
LEDGER='- 1000 1600 600 1 1 ticked host=claude/sonnet effort=high
- 1600 2200 600 1 1 ticked host=codex/gpt-5.5 effort=medium
- 2200 2800 600 1 1 ticked host=cursor/grok-4.7-xhigh effort=xhigh
- 2800 3400 600 1 1 ticked host=antigravity/agy-1 effort=max
- 3400 4000 600 1 1 ticked host=cursor/grok-4.7-xhigh'

cell() { printf '%s %s %s %s %s' "$1" "$dot" "$2" "$dot" "$3"; }

@test "a fixture ledger shows host, model and effort, and a missing effort is unavailable" {
  out="$(lib ns_receipt_usage_section "$LEDGER")"
  printf '%s\n' "$out" | grep -qxF "| # | Shift | Host ${dot} model ${dot} effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |"
  printf '%s\n' "$out" | grep -qF "$(cell claude sonnet high)"
  printf '%s\n' "$out" | grep -qF "$(cell codex gpt-5.5 medium)"
  printf '%s\n' "$out" | grep -qF "$(cell cursor grok-4.7-xhigh xhigh)"
  printf '%s\n' "$out" | grep -qF "$(cell antigravity agy-1 max)"
  printf '%s\n' "$out" | grep -qF "$(cell cursor grok-4.7-xhigh unavailable)"
  printf '%s\n' "$out" | grep -qF "| 5 sessions | $(cell claude sonnet high), $(cell codex gpt-5.5 medium), $(cell cursor grok-4.7-xhigh xhigh), $(cell antigravity agy-1 max), $(cell cursor grok-4.7-xhigh unavailable) |"
  # One launch effort covers every host in that session. It is not invented per model.
  joined="$(lib ns_receipt_usage_section '- 1000 1600 600 1 1 ticked host=claude/sonnet+codex/gpt-5.5 effort=low')"
  printf '%s\n' "$joined" | grep -qF "$(cell claude sonnet low) + $(cell codex gpt-5.5 low)"
}

@test "PowerShell draws the same host, model and effort from the same ledger" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  posix="$(lib ns_receipt_usage_section "$LEDGER")"
  run env NS_MODULE="$MODULE" NS_DATA="$LEDGER" pwsh -NoProfile -NonInteractive -Command '
    Import-Module $env:NS_MODULE -Force -DisableNameChecking
    (Get-NSReceiptUsageSection ($env:NS_DATA -split "`n")) -join "`n"'
  [ "$status" -eq 0 ]
  [ "$output" = "$posix" ]
}

# ledger <file> — a receipt whose session rows live in the usage block, as an older receipt does.
ledger() {
  cat >"$1" <<'EOF'
<!-- usage -->
<!-- session-data
- 1000 1600 600 1 1 ticked host=claude/claude-opus-5-5 effort=high
- 1600 2200 600 1 1 ticked host=codex/gpt-5.5 effort=medium
- 2200 2800 600 1 1 ticked host=cursor/grok-4.7-xhigh effort=xhigh
- 2800 3400 600 1 1 ticked host=antigravity/agy-1 effort=max
- 3400 4000 600 1 1 ticked host=cursor/grok-4.7-xhigh
-->
<!-- /usage -->
EOF
}

@test "the morning page and the index name what each session ran" {
  p="$(new_project ran-page)"
  printf '## Items\n- [x] **1. Show it.** <!-- id: aa11 -->\n' >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/receipts"
  f="$(lib ns_receipt_path "$p" '1. Show it.')"
  ledger "$f"
  ran="$(lib ns_receipts_ran_line "$p")"
  [ "$ran" = "$(cell claude claude-opus-5-5 high), $(cell codex gpt-5.5 medium), $(cell cursor grok-4.7-xhigh xhigh), $(cell antigravity agy-1 max), $(cell cursor grok-4.7-xhigh unavailable)" ]
  run bash "$MORNING" --project "$p" --view owner
  [ "$status" -eq 0 ]
  [[ "$output" == *"- Host: $ran"* ]] || { printf '%s\n' "$output"; return 1; }
  TZ=UTC lib ns_receipts_write_index "$p"
  grep -qF "| 1. Show it. | ticked | main worker ${dot} Opus 5.5 + gpt-5.5 + grok-4.7-xhigh + agy-1 |" \
    "$p/.nightshift/receipts/README.md"

  helper="$BATS_TEST_TMPDIR/helper.md"
  cat >"$helper" <<'EOF'
<!-- usage -->
<!-- session-data
- 1000 1600 600 1 1 ticked host=codex/gpt-5.5 run=shift-helper-aa11
-->
<!-- /usage -->
EOF
  facts="$(lib ns_receipt_span_facts "$helper" shift)"
  [ "$(lib _ns_index_workers "$facts")" = "helper ${dot} codex ${dot} gpt-5.5" ]
  cat >"$helper" <<'EOF'
<!-- usage -->
<!-- session-data
- 1000 1600 600 1 1 ticked host=cursor/- run=shift-helper-aa11
-->
<!-- /usage -->
EOF
  facts="$(lib ns_receipt_span_facts "$helper" shift)"
  [ "$(lib _ns_index_workers "$facts")" = "helper ${dot} cursor" ]
}

@test "closing a session copies the launch effort and does not read one from the model id" {
  p="$(new_project effort-on-close)"
  printf '2\n' >"$p/.nightshift/state-version"
  printf '## Items\n- [ ] **1. Show it.**\n' >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/run"
  printf 'host=cursor\nmodel=grok-4.7-xhigh\neffort=high\n' >"$p/.nightshift/run/worker-result"
  [ "$(lib ns_session_launch_effort "$p/.nightshift")" = high ]
  lib ns_usage_mark "$p/.nightshift" open tick 1000 'input=0,output=0' 'cursor/grok-4.7-xhigh:input=0,output=0'
  lib ns_usage_mark "$p/.nightshift" '1. Show it.' tick 1600 'input=10,output=1' 'cursor/grok-4.7-xhigh:input=10,output=1'
  core ns_gate_session_row "$p/.nightshift" "$p" '1. Show it.' ticked
  r="$(lib ns_receipt_path "$p" '1. Show it.')"
  grep -qF 'host=cursor/grok-4.7-xhigh' "$r"
  grep -qF 'effort=high' "$r"
  grep -qF "$(cell cursor grok-4.7-xhigh high)" "$r"
  printf 'host=cursor\nmodel=grok-4.7-xhigh\n' >"$p/.nightshift/run/worker-result"
  [ -z "$(lib ns_session_launch_effort "$p/.nightshift")" ]
}

@test "the PowerShell half covers the same launch effort and runs in the Windows suite" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  run pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/windows/session-ran-logic.ps1"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
}
