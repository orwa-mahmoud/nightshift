#!/usr/bin/env bats
# An item worked while no hook ran is read back from the host transcript: the same figures a
# reading by hand gives, a usage-limit pause from the failed turn to the next turn, and no change
# to an item whose hook already wrote the mark. The PowerShell runtime answers the same way.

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

# Hand reading of the Codex counter. cache_write is absent from the count line, so the reader
# leaves it out; the other four dimensions are what the line says.
#   at 10:00  input 1000, output 100
#   at 10:15  input 2000, output 200
#   at 10:40  input 5000, output 500
# A window (10:05, 10:20] is the 10:15 reading minus the 10:00 reading.
SPENT='input=1000,cache_read=0,output=100,reasoning=0'
# The hook's mark carries every dimension. Adding the window keeps cache_write at 0.
MARK='input=2000,cache_write=0,cache_read=0,output=200,reasoning=0'
HOSTS="codex/gpt-5.5:$MARK"
BASE='input=1000,cache_write=0,cache_read=0,output=100,reasoning=0'

# site — item 1 was marked by a hook at 10:05. Item 2 was ticked in the transcript at 10:20, and a
# usage limit ran from 10:12 until the next turn at 10:18. The segment still shows only the 10:00
# reading: nothing after that hook updated it.
site() {
  P="$(new_project rebuild)"
  NS="$P/.nightshift"
  R="$BATS_TEST_TMPDIR/rollout.jsonl"
  {
    printf '{"timestamp":"2026-11-30T10:00:00.000Z","type":"turn_context","payload":{"model":"gpt-5.5"}}\n'
    count 2026-11-30T10:00:00 1000 100
    printf '{"timestamp":"2026-11-30T10:10:00.000Z","type":"response_item","payload":{"type":"message","content":"the list reads - [x] **2. Second item.**"}}\n'
    printf '{"timestamp":"2026-11-30T10:12:00.000Z","type":"event_msg","payload":{"type":"task_complete","reason":"usage_limit_exceeded"}}\n'
    count 2026-11-30T10:15:00 2000 200
    printf '{"timestamp":"2026-11-30T10:18:00.000Z","type":"event_msg","payload":{"type":"task_started"}}\n'
    printf '{"timestamp":"2026-11-30T10:20:00.000Z","type":"response_item","payload":{"type":"custom_tool_call","input":"-- [ ] **2. Second item.**\\n+- [x] **2. Second item.**"}}\n'
    count 2026-11-30T10:40:00 5000 500
  } >"$R"
  printf '## Items\n- [x] **1. First item.**\n- [x] **2. Second item.**\n- [ ] **3. Third item.**\n' >"$NS/punch-list.md"
  lib ns_usage_mark "$NS" arm arm "$(epoch 2026-11-30T09:59:00)"
  lib ns_usage_record "$NS" codex gpt-5.5 rollout "$R" 0 "$BASE"
  lib ns_usage_mark "$NS" '1. First item.' tick "$(epoch 2026-11-30T10:05:00)" "$BASE" "codex/gpt-5.5:$BASE"
  ONE="$(lib ns_receipt_path "$P" '1. First item.')"
  mkdir -p "${ONE%/*}"
  printf 'item 1 stood\n' >"$ONE"
  MORNING="$(lib ns_receipts_dir "$P")/morning-2026-11-30.md"
  printf 'SENTINEL morning\n' >"$MORNING"
}

mark_line() { tail -n1 "$(lib ns_usage_dir "$1")/marks.tsv"; }

@test "a window cut from the transcript is the later reading minus the earlier one" {
  P="$(new_project spent)"
  R="$BATS_TEST_TMPDIR/spent.jsonl"
  {
    count 2026-11-30T10:00:00 1000 100
    count 2026-11-30T10:15:00 2000 200
    count 2026-11-30T10:40:00 5000 500
  } >"$R"
  run lib ns_usage_transcript_spent "$R" rollout "$(epoch 2026-11-30T10:05:00)" "$(epoch 2026-11-30T10:20:00)"
  [ "$status" -eq 0 ]
  [ "$output" = "$SPENT" ] || { echo "codex window: $output"; return 1; }
  T="$BATS_TEST_TMPDIR/claude.jsonl"
  {
    printf '%s\n' \
      '{"timestamp":"2026-11-30T10:00:00.000Z","type":"assistant","requestId":"req_a","message":{"id":"msg_a","model":"claude-opus-5","usage":{"input_tokens":10,"cache_creation_input_tokens":1,"cache_read_input_tokens":2,"output_tokens":3,"thinking_tokens":4}}}' \
      '{"timestamp":"2026-11-30T10:10:00.000Z","type":"assistant","requestId":"req_b","message":{"id":"msg_b","model":"claude-opus-5","usage":{"input_tokens":7,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":1,"thinking_tokens":0}}}' \
      '{"timestamp":"2026-11-30T10:20:00.000Z","type":"assistant","requestId":"req_c","message":{"id":"msg_c","model":"claude-opus-5","usage":{"input_tokens":5,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":2,"thinking_tokens":0}}}'
  } >"$T"
  run lib ns_usage_transcript_spent "$T" transcript "$(epoch 2026-11-30T10:00:00)" "$(epoch 2026-11-30T10:10:00)"
  [ "$status" -eq 0 ]
  [ "$output" = 'input=7,cache_write=0,cache_read=0,output=1,reasoning=0' ] || { echo "claude window: $output"; return 1; }
  run lib ns_usage_transcript_spent "$T" transcript-incremental "$(epoch 2026-11-30T10:00:00)" "$(epoch 2026-11-30T10:10:00)"
  [ "$status" -eq 0 ]
  [ "$output" = 'input=7,cache_write=0,cache_read=0,output=1,reasoning=0' ] || { echo "incremental window: $output"; return 1; }
}

@test "an item worked without hooks gets the transcript's time and tokens" {
  site
  BEFORE="$(cat "$ONE")"
  FIRST="$(grep -F '1. First item.' "$(lib ns_usage_dir "$NS")/marks.tsv")"
  run lib ns_usage_rebuild_unhooked "$NS" "$P"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(mark_line "$NS")" = "$(epoch 2026-11-30T10:20:00)	2. Second item.	$MARK	tick	$HOSTS" ] || {
    echo "mark: $(mark_line "$NS")"
    return 1
  }
  [ "$(grep -F '1. First item.' "$(lib ns_usage_dir "$NS")/marks.tsv")" = "$FIRST" ]
  [ "$(cat "$ONE")" = "$BEFORE" ]
  PAUSES="$(lib ns_usage_dir "$NS")/pauses.tsv"
  RESUMES="$(lib ns_usage_dir "$NS")/resumes.tsv"
  [ "$(grep -F 'usage limit' "$PAUSES")" = "$(epoch 2026-11-30T10:12:00)	usage limit" ]
  [ "$(cat "$RESUMES")" = "$(epoch 2026-11-30T10:18:00)" ]
  TWO="$(lib ns_receipt_path "$P" '2. Second item.')"
  grep -F '540 1000 100 ticked' "$TWO" >/dev/null || { echo "receipt: $(cat "$TWO")"; return 1; }
  grep -F 'paused=360' "$TWO" >/dev/null
  grep -F 'why=usage%20limit' "$TWO" >/dev/null
  if grep -q SENTINEL "$MORNING"; then
    grep -F 'morning page not redrawn' "$(lib ns_layout_path "$NS" shift-log)" >/dev/null || {
      echo 'morning page still the sentinel and the failure was not logged'
      return 1
    }
  fi
  if [ -n "$PWSH_BIN" ]; then
    Q="$(new_project rebuild-ps)"
    cp "$R" "$BATS_TEST_TMPDIR/rollout-ps.jsonl"
    # The bash site already moved the rollout; rebuild the same records for PowerShell.
    R2="$BATS_TEST_TMPDIR/rollout-ps.jsonl"
    cp "$NS/punch-list.md" "$Q/.nightshift/punch-list.md"
    # Point the segment at a copy. Re-record rather than copy segments, so the path is this file.
    rm -rf "$Q/.nightshift/run"
    lib ns_usage_mark "$Q/.nightshift" arm arm "$(epoch 2026-11-30T09:59:00)"
    lib ns_usage_record "$Q/.nightshift" codex gpt-5.5 rollout "$R2" 0 "$BASE"
    lib ns_usage_mark "$Q/.nightshift" '1. First item.' tick "$(epoch 2026-11-30T10:05:00)" "$BASE" "codex/gpt-5.5:$BASE"
    run ps "if (-not (Invoke-NSUsageRebuildUnhooked '$Q/.nightshift' '$Q')) { 'rebuild failed'; exit 1 }; Get-Content -LiteralPath (Join-Path (Get-NSUsageDir '$Q/.nightshift') 'marks.tsv') | Select-Object -Last 1"
    [ "$status" -eq 0 ]
    [ "$output" = "$(epoch 2026-11-30T10:20:00)	2. Second item.	$MARK	tick	$HOSTS" ] || { echo "pwsh: $output"; return 1; }
  fi
}

@test "an item whose hook already wrote the mark is left as recorded" {
  site
  lib ns_usage_mark "$NS" '2. Second item.' tick "$(epoch 2026-11-30T10:20:00)" 'input=7,cache_write=0,cache_read=0,output=1,reasoning=0' 'codex/gpt-5.5:input=7'
  cp "$(lib ns_usage_dir "$NS")/marks.tsv" "$BATS_TEST_TMPDIR/marks-before"
  run lib ns_usage_rebuild_unhooked "$NS" "$P"
  [ "$status" -eq 0 ]
  cmp "$(lib ns_usage_dir "$NS")/marks.tsv" "$BATS_TEST_TMPDIR/marks-before"
  [ ! -e "$(lib ns_usage_dir "$NS")/pauses.tsv" ]
}

@test "an item still open is closed at the transcript's last line" {
  P="$(new_project open-item)"
  NS="$P/.nightshift"
  R="$BATS_TEST_TMPDIR/open.jsonl"
  {
    count 2026-11-30T10:00:00 1000 100
    count 2026-11-30T10:40:00 5000 500
  } >"$R"
  printf '## Items\n- [x] **1. First item.**\n- [ ] **3. Third item.**\n' >"$NS/punch-list.md"
  lib ns_usage_mark "$NS" arm arm "$(epoch 2026-11-30T09:59:00)"
  lib ns_usage_record "$NS" codex gpt-5.5 rollout "$R" 0 "$BASE"
  lib ns_usage_mark "$NS" '1. First item.' tick "$(epoch 2026-11-30T10:05:00)" "$BASE" "codex/gpt-5.5:$BASE"
  printf '3. Third item.\n' >"$(lib ns_usage_dir "$NS")/active"
  OPEN='input=5000,cache_write=0,cache_read=0,output=500,reasoning=0'
  run lib ns_usage_rebuild_unhooked "$NS" "$P"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(mark_line "$NS")" = "$(epoch 2026-11-30T10:40:00)	3. Third item.	$OPEN	pause	codex/gpt-5.5:$OPEN" ] || {
    echo "open mark: $(mark_line "$NS")"
    return 1
  }
  [ -z "$(lib ns_usage_active "$NS")" ]
}

@test "stop reads items worked without hooks back before it stands down" {
  site
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/stop-shift.sh" --project "$P"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(mark_line "$NS")" = "$(epoch 2026-11-30T10:20:00)	2. Second item.	$MARK	tick	$HOSTS" ] || {
    echo "stop mark: $(mark_line "$NS")"
    return 1
  }
}
