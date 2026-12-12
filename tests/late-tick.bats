#!/usr/bin/env bats
# A box ticked while no hook ran is recorded at the moment the session transcript shows it ticked,
# with the totals spent up to then; a worker whose transcript has been growing for 10 minutes with
# no hook is reported once, and a later hook run clears that note; the receipts index keeps the
# shift's own day once its policy is filed. Each case runs on the POSIX runtime and, where pwsh is
# installed, on the native Windows one.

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

@test "a reading that named no model still has its tick recovered" {
  site
  rm -f "$(lib ns_usage_dir "$NS")/segments.tsv"
  lib ns_usage_record "$NS" codex '' rollout "$R" 0 'input=1000,cache_write=0,cache_read=0,output=100,reasoning=0'
  lib ns_usage_record "$NS" codex '' rollout "$R" 0 'input=5000,cache_write=0,cache_read=0,output=500,reasoning=0'
  run lib ns_usage_late_tick "$NS" '2. Second item.' "$SINCE"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(printf '%s' "$output" | cut -f1)" = "$(epoch 2026-11-30T10:20:00)" ]
  [ "$(printf '%s' "$output" | cut -f2)" = 'input=1000,cache_write=0,cache_read=0,output=100,reasoning=0' ]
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

@test "ten minutes of transcript growth with no hook is silent, and a later hook is not" {
  P="$BATS_TEST_TMPDIR/silent"
  NS="$P/.nightshift"
  mkdir -p "$NS"
  since=$(($(date +%s) - 1000))
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((since - 3600))" >"$(lib ns_layout_path "$NS" hook-copies)"
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 600
  [ "$status" -eq 0 ]
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 599
  [ "$status" -eq 1 ]
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 0
  [ "$status" -eq 1 ]
  # A hook after the worker started, then quiet for 10 minutes, is still silent.
  now=$(date +%s)
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((now - 700))" >"$(lib ns_layout_path "$NS" hook-copies)"
  run lib ns_watchman_hooks_silent "$NS" codex "$((now - 1200))" 600
  [ "$status" -eq 0 ]
  if [ -n "$PWSH_BIN" ]; then
    run ps "if (Test-NSWatchmanHooksSilent -NightshiftDir '$NS' -HostName codex -Since $since -GrowthSeconds 600) { 'True' } else { 'False' }"
    [ "$output" = True ]
    run ps "if (Test-NSWatchmanHooksSilent -NightshiftDir '$NS' -HostName codex -Since $since -GrowthSeconds 0) { 'True' } else { 'False' }"
    [ "$output" = False ]
  fi
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$(date +%s)" >>"$(lib ns_layout_path "$NS" hook-copies)"
  run lib ns_watchman_hooks_silent "$NS" codex "$since" 600
  [ "$status" -eq 1 ]
  if [ -n "$PWSH_BIN" ]; then
    run ps "if (Test-NSWatchmanHooksSilent -NightshiftDir '$NS' -HostName codex -Since $since -GrowthSeconds 600) { 'True' } else { 'False' }"
    [ "$output" = False ]
  fi
}

@test "transcript growth is counted only while the file keeps growing" {
  run lib ns_watchman_growth_span '' '' 10 1000
  [ "$output" = "$(printf '0\t10\t0')" ]
  # The first sample that grew opens the window; the next one that grew again measures it.
  run lib ns_watchman_growth_span 10 0 40 1000
  [ "$output" = "$(printf '0\t40\t1000')" ]
  run lib ns_watchman_growth_span 40 1000 70 1600
  [ "$output" = "$(printf '600\t70\t1000')" ]
  # One burst of writes, then silence: a refused revival is not ten minutes of work.
  run lib ns_watchman_growth_span 70 1000 70 1600
  [ "$output" = "$(printf '0\t70\t0')" ]
  # Wakes ten minutes apart: the file grows once, then sits still. No wake may read ten minutes.
  last='' since=''
  for sample in 10:0 40:600 40:1200 40:1800; do
    out="$(lib ns_watchman_growth_span "$last" "$since" "${sample%%:*}" "${sample#*:}")"
    [ "${out%%$'\t'*}" -lt 600 ]
    rest="${out#*$'\t'}"
    last="${rest%%$'\t'*}"
    since="${rest#*$'\t'}"
  done
  if [ -n "$PWSH_BIN" ]; then
    run ps "\$r = Get-NSWatchmanGrowthSpan -LastBytes -1 -Since 0 -Bytes 10 -Now 1000; '{0}|{1}|{2}' -f \$r.Span, \$r.Bytes, \$r.Since"
    [ "$output" = '0|10|0' ]
    run ps "\$r = Get-NSWatchmanGrowthSpan -LastBytes 10 -Since 0 -Bytes 40 -Now 1000; '{0}|{1}|{2}' -f \$r.Span, \$r.Bytes, \$r.Since"
    [ "$output" = '0|40|1000' ]
    run ps "\$r = Get-NSWatchmanGrowthSpan -LastBytes 40 -Since 1000 -Bytes 70 -Now 1600; '{0}|{1}|{2}' -f \$r.Span, \$r.Bytes, \$r.Since"
    [ "$output" = '600|70|1000' ]
    run ps "\$r = Get-NSWatchmanGrowthSpan -LastBytes 70 -Since 1000 -Bytes 70 -Now 1600; '{0}|{1}|{2}' -f \$r.Span, \$r.Bytes, \$r.Since"
    [ "$output" = '0|70|0' ]
  fi
}

@test "an active worker with no hooks raises one notice; an idle one raises none; a hook clears it" {
  P="$BATS_TEST_TMPDIR/notice"
  NS="$P/.nightshift"
  mkdir -p "$NS"
  since=$(($(date +%s) - 1000))
  copies="$(lib ns_layout_path "$NS" hook-copies)"
  lot="$(lib ns_layout_path "$NS" parking-lot)"
  log="$(lib ns_layout_path "$NS" shift-log)"
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((since - 3600))" >"$copies"
  run lib ns_watchman_hooks_notice "$NS" codex "$since" 0
  [ "$status" -eq 0 ]
  [ ! -f "$lot" ] || ! grep -qF 'ran without Nightshift hooks' "$lot"
  run lib ns_watchman_hooks_notice "$NS" codex "$since" 599
  [ "$status" -eq 0 ]
  [ ! -f "$lot" ] || ! grep -qF 'ran without Nightshift hooks' "$lot"
  run lib ns_watchman_hooks_notice "$NS" codex "$since" 600
  [ "$status" -eq 0 ]
  grep -qF 'ran without Nightshift hooks' "$lot"
  grep -qF '/hooks' "$lot"
  grep -qF 'no Nightshift hook ran' "$log"
  [ "$(grep -cF 'ran without Nightshift hooks' "$lot")" -eq 1 ]
  [ "$(grep -cF 'no Nightshift hook ran' "$log")" -eq 1 ]
  run lib ns_watchman_hooks_notice "$NS" codex "$since" 600
  [ "$(grep -cF 'ran without Nightshift hooks' "$lot")" -eq 1 ]
  [ "$(grep -cF 'no Nightshift hook ran' "$log")" -eq 1 ]
  printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$(date +%s)" >>"$copies"
  run lib ns_watchman_hooks_notice "$NS" codex "$since" 600
  [ "$status" -eq 0 ]
  ! grep -qF 'ran without Nightshift hooks' "$lot" || false
  [ "$(grep -cF 'no Nightshift hook ran' "$log")" -eq 1 ]
  if [ -n "$PWSH_BIN" ]; then
    Q="$BATS_TEST_TMPDIR/notice-ps"
    QN="$Q/.nightshift"
    mkdir -p "$QN"
    qcopies="$(lib ns_layout_path "$QN" hook-copies)"
    qlot="$(lib ns_layout_path "$QN" parking-lot)"
    qlog="$(lib ns_layout_path "$QN" shift-log)"
    printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$((since - 3600))" >"$qcopies"
    run ps "Invoke-NSWatchmanHooksNotice -NightshiftDir '$QN' -HostName codex -Since $since -GrowthSeconds 0"
    [ "$status" -eq 0 ]
    [ ! -f "$qlot" ] || ! grep -qF 'ran without Nightshift hooks' "$qlot"
    run ps "Invoke-NSWatchmanHooksNotice -NightshiftDir '$QN' -HostName codex -Since $since -GrowthSeconds 600"
    [ "$status" -eq 0 ]
    grep -qF 'ran without Nightshift hooks' "$qlot"
    grep -qF '/hooks' "$qlot"
    grep -qF 'no Nightshift hook ran' "$qlog"
    [ "$(grep -cF 'ran without Nightshift hooks' "$qlot")" -eq 1 ]
    run ps "Invoke-NSWatchmanHooksNotice -NightshiftDir '$QN' -HostName codex -Since $since -GrowthSeconds 600"
    [ "$(grep -cF 'ran without Nightshift hooks' "$qlot")" -eq 1 ]
    printf '%s\tcodex\tsid\t/plugin\t0.48.0\n' "$(date +%s)" >>"$qcopies"
    run ps "Invoke-NSWatchmanHooksNotice -NightshiftDir '$QN' -HostName codex -Since $since -GrowthSeconds 600"
    ! grep -qF 'ran without Nightshift hooks' "$qlot" || false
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
  ! grep -qF '# Receipts — 2026-12-03' "$idx" || false
  if [ -n "$PWSH_BIN" ]; then
    rm -f "$idx"
    TZ=Asia/Dubai ps "Write-NSReceiptsIndex '$P'"
    grep -qF '# Receipts — 2026-12-04' "$idx"
    ! grep -qF '# Receipts — 2026-12-03' "$idx" || false
  fi
}
