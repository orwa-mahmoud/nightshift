#!/usr/bin/env bats
# A box ticked while no hook ran is recorded at the moment the session transcript shows it ticked,
# with the totals spent up to then; a revival that ticked boxes with no hook running is reported;
# the receipts index keeps the shift's own day once its policy is filed. Each case runs on the POSIX
# runtime and, where pwsh is installed, on the native Windows one.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
PSM="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1"
PWSH_BIN="$(command -v pwsh 2>/dev/null || true)"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
ps() { "$PWSH_BIN" -NoProfile -NonInteractive -Command "Import-Module '$PSM' -Force -DisableNameChecking; $1"; }
epoch() { date -j -u -f '%Y-%m-%dT%H:%M:%S' "$1" +%s 2>/dev/null || date -u -d "$1" +%s; }
count() { # <iso> <input> <output>
  printf '{"timestamp":"%s.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":%s,"cached_input_tokens":0,"output_tokens":%s,"reasoning_output_tokens":0,"total_tokens":%s}}}}\n' \
    "$1" "$2" "$3" "$(($2 + $3))"
}

# site — a workspace whose Codex session ticked item 2 at 10:20 while no hook recorded it, after
# quoting the ticked box at 10:10.
site() {
  P="$BATS_TEST_TMPDIR/site"
  NS="$P/.nightshift"
  R="$BATS_TEST_TMPDIR/rollout.jsonl"
  mkdir -p "$NS"
  {
    printf '{"timestamp":"2026-11-30T10:00:00.000Z","type":"turn_context","payload":{"model":"gpt-5.5"}}\n'
    count 2026-11-30T10:00:00 1000 100
    printf '{"timestamp":"2026-11-30T10:10:00.000Z","type":"response_item","payload":{"type":"message","content":"the list reads - [x] **2. Second item.**"}}\n'
    count 2026-11-30T10:15:00 2000 200
    printf '{"timestamp":"2026-11-30T10:20:00.000Z","type":"response_item","payload":{"type":"custom_tool_call","input":"-- [ ] **2. Second item.**\\n+- [x] **2. Second item.**"}}\n'
    count 2026-11-30T10:40:00 5000 500
  } >"$R"
  lib ns_usage_mark "$NS" arm arm "$(epoch 2026-11-30T09:59:00)"
  lib ns_usage_record "$NS" codex gpt-5.5 rollout "$R" 0 'input=1000,cache_write=0,cache_read=0,output=100,reasoning=0'
  lib ns_usage_record "$NS" codex gpt-5.5 rollout "$R" 0 'input=5000,cache_write=0,cache_read=0,output=500,reasoning=0'
  lib ns_usage_mark "$NS" '1. First item.' tick "$(epoch 2026-11-30T10:05:00)"
  SINCE="$(epoch 2026-11-30T10:05:00)"
}

@test "a tick recorded late takes the moment and the totals of the transcript line that ticked it" {
  site
  run lib ns_usage_late_tick "$NS" '2. Second item.' "$SINCE"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  # The edit at 10:20, not the quote at 10:10; 3000 in and 300 out were spent after it.
  [ "$(printf '%s' "$output" | cut -f1)" = "$(epoch 2026-11-30T10:20:00)" ]
  [ "$(printf '%s' "$output" | cut -f2)" = 'input=1000,cache_write=0,cache_read=0,output=100,reasoning=0' ]
  [ "$(printf '%s' "$output" | cut -f3)" = 'codex/gpt-5.5:input=1000,cache_write=0,cache_read=0,output=100,reasoning=0' ]
  if [ -n "$PWSH_BIN" ]; then
    run ps "\$r = Get-NSUsageLateTick '$NS' '2. Second item.' $SINCE; '{0}|{1}|{2}' -f \$r.At, \$r.Total, \$r.HostTotals"
    [ "$output" = "$(epoch 2026-11-30T10:20:00)|input=1000,cache_write=0,cache_read=0,output=100,reasoning=0|codex/gpt-5.5:input=1000,cache_write=0,cache_read=0,output=100,reasoning=0" ] \
      || { echo "pwsh: $output"; return 1; }
  fi
}

@test "a tick the transcript shows only before the last mark, or never, is left to the running clock" {
  site
  run lib ns_usage_late_tick "$NS" '2. Second item.' "$(epoch 2026-11-30T10:30:00)"
  [ "$status" -eq 1 ]
  run lib ns_usage_late_tick "$NS" '3. Third item.' "$SINCE"
  [ "$status" -eq 1 ]
  lib ns_usage_mark "$NS" '2. Second item.' tick "$(epoch 2026-11-30T10:20:00)" 'input=7,cache_write=0,cache_read=0,output=1,reasoning=0' 'codex/gpt-5.5:input=7'
  run bash -c "tail -n1 '$(lib ns_usage_dir "$NS")/marks.tsv' | cut -f1-3"
  [ "$output" = "$(epoch 2026-11-30T10:20:00)	2. Second item.	input=7,cache_write=0,cache_read=0,output=1,reasoning=0" ]
}

@test "a revival that ticked boxes while no hook ran is told apart from one whose hooks ran" {
  P="$BATS_TEST_TMPDIR/silent"
  NS="$P/.nightshift"
  mkdir -p "$NS"
  printf '## Items\n- [x] **1. One.**\n- [ ] **2. Two.**\n' >"$NS/punch-list.md"
  since=$(($(date +%s) - 600))
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((since - 3600))" >"$(lib ns_layout_path "$NS" hook-copies)"
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 2
  [ "$status" -eq 0 ]
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 1
  [ "$status" -eq 1 ]
  if [ -n "$PWSH_BIN" ]; then
    run ps "Test-NSWatchmanHooksSilent -NightshiftDir '$NS' -HostName codex -Since $since -OpenBefore 2"
    [ "$output" = True ]
  fi
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((since + 120))" >>"$(lib ns_layout_path "$NS" hook-copies)"
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 2
  [ "$status" -eq 1 ]
  if [ -n "$PWSH_BIN" ]; then
    run ps "Test-NSWatchmanHooksSilent -NightshiftDir '$NS' -HostName codex -Since $since -OpenBefore 2"
    [ "$output" = False ]
  fi
}

@test "the receipts index keeps the local day the shift armed once its policy is filed" {
  P="$BATS_TEST_TMPDIR/armday"
  NS="$P/.nightshift"
  mkdir -p "$NS"
  lib ns_usage_mark "$NS" arm arm "$(epoch 2026-11-30T23:30:00)"
  # 23:30 UTC is still 30 November in UTC, and 03:30 the next day in UTC+4.
  [ "$(TZ=UTC lib ns_receipts_shift_date "$P")" = 2026-11-30 ]
  [ "$(TZ=Asia/Dubai lib ns_receipts_shift_date "$P")" = 2026-12-01 ]
  if [ -n "$PWSH_BIN" ]; then
    [ "$(TZ=UTC ps "Get-NSReceiptsShiftDate '$P'")" = 2026-11-30 ]
    [ "$(TZ=Asia/Dubai ps "Get-NSReceiptsShiftDate '$P'")" = 2026-12-01 ]
  fi
}

@test "a shift started at 03:00 in UTC+4 is headed with that day" {
  P="$BATS_TEST_TMPDIR/localday"
  NS="$P/.nightshift"
  mkdir -p "$NS"
  printf '## Items\n- [ ] **1. One.**\n' >"$NS/punch-list.md"
  # 03:00 in UTC+4 is 23:00 the previous day in UTC, the form createdAt stores.
  printf '%s\n' '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-03T23:00:00Z","source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools"}' \
    >"$NS/shift-policy.json"
  TZ=Asia/Dubai lib ns_receipts_write_index "$P"
  idx="$NS/receipts/README.md"
  grep -qF '# Receipts — 2026-12-04' "$idx"
  ! grep -qF '# Receipts — 2026-12-03' "$idx"
  if [ -n "$PWSH_BIN" ]; then
    rm -f "$idx"
    TZ=Asia/Dubai ps "Write-NSReceiptsIndex '$P'"
    grep -qF '# Receipts — 2026-12-04' "$idx"
    ! grep -qF '# Receipts — 2026-12-03' "$idx"
  fi
}
