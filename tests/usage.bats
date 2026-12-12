#!/usr/bin/env bats
# What a shift cost, read from the records each host already keeps.
#
# The model does none of this and is told not to: on no host can it see its own usage from inside
# the conversation, so an instruction to measure it could only ever produce `unavailable`. These
# hold the runtime to the numbers instead — deduplicated where the host repeats itself, segmented
# where the counter changes underneath, and sliced at the ticks.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
CORE="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh"
FIX="$BATS_TEST_DIRNAME/fixtures/usage"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
core() { bash -c '. "$1"; . "$2"; shift 2; "$@"' _ "$LIB" "$CORE" "$@"; }

@test "one response written as several lines is counted once" {
  # Three lines for req_a, two for req_b: five usage-bearing lines, two responses. Summing lines
  # instead would report input 44 against the 17 actually spent, and cache reads 7,000 against
  # 3,000 — the whole reason this deduplicates rather than dividing by a constant.
  run lib ns_usage_read_claude "$FIX/claude-multiline.jsonl"
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=17,cache_write=100,cache_read=3000,output=16,reasoning=6' ]
  [ "$(printf '%s' "$output" | cut -f3)" = claude-opus-5 ]
  [ "$(printf '%s' "$output" | cut -f4)" = 2 ]
}

@test "reading from an offset returns only what was appended" {
  cp "$FIX/claude-multiline.jsonl" "$BATS_TEST_TMPDIR/t.jsonl"
  run lib ns_usage_read_claude "$BATS_TEST_TMPDIR/t.jsonl"
  [ "$status" -eq 0 ]
  offset="$(printf '%s' "$output" | cut -f2)"
  cat "$FIX/claude-appended.jsonl" >>"$BATS_TEST_TMPDIR/t.jsonl"

  run lib ns_usage_read_claude "$BATS_TEST_TMPDIR/t.jsonl" "$offset"
  [ "$status" -eq 0 ]
  # Only the appended response, not the whole file again.
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=3,cache_write=50,cache_read=500,output=2,reasoning=1' ]
  [ "$(printf '%s' "$output" | cut -f4)" = 1 ]
}

@test "a transcript that has not grown reads as nothing, not as itself again" {
  run lib ns_usage_read_claude "$FIX/claude-multiline.jsonl"
  offset="$(printf '%s' "$output" | cut -f2)"
  run lib ns_usage_read_claude "$FIX/claude-multiline.jsonl" "$offset"
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | cut -f4)" = 0 ]
}

@test "a truncated line yields no number rather than a partial one" {
  run lib ns_usage_read_claude "$FIX/claude-truncated.jsonl"
  [ "$status" -eq 0 ]
  # The line never closed, so nothing is claimed from it: zero responses, and every dimension zero
  # rather than the 4 input tokens that were legible before the cut.
  [ "$(printf '%s' "$output" | cut -f4)" = 0 ]
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=0,cache_write=0,cache_read=0,output=0,reasoning=0' ]
}

@test "Codex is read from its running total, with input meaning fresh input as on every host" {
  run lib ns_usage_read_codex "$FIX/codex-rollout.jsonl"
  [ "$status" -eq 0 ]
  # The last token_count line, not the first, and not a sum of them. Codex's 1300 input counts its
  # 900 cached tokens inside; the reading takes them out, so input sits beside cache_read.
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=400,cache_write=0,cache_read=900,output=80,reasoning=18' ]
  run lib ns_usage_overlap codex
  [ "$output" = "$(lib ns_usage_overlap claude)" ]
}

@test "Codex usage names the model the rollout's turns ran on" {
  # The token count lines name no model; each turn_context does, and the last one before the count
  # is the model that spent it.
  run lib ns_usage_read_codex "$FIX/codex-turn-model.jsonl"
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | cut -f3)" = gpt-5.5 ]
  p="$BATS_TEST_TMPDIR/codex-model"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  lib ns_usage_record "$(ns "$p")" codex "$(printf '%s' "$output" | cut -f3)" rollout /r/a 0 "$(printf '%s' "$output" | cut -f1)"
  lib ns_usage_mark "$(ns "$p")" P01 tick
  # A rollout's first reading is where counting starts, so the mark carries the model at zero.
  [ "$(tail -n1 "$(ns "$p")/usage/marks.tsv" | cut -f5)" = 'codex/gpt-5.5:input=0,cache_read=0,output=0,reasoning=0' ]
  run lib ns_usage_hosts "$(ns "$p")"
  [ "$output" = 'codex gpt-5.5' ]
}

@test "a Codex line that is not the documented shape is refused, not guessed at" {
  run lib ns_usage_read_codex "$FIX/codex-noshape.jsonl"
  [ "$status" -ne 0 ]
}

@test "Cursor is read from the payload, and silence is not zero" {
  run lib ns_usage_read_cursor "$(cat "$FIX/cursor-stop.json")"
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=120,cache_write=40,cache_read=900,output=30' ]
  # Cursor reports no reasoning at all, so no reasoning figure is invented for it.
  printf '%s' "$output" | grep -qv reasoning

  run lib ns_usage_read_cursor "$(cat "$FIX/cursor-stop-nofields.json")"
  [ "$status" -ne 0 ]
}

# A segment is one continuous counter. Its contribution is what it spent after Nightshift began
# watching it, so a counter that was already running does not bill the shift for its past, and one
# that changes underneath opens a new segment rather than producing a negative.

ns() { printf '%s/.nightshift' "$1"; }

@test "a counter that was already running bills only what advances" {
  p="$BATS_TEST_TMPDIR/codex-mid"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=1000,output=50'
  lib ns_usage_mark "$(ns "$p")" P01
  run lib ns_usage_last_item "$(ns "$p")"
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=0,output=0' ]

  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=1300,output=80'
  lib ns_usage_mark "$(ns "$p")" P02
  run lib ns_usage_last_item "$(ns "$p")"
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=300,output=30' ]
}

@test "a counter that goes backwards opens a segment instead of a negative" {
  p="$BATS_TEST_TMPDIR/backwards"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=1000,output=50'
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=1200,output=60'
  # The session restarted: the same path, a counter that begins again.
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=40,output=2'
  lib ns_usage_mark "$(ns "$p")" P01
  run lib ns_usage_total "$(ns "$p")"
  [ "$output" = 'input=200,output=10' ]
  run lib ns_usage_segments "$(ns "$p")"
  [ "$output" = 2 ]
}

@test "a revival is a second segment, and the two add up" {
  p="$BATS_TEST_TMPDIR/revival"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  lib ns_usage_record "$(ns "$p")" claude claude-opus-5 transcript-incremental /t/a 10 'input=10,output=5'
  lib ns_usage_mark "$(ns "$p")" P01
  # The session died and the watchman revived it into a different transcript.
  lib ns_usage_record "$(ns "$p")" claude claude-opus-5 transcript-incremental /t/b 40 'input=7,output=1'
  lib ns_usage_mark "$(ns "$p")" P02

  run lib ns_usage_last_item "$(ns "$p")"
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=7,output=1' ]
  run lib ns_usage_total "$(ns "$p")"
  [ "$output" = 'input=17,output=6' ]
  run lib ns_usage_segments "$(ns "$p")"
  [ "$output" = 2 ]
}

@test "a reading that names no model keeps the model the segment recorded" {
  p="$BATS_TEST_TMPDIR/no-model"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  lib ns_usage_record "$(ns "$p")" claude claude-opus-5 transcript-incremental /t/a 10 'input=10,output=5'
  # Right after a compaction the transcript can carry usage with no model on it.
  lib ns_usage_record "$(ns "$p")" claude '' transcript-incremental /t/a 20 'input=3,output=1'
  seg="$(lib _ns_usage_state "$(ns "$p")")"
  [ "$(awk -F '\t' '$1 == "/t/a" { print $3 }' "$seg")" = claude-opus-5 ]
  run lib ns_usage_hosts "$(ns "$p")"
  [ "$output" = 'claude claude-opus-5' ]
  run lib ns_usage_total "$(ns "$p")"
  [ "$output" = 'input=13,output=6' ]

  # A counter that starts again opens a segment in the same session, which keeps its model too.
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/a 0 'input=1000,output=50'
  lib ns_usage_record "$(ns "$p")" codex '' rollout /r/a 0 'input=40,output=2'
  [ "$(awk -F '\t' 'index($1, "/r/a#") == 1 { print $3 }' "$seg")" = gpt-x ]

  # A reading that names a model is the segment's model from then on.
  lib ns_usage_record "$(ns "$p")" claude claude-sonnet-5 transcript-incremental /t/a 30 'input=1,output=1'
  [ "$(awk -F '\t' '$1 == "/t/a" { print $3 }' "$seg")" = claude-sonnet-5 ]
}

@test "the tick is the boundary: three short items and one long one come out distinct" {
  p="$BATS_TEST_TMPDIR/four"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark "$(ns "$p")" arm
  for pair in "P01 5" "P02 9" "P03 4"; do
    set -- $pair
    lib ns_usage_record "$(ns "$p")" claude claude-opus-5 transcript-incremental /t/a 1 "input=$2,output=1"
    lib ns_usage_mark "$(ns "$p")" "$1"
    run lib ns_usage_last_item "$(ns "$p")"
    [ "$(printf '%s' "$output" | cut -f1)" = "input=$2,output=1" ] || { echo "$1 -> $output"; return 1; }
  done
  # A long item: many readings between its start and its tick, one figure at the end.
  for n in 100 250 700; do
    lib ns_usage_record "$(ns "$p")" claude claude-opus-5 transcript-incremental /t/a 1 "input=$n,output=2"
  done
  lib ns_usage_mark "$(ns "$p")" P04
  run lib ns_usage_last_item "$(ns "$p")"
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=1050,output=6' ]
}

# The gate writes the two runtime lines into the item's section as it releases. The model writes
# neither, and the measurement never waits on the narrative.

@test "the gate writes usage and duration under the item it just closed" {
  p="$(new_project usage-gate)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/receipts"
  printf '# P01\n\nWhat it delivered.\n' >"$p/.nightshift/receipts/P01.md"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 \
    'input=10,cache_write=100,cache_read=1000,output=5,reasoning=2'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1

  rec="$p/.nightshift/receipts/P01.md"
  grep -qF '| input | 10 |' "$rec"
  grep -qF '| Time |' "$rec"
  grep -qF '1 session.' "$rec"
  # The host's own overlap, so nothing downstream adds the same tokens twice.
  grep -qF 'Cache reads and cache writes are separate from the input figure' "$rec"
  grep -qF '# P01' "$rec"
}

@test "the gate writes the line even when the model has written no section yet" {
  p="$(new_project usage-nosection)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 'input=4,output=2'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  [ -f "$p/.nightshift/receipts/P01.md" ]
  grep -qF '# P01' "$p/.nightshift/receipts/P01.md"
  grep -qF '| input | 4 |' "$p/.nightshift/receipts/P01.md"
}

@test "a second stop with nothing newly ticked writes nothing twice" {
  p="$(new_project usage-idempotent)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 'input=4,output=2'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  [ "$(grep -c '| Tokens |' "$p/.nightshift/receipts/P01.md")" -eq 1 ]
}

@test "an item ticked out of list order is charged to itself" {
  p="$(new_project usage-out-of-order)"
  printf '## Items\n- [ ] **P01 - first.**\n- [x] **P02 - second.**\n' >"$p/.nightshift/punch-list.md"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 'input=4,output=2'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  printf '## Items\n- [x] **P01 - first.**\n- [x] **P02 - second.**\n' >"$p/.nightshift/punch-list.md"
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 2
  [ "$(cut -f2 "$p/.nightshift/usage/marks.tsv" | paste -sd' ' -)" = 'arm P02 P01' ]
  [ "$(grep -c '| Tokens |' "$p/.nightshift/receipts/P02.md")" -eq 1 ]
  [ "$(grep -c '| Tokens |' "$p/.nightshift/receipts/P01.md")" -eq 1 ]
}

@test "a Cursor stop payload is one turn's spend: one reading counts in full, and each turn adds" {
  p="$(new_project usage-cursor-turns)"
  # adapttable 2026-10-10: three turns, each reading lower than the one before.
  lib ns_usage_record "$p/.nightshift" cursor grok-4.7-high stop-payload cursor:c1 0 \
    'input=13024728,cache_read=12736768,output=53439'
  [ "$(lib ns_usage_total "$p/.nightshift")" = 'input=13024728,cache_read=12736768,output=53439' ]
  lib ns_usage_record "$p/.nightshift" cursor '' stop-payload cursor:c1 0 \
    'input=10264429,cache_read=10046976,output=35621'
  lib ns_usage_record "$p/.nightshift" cursor '' stop-payload cursor:c1 0 \
    'input=101606,cache_read=56064,output=1192'
  [ "$(lib ns_usage_total "$p/.nightshift")" = 'input=23390763,cache_read=22839808,output=90252' ]
}

@test "each Cursor generation is its own turn, even when it reads higher than the last" {
  run lib ns_usage_read_cursor '{"conversation_id":"c1","generation_id":"g2","input_tokens":5,"output_tokens":1}'
  [ "$(printf '%s' "$output" | cut -f4)" = g2 ]
  run lib ns_usage_read_cursor "$(cat "$FIX/cursor-stop.json")"
  [ "$(printf '%s' "$output" | cut -f4)" = 0 ]
  p="$(new_project usage-cursor-generations)"
  mkdir -p "$p/.nightshift/usage"
  : >"$p/.nightshift/.shift-armed"
  printf 'c1\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  for payload in \
    '{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"output_tokens":10}' \
    '{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"output_tokens":10}' \
    '{"conversation_id":"c1","generation_id":"g2","input_tokens":800,"output_tokens":20}'; do
    bash -c '. "$1"; . "$2"; ns_pulse_usage "$3" cursor c1 "$4"' _ "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" \
      "$p/.nightshift" "$payload"
  done
  # g1 read twice counts once; g2 reads higher and still counts in full.
  [ "$(lib ns_usage_total "$p/.nightshift")" = 'input=1300,output=30' ]
}

@test "a mixed host list joins each host and model once" {
  p="$BATS_TEST_TMPDIR/host-join"; mkdir -p "$(ns "$p")"
  lib ns_usage_record "$(ns "$p")" claude claude-opus-5-5 transcript-incremental /t/a 10 'input=10,output=5'
  lib ns_usage_record "$(ns "$p")" cursor grok-4.7-medium stop-payload cursor:c1:g1 0 'input=4,output=1'
  lib ns_usage_record "$(ns "$p")" cursor grok-4.7-xhigh-fast stop-payload cursor:c1:g2 0 'input=6,output=2'
  run lib ns_usage_hosts "$(ns "$p")"
  [ "$output" = 'claude claude-opus-5-5; cursor grok-4.7-medium; cursor grok-4.7-xhigh-fast' ]
}

# cursor_turn <project> <payload> — one Cursor turn's reading, delivered the way the pulse gets it.
cursor_turn() {
  bash -c '. "$1"; . "$2"; ns_pulse_usage "$3" cursor c1 "$4"' _ "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" \
    "$1/.nightshift" "$2"
}

# cursor_project <name> <items> — an armed Cursor shift with <items> open boxes, P01 upwards.
cursor_project() {
  local p n
  p="$(new_project "$1")"
  printf '## Items\n' >"$p/.nightshift/punch-list.md"
  for n in $(seq 1 "$2"); do printf -- '- [ ] **P0%s - item %s.**\n' "$n" "$n" >>"$p/.nightshift/punch-list.md"; done
  mkdir -p "$p/.nightshift/usage"
  printf 'c1\n\n\n\ncursor\n' >"$p/.nightshift/.shift-session"
  printf '%s' "$p"
}

# tick_to <project> <count> — tick the first <count> boxes and let the gate catch the marks up.
tick_to() {
  local n
  for n in $(seq 1 "$2"); do sed -i.bak "s/- \[ \] \*\*P0$n /- [x] **P0$n /" "$1/.nightshift/punch-list.md"; done
  rm -f "$1/.nightshift/punch-list.md.bak"
  core ns_gate_usage_sync "$1/.nightshift" "$1" "$1/.nightshift/punch-list.md" "$2"
}

@test "items ticked inside one Cursor turn share the turn's reading, and say so" {
  p="$(cursor_project usage-cursor-shared-turn 3)"
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"cache_read_tokens":100,"output_tokens":10}'
  # P01 and P02 both tick inside the next turn, before its reading arrives at the turn's end.
  tick_to "$p" 2
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g2","input_tokens":800,"cache_read_tokens":4000,"output_tokens":20}'
  r1="$p/.nightshift/receipts/P01.md"
  r2="$p/.nightshift/receipts/P02.md"
  # P01's span carried the first turn, its own; the second is shared and adds nothing to either item.
  grep -qF '| input | 500 + not attributable |' "$r1"
  grep -qF -- '- input 800 · cache read 4.0k · output 20 across items P01, P02, not split by item.' "$r1"
  grep -qF '**Tokens:** not attributable to this item' "$r2"
  run grep -qF '| Tokens | Amount |' "$r2"
  [ "$status" -ne 0 ]
  grep -qF -- '- input 800 · cache read 4.0k · output 20 across items P01, P02, not split by item.' "$r2"
  run grep -qF "| input | 0 |" "$r2"
  [ "$status" -ne 0 ]
  # Read again at the same turn's end, the turn is rewritten, never stacked.
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g2","input_tokens":800,"cache_read_tokens":4000,"output_tokens":20}'
  [ "$(grep -c 'across items P01, P02' "$r2")" = 1 ]
  [ "$(grep -c '^<!-- shared ' "$r2")" = 1 ]
  # The shift total and the receipts index both count the shared turn once.
  [ "$(lib ns_usage_total "$p/.nightshift")" = 'input=1300,cache_read=4100,output=30' ]
  grep -qF '| **Totals** |  |  | **input 1.3k · cache_write unavailable · cache_read 4.1k · output 30 · reasoning unavailable** |' \
    "$p/.nightshift/receipts/README.md"
  grep -qF '| P02 | ticked | main worker | **input not attributable · cache_write unavailable · cache_read not attributable · output not attributable · reasoning unavailable** |' \
    "$p/.nightshift/receipts/README.md"
}

@test "one Cursor turn across items 2 to 5 is one shared reading on each of their receipts" {
  p="$(cursor_project usage-cursor-span 6)"
  # Item 1 is worked and ticked alone inside the first turn.
  lib ns_usage_mark_arm "$p/.nightshift"
  lib ns_usage_set_active "$p/.nightshift" P01
  tick_to "$p" 1
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g1","input_tokens":1000,"output_tokens":5}'
  # The second turn ticks items 2 to 4 and ends with item 5 still being worked.
  lib ns_usage_set_active "$p/.nightshift" P02
  tick_to "$p" 4
  lib ns_usage_set_active "$p/.nightshift" P05
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g2","input_tokens":15900000,"cache_read_tokens":15000000,"output_tokens":60200}'
  # Item 5 ticks after the turn's reading arrived, and the reading still reaches it.
  tick_to "$p" 5
  grep -qF '| input | 1.0k |' "$p/.nightshift/receipts/P01.md"
  run grep -qF 'not attributable' "$p/.nightshift/receipts/P01.md"
  [ "$status" -ne 0 ]
  for n in 2 3 4 5; do
    r="$p/.nightshift/receipts/P0$n.md"
    grep -qF -- '- input 15.9M · cache read 15.0M · output 60.2k across items P02, P03, P04, P05, not split by item.' "$r"
    grep -qF '**Tokens:** not attributable to this item' "$r"
    grep -qF '<!-- tokens - - - - - -->' "$r"
  done
  # Counted once in the index, not once per item.
  grep -qF '| **Totals** |  |  | **input 15.9M · cache_write unavailable · cache_read 15.0M · output 60.2k · reasoning unavailable** |' \
    "$p/.nightshift/receipts/README.md"
}

@test "a Cursor turn that reports no usage leaves its item unavailable, never zero" {
  p="$(cursor_project usage-cursor-none 2)"
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g1","input_tokens":300,"output_tokens":3}'
  tick_to "$p" 1
  lib ns_usage_set_active "$p/.nightshift" P02
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g2","status":"completed"}'
  tick_to "$p" 2
  r="$p/.nightshift/receipts/P02.md"
  grep -qF '**Tokens:** unavailable' "$r"
  run grep -qF '| Tokens | Amount |' "$r"
  [ "$status" -ne 0 ]
  grep -qF '<!-- tokens - - - - - -->' "$r"
  run grep -qE '\| (input|output) \| 0 \|' "$r"
  [ "$status" -ne 0 ]
  grep -qF '| P02 | ticked | main worker | **unavailable** |' "$p/.nightshift/receipts/README.md"
  grep -qF '| P01 | ticked | main worker | **input 300 · cache_write unavailable · cache_read unavailable · output 3 · reasoning unavailable** |' \
    "$p/.nightshift/receipts/README.md"
}

@test "a Cursor turn that reports zero reads zero" {
  p="$(cursor_project usage-cursor-zero 1)"
  lib ns_usage_mark_arm "$p/.nightshift"
  lib ns_usage_set_active "$p/.nightshift" P01
  cursor_turn "$p" '{"conversation_id":"c1","generation_id":"g1","input_tokens":0,"output_tokens":0}'
  tick_to "$p" 1
  r="$p/.nightshift/receipts/P01.md"
  grep -qF '| input | 0 |' "$r"
  grep -qF '| output | 0 |' "$r"
  grep -qF '<!-- tokens 0 - - 0 - -->' "$r"
}

# cursor_worker_log <project> <file> — the stream a finished Cursor worker left.
cursor_worker_read() {
  bash -c '. "$1"; . "$2"; ns_host_call cursor host_worker_usage "$3" "$4"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$1" "$2"
}

@test "a Cursor worker is started in stream-json and its chat is the session" {
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  printf '#!/bin/sh\nif [ "$1" = create-chat ]; then echo chat-77; exit 0; fi\nexit 0\n' >"$bin/agent"
  chmod +x "$bin/agent"
  p="$(cursor_project usage-cursor-argv 1)"
  run env PATH="$bin:$PATH" bash -c '. "$1"; ns_host_call cursor host_worker_command "$2" host-default "$3" prompt; printf "%s\n" "${NS_WORKER_ARGV[*]}"; printf "session=%s\n" "$NS_WORKER_SESSION"' _ \
    "$LIB" "$p/.nightshift" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = "agent --resume=chat-77 -p --workspace $p --output-format stream-json prompt"$'\n'"session=chat-77" ]
}

@test "a Cursor worker's result records its model and its exact tokens" {
  p="$(cursor_project usage-cursor-worker 1)"
  printf 'w1\n' >"$p/.nightshift/.shift-worker"
  cat >"$p/worker.log" <<'EOF'
{"type":"system","subtype":"init","model":"composer-2","model_id":"composer-2"}
{"type":"result","usage":{"inputTokens":120,"outputTokens":34,"cacheReadTokens":500,"cacheWriteTokens":80,"reasoningTokens":12}}
EOF
  lib ns_usage_mark_arm "$p/.nightshift"
  lib ns_usage_set_active "$p/.nightshift" P01
  tick_to "$p" 1
  cursor_worker_read "$p/.nightshift" "$p/worker.log"
  r="$p/.nightshift/receipts/P01.md"
  grep -qF '<!-- tokens 120 80 500 34 12 -->' "$r"
  grep -qF '| input | 120 |' "$r"
  grep -qF '| cache write | 80 |' "$r"
  grep -qF '| cache read | 500 |' "$r"
  grep -qF '| output | 34 |' "$r"
  grep -qF '| reasoning | 12 |' "$r"
  grep -qF 'cursor · composer-2' "$r"
  grep -qF '| P01 | ticked | main worker · composer-2 | **input 120 · cache_write 80 · cache_read 500 · output 34 · reasoning 12** |' \
    "$p/.nightshift/receipts/README.md"
  svg="$p/.nightshift/receipts/timeline.svg"
  [ -s "$svg" ]
  grep -qF 'composer-2' "$svg"
  grep -qF '700 in' "$svg"
  grep -qF '34 out' "$svg"
  run grep -qF '| reasoning | 0 |' "$r"
  [ "$status" -ne 0 ]
}

@test "a Cursor worker that stops before a result keeps its model and leaves tokens unavailable" {
  p="$(cursor_project usage-cursor-worker-stopped 1)"
  printf 'w1\n' >"$p/.nightshift/.shift-worker"
  printf '%s\n' '{"type":"system","subtype":"init","model":"Grok 4.7 256K Extra High"}' >"$p/worker.log"
  lib ns_usage_mark_arm "$p/.nightshift"
  lib ns_usage_set_active "$p/.nightshift" P01
  cursor_worker_read "$p/.nightshift" "$p/worker.log"
  tick_to "$p" 1
  r="$p/.nightshift/receipts/P01.md"
  grep -qF '**Tokens:** unavailable' "$r"
  grep -qF 'cursor · Grok-4.7-256K-Extra-High' "$r"
  grep -qF '<!-- tokens - - - - - -->' "$r"
  run grep -qE '\| (input|output|reasoning) \| 0 \|' "$r"
  [ "$status" -ne 0 ]
  grep -qF '| P01 | ticked | main worker · Grok-4.7-256K-Extra-High | **unavailable** |' "$p/.nightshift/receipts/README.md"
  grep -qF 'Grok-4.7-256K-Extra-High' "$p/.nightshift/receipts/README.md"
}

@test "a Cursor worker that exits at once still reads as text" {
  p="$BATS_TEST_TMPDIR/cursor-text"
  mkdir -p "$p"
  cat >"$p/trust.log" <<'EOF'
{"type":"result","result":"Workspace Trust Required\nPass --trust if you trust this directory"}
EOF
  printf '%s\n' 'Error: not logged in' >"$p/plain.log"
  printf '%s\n' '{"type":"system","subtype":"init","model":"composer-2"}' >"$p/init.log"
  [ "$(lib ns_worker_cli_text "$p/trust.log")" = 'Workspace Trust Required Pass --trust if you trust this directory' ]
  [ "$(lib ns_worker_cli_text "$p/plain.log")" = 'Error: not logged in' ]
  [ "$(lib ns_worker_cli_text "$p/init.log")" = 'it printed nothing' ]
}

@test "a pulse that cannot take the site lock leaves the marks to the holder" {
  p="$(cursor_project usage-marks-lock 1)"
  lib ns_usage_mark_arm "$p/.nightshift"
  sed -i.bak 's/- \[ \] \*\*P01 /- [x] **P01 /' "$p/.nightshift/punch-list.md"
  lock="$(lib ns_layout_path "$p/.nightshift" lock)"
  mkdir -p "$lock"
  printf '%s' "$$" >"$lock/pid"
  marks() {
    bash -c '. "$1"; . "$2"; ns_pulse_marks "$3" "$4" c1' _ "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" \
      "$p/.nightshift" "$p"
  }
  marks
  [ "$(cut -f2 "$p/.nightshift/usage/marks.tsv" | paste -sd' ' -)" = arm ]
  rm -rf "$lock"
  marks
  marks
  [ "$(cut -f2 "$p/.nightshift/usage/marks.tsv" | paste -sd' ' -)" = 'arm P01' ]
  [ ! -e "$lock" ]
}

@test "a dimension the host does not report reads unavailable, never zero" {
  p="$(new_project usage-partial)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  # Cursor reports no reasoning at all.
  lib ns_usage_record "$p/.nightshift" cursor cursor-model stop-payload cursor:c1 0 \
    'input=120,cache_write=40,cache_read=900,output=30'
  lib ns_usage_record "$p/.nightshift" cursor cursor-model stop-payload cursor:c1 0 \
    'input=200,cache_write=60,cache_read=1500,output=44'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  grep -qF '**Tokens:** unavailable' "$p/.nightshift/receipts/P01.md"
  run grep -qF '| reasoning | 0 |' "$p/.nightshift/receipts/P01.md"
  [ "$status" -ne 0 ]
}

# receipts_policy <project> <receipts-json> — set through the policy the shift was composed with,
# which is where the receipts settings are fixed.
receipts_policy() {
  jq -n --argjson r "$2" '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",receipts:$r}' \
    >"$1/.nightshift/shift-policy.json"
}

# ticked_under <name> <receipts-json> — P01 ticked after one reading, under that policy.
ticked_under() {
  local p
  p="$(new_project "$1")"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  receipts_policy "$p" "$2"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 'input=4,output=2'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1
  printf '%s' "$p"
}

@test "usage off with duration on writes the Time table and says the tokens are off" {
  p="$(ticked_under usage-off '{"usage":"off"}')"
  rec="$p/.nightshift/receipts/P01.md"
  grep -qxF '**Tokens:** off' "$rec"
  ! grep -qF '| Tokens |' "$rec" || false
  grep -qF '| Time |' "$rec"
  grep -F '| P01 | ticked |' "$p/.nightshift/receipts/README.md" | grep -qF '| **off** | **'
}

@test "duration off with usage on writes the Tokens table and says the time is off" {
  p="$(ticked_under duration-off '{"duration":"off"}')"
  rec="$p/.nightshift/receipts/P01.md"
  grep -qF '| input | 4 |' "$rec"
  grep -qxF '**Time:** off' "$rec"
  ! grep -qF '| Time |' "$rec" || false
  grep -F '| P01 | ticked |' "$p/.nightshift/receipts/README.md" | grep -qF '| **off** | ['
}

@test "with usage and duration both off the tick still lands and neither table is written" {
  p="$(ticked_under both-off '{"usage":"off","duration":"off"}')"
  rec="$p/.nightshift/receipts/P01.md"
  [ "$(cut -f2,4 "$p/.nightshift/usage/marks.tsv" | tr '\t' ':' | paste -sd'|' -)" = 'arm:|P01:tick' ]
  grep -qxF '**Tokens:** off' "$rec"
  grep -qxF '**Time:** off' "$rec"
  ! grep -qF '| Tokens |' "$rec" || false
  ! grep -qF '| Time |' "$rec" || false
  grep -qF '| off | off | off | ticked |' "$rec"
  grep -qxF '| **Totals** |  |  | **off** | **off** |  |' "$p/.nightshift/receipts/README.md"
}

# The cadence is the runtime's arithmetic against the same marks and the same counter. None of it
# waits: the marks are written directly, so a twenty-minute window is tested in milliseconds.

# mark_at <ns> <epoch> <label> <total> — a mark as if it had been written then.
mark_at() {
  mkdir -p "$1/usage"
  printf '%s\t%s\t%s\n' "$2" "$3" "$4" >>"$1/usage/marks.tsv"
}

@test "the time cadence fires when the clock has moved, and not before" {
  p="$(new_project cadence-time)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  now="$(date +%s)"
  mark_at "$p/.nightshift" "$((now - 60))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]

  rm -f "$p/.nightshift/usage/marks.tsv"
  mark_at "$p/.nightshift" "$((now - 25 * 60))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]
}

@test "the token cadence fires on the counter, not on the clock" {
  p="$(new_project cadence-tokens)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{progressMode:"tokens",progressTokens:1000,progressMinutes:20}}' \
    >"$p/.nightshift/shift-policy.json"
  now="$(date +%s)"
  mark_at "$p/.nightshift" "$((now - 60))" arm ''
  lib ns_usage_record "$p/.nightshift" claude m transcript-incremental /t/a 1 'input=100,output=50'
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]

  lib ns_usage_record "$p/.nightshift" claude m transcript-incremental /t/a 2 'input=800,output=200'
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]
}

@test "completion-only never falls due" {
  p="$(new_project cadence-completion)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{progressMode:"completion-only"}}' >"$p/.nightshift/shift-policy.json"
  mark_at "$p/.nightshift" "$(( $(date +%s) - 90 * 60 ))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]
}

@test "usage off leaves the time cadence firing after progressMinutes" {
  p="$(new_project cadence-usage-off-time)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  receipts_policy "$p" '{"usage":"off","progressMode":"time","progressMinutes":20}'
  now="$(date +%s)"
  mark_at "$p/.nightshift" "$((now - 60))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]
  rm -f "$p/.nightshift/usage/marks.tsv"
  mark_at "$p/.nightshift" "$((now - 25 * 60))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]
}

@test "usage off turns a token cadence into the time cadence" {
  p="$(new_project cadence-usage-off-tokens)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  receipts_policy "$p" '{"usage":"off","progressMode":"tokens","progressTokens":1000,"progressMinutes":20}'
  now="$(date +%s)"
  mark_at "$p/.nightshift" "$((now - 60))" arm ''
  # A reading past the token threshold does not count once the owner turned token usage off.
  lib ns_usage_record "$p/.nightshift" claude m transcript-incremental /t/a 1 'input=5000,output=500'
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]
  rm -f "$p/.nightshift/usage/marks.tsv"
  mark_at "$p/.nightshift" "$((now - 25 * 60))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]
}

@test "a token cadence with no counter to read falls back to the clock" {
  p="$(new_project cadence-fallback)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{progressMode:"tokens",progressTokens:1000,progressMinutes:20}}' \
    >"$p/.nightshift/shift-policy.json"
  # No readings at all: the host reported nothing usable.
  mark_at "$p/.nightshift" "$(( $(date +%s) - 25 * 60 ))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]
}

@test "refreshing the item's section restarts the window" {
  p="$(new_project cadence-window)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/receipts"
  printf '# P01\n\nWhere it has got to.\n' >"$p/.nightshift/receipts/P01.md"
  mark_at "$p/.nightshift" "$(( $(date +%s) - 25 * 60 ))" arm ''
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -eq 0 ]

  # The model refreshes the paragraph. The window starts again from that moment, and nothing had
  # to tell the runtime it happened.
  printf '# P01\n\nWhere it has got to, updated.\n' >"$p/.nightshift/receipts/P01.md"
  run lib ns_usage_progress_due "$p" P01
  [ "$status" -ne 0 ]
}

@test "a long idle stretch is one overdue notice, not one per minute" {
  p="$(new_project cadence-once)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  : >"$p/.nightshift/.shift-armed"
  mark_at "$p/.nightshift" "$(( $(date +%s) - 90 * 60 ))" arm ''

  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 'receipts: progress update due for P01 — refresh the progress paragraph in .nightshift/receipts/P01.md: where it stands, what is left.' ]
  [ -f "$p/.nightshift/.receipt-due" ]

  # The same notice stands rather than being written afresh: the marker is what a revived session
  # or a dropped hook output finds at the next pulse.
  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$p"
  [ "$output" = 'receipts: progress update due for P01 — refresh the progress paragraph in .nightshift/receipts/P01.md: where it stands, what is left.' ]
}

@test "refreshing the receipt answers the standing notice" {
  p="$(new_project cadence-answered)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$p/.nightshift/punch-list.md"
  : >"$p/.nightshift/.shift-armed"
  mkdir -p "$p/.nightshift/receipts"
  printf '# P01\n\nWhere it has got to.\n' >"$p/.nightshift/receipts/P01.md"
  mark_at "$p/.nightshift" "$(( $(date +%s) - 25 * 60 ))" arm ''

  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$p"
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/.receipt-due" ]

  printf '# P01\n\nWhere it has got to, updated.\n' >"$p/.nightshift/receipts/P01.md"
  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$p"
  [ "$status" -ne 0 ]
  [ -z "$output" ]
  [ ! -f "$p/.nightshift/.receipt-due" ]
}

@test "the notice reaches the model in each host's own context field" {
  context() { # <host> <line>
    bash -c '. "$1/lib/lib.sh"; . "$1/hosts/$2.sh"; . "$1/hooks/shared/hook-io.sh"; ns_hook_emit_context PostToolUse "$3"' \
      _ "$BATS_TEST_DIRNAME/../plugins/nightshift" "$1" "$2"
  }
  run context claude "report: progress update due for P01"
  printf '%s' "$output" | jq -e '.hookSpecificOutput.additionalContext == "report: progress update due for P01"' >/dev/null
  run context codex "report: progress update due for P01"
  printf '%s' "$output" | jq -e '.hookSpecificOutput.hookEventName == "PostToolUse"' >/dev/null

  run context cursor "report: progress update due for P01"
  printf '%s' "$output" | jq -e '.additional_context == "report: progress update due for P01"' >/dev/null

  # An ordinary pulse says nothing at all.
  run context claude ""
  [ -z "$output" ]
}

@test "a gap the runtime knows was not work is listed and subtracted from working time" {
  p="$(new_project paused-gap)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  now="$(date +%s)"
  mark_at "$p/.nightshift" "$((now - 3600))" arm ''
  # The session died half an hour in and was revived twenty minutes later.
  mkdir -p "$p/.nightshift/usage"
  printf '%s\t%s\n' "$((now - 1800))" "the session ended and the shift was revived" \
    >"$p/.nightshift/usage/pauses.tsv"
  lib ns_usage_record "$p/.nightshift" claude m transcript-incremental /t/a 1 'input=5,output=1'
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1

  grep -qF 'paused' "$p/.nightshift/receipts/P01.md"
  grep -qF 'the session ended and the shift was revived' "$p/.nightshift/receipts/P01.md"
  # Working time is the wall clock minus the recorded gap; both figures stay on the table.
  grep -qF '| working | 30m 0s |' "$p/.nightshift/receipts/P01.md"
  grep -qF '| wall | 1h 0m |' "$p/.nightshift/receipts/P01.md"
  # The gap closes at the reading the tick took, which the runtime stamps itself; a busy machine can
  # take that reading a second or two after `now`. The expected pause comes from that stamp.
  read_at="$(awk -F '\t' '$2 == "P01" { print $1 }' "$p/.nightshift/usage/marks.tsv")"
  gap=$((read_at - (now - 1800)))
  grep -qF "| paused | $((gap / 60))m $((gap % 60))s (the session ended and the shift was revived) |" \
    "$p/.nightshift/receipts/P01.md"
}

@test "Windows reads the same fixtures to the same bytes" {
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  module="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1"
  for pair in "claude-multiline.jsonl Read-NSUsageClaude" "claude-truncated.jsonl Read-NSUsageClaude" \
    "codex-rollout.jsonl Read-NSUsageCodex" "codex-revived.jsonl Read-NSUsageCodex" \
    "codex-turn-model.jsonl Read-NSUsageCodex"; do
    set -- $pair
    case "$2" in
      Read-NSUsageClaude) posix="$(lib ns_usage_read_claude "$FIX/$1")" ;;
      *) posix="$(lib ns_usage_read_codex "$FIX/$1")" || posix="" ;;
    esac
    run pwsh -NoProfile -NonInteractive -Command \
      "Import-Module '$module' -Force -DisableNameChecking; \$r = $2 '$FIX/$1'; if (\$null -ne \$r) { Write-Output \$r }"
    [ "$status" -eq 0 ]
    [ "$output" = "$posix" ] || { echo "$1: posix [$posix] windows [$output]"; return 1; }
  done

  # And the overlap sentence, which the report carries verbatim on either half.
  for host in claude codex cursor; do
    run pwsh -NoProfile -NonInteractive -Command \
      "Import-Module '$module' -Force -DisableNameChecking; Get-NSUsageOverlap '$host'"
    [ "$output" = "$(lib ns_usage_overlap "$host")" ] || { echo "$host overlap differs"; return 1; }
  done
}

@test "a subagent's usage is its own segment, not the parent's" {
  # A Task-spawned agent writes beside the session file. Its tokens are real spend and belong to
  # the shift; counting them inside the parent's counter would make a revived child that replays
  # history look like new work.
  p="$BATS_TEST_TMPDIR/subagent"
  mkdir -p "$p/.nightshift" "$p/proj/sess/subagents"
  cp "$FIX/claude-multiline.jsonl" "$p/proj/sess.jsonl"
  cp "$FIX/claude-subagent.jsonl" "$p/proj/sess/subagents/agent-1.jsonl"

  run lib ns_usage_subagents "$p/proj/sess.jsonl"
  [ "$status" -eq 0 ]
  [ "$output" = "$p/proj/sess/subagents/agent-1.jsonl" ]

  run lib ns_usage_read_claude "$p/proj/sess/subagents/agent-1.jsonl"
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=9,cache_write=0,cache_read=300,output=6,reasoning=3' ]

  # A session with no children says so rather than failing loudly.
  run lib ns_usage_subagents "$FIX/claude-multiline.jsonl"
  [ "$status" -ne 0 ]
}

@test "a transcript that is not JSON yields nothing, not a number" {
  run lib ns_usage_read_claude "$FIX/claude-malformed.jsonl"
  [ "$status" -eq 0 ]
  [ "$(printf '%s' "$output" | cut -f4)" = 0 ]
  [ "$(printf '%s' "$output" | cut -f1)" = 'input=0,cache_write=0,cache_read=0,output=0,reasoning=0' ]
}

@test "a revived Codex segment counts only what it spent, not the history it replays" {
  # The second rollout starts its own counter. Adding the two cumulative totals would bill the
  # shift for the parent's whole history a second time.
  p="$BATS_TEST_TMPDIR/codex-revived"; mkdir -p "$(ns "$p")"
  lib ns_usage_mark_arm "$(ns "$p")"
  first="$(lib ns_usage_read_codex "$FIX/codex-rollout.jsonl")"
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/first 0 "$(printf '%s' "$first" | cut -f1)"
  second="$(lib ns_usage_read_codex "$FIX/codex-revived.jsonl")"
  lib ns_usage_record "$(ns "$p")" codex gpt-x rollout /r/second 0 "$(printf '%s' "$second" | cut -f1)"

  run lib ns_usage_total "$(ns "$p")"
  # Neither rollout advanced past its own first reading, so the shift is billed for nothing —
  # rather than for the 1,300 and 40 those counters happened to start at.
  [ "$output" = 'input=0,cache_write=0,cache_read=0,output=0,reasoning=0' ]
  run lib ns_usage_segments "$(ns "$p")"
  [ "$output" = 2 ]
}

@test "a disabled report with an enabled handoff, and the reverse" {
  p="$(new_project usage-report-off)"
  printf '## Items\n- [x] **P01 - first.**\n- [ ] **P02 - open.**\n' >"$p/.nightshift/punch-list.md"
  : >"$p/.nightshift/.shift-armed"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{enabled:false},handoff:{enabled:true}}' >"$p/.nightshift/shift-policy.json"
  # Reporting is off, so no notice is ever due — the handoff is a separate page and unaffected.
  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$p"
  [ "$status" -ne 0 ]
  run lib ns_handoff_enabled "$p"
  [ "$status" -eq 0 ]

  # And the reverse: the report stands while the owner wants no morning page.
  q="$(new_project usage-handoff-off)"
  printf '## Items\n- [ ] **P01 - open.**\n' >"$q/.nightshift/punch-list.md"
  : >"$q/.nightshift/.shift-armed"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{enabled:true},handoff:{enabled:false}}' >"$q/.nightshift/shift-policy.json"
  mark_at "$q/.nightshift" "$(( $(date +%s) - 25 * 60 ))" arm ''
  run bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ \
    "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" "$q"
  [ "$status" -eq 0 ]
  run lib ns_handoff_enabled "$q"
  [ "$status" -ne 0 ]
}

# ---------------------------------------------------------------------------------------------
# A mark is taken when the work finishes, not when the session tries to stop.
#
# The gate marks on a stop attempt, so two items ticked between stops both got the reading taken at
# the stop: the first was billed everything since the previous mark and the second nothing. The
# pulse fires on the PostToolUse of the edit that ticks the box, so a mark taken there carries the
# reading at that moment. These drive the hooks as processes, because that is the only way the
# ordering is real.

RUN="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/run.sh"

# three_open <name> — an armed workspace with three open items and an empty transcript.
three_open() {
  local p
  p="$(new_project "$1")"
  printf '# Punch list\n\n## Items\n\n- [ ] **A1 — one.**\n- [ ] **A2 — two.**\n- [ ] **A3 — three.**\n' \
    >"$p/.nightshift/punch-list.md"
  : >"$p/.nightshift/.shift-armed"
  printf 'sess-marks\n' >"$p/.nightshift/.shift-session"
  : >"$p/transcript.jsonl"
  printf '%s' "$p"
}

tick() { sed -i.bak "s/- \[ \] \*\*$2/- [x] **$2/" "$1/.nightshift/punch-list.md"; rm -f "$1/.nightshift/punch-list.md.bak"; }
grow() { cat "$FIX/claude-multiline.jsonl" >>"$1/transcript.jsonl"; }
fire() {
  run env CLAUDE_PROJECT_DIR="$1" bash "$RUN" claude pulse <<<"$(printf '{"session_id":"sess-marks","transcript_path":"%s/transcript.jsonl","cwd":"%s","tool_name":"Edit","tool_input":{}}' "$1" "$1")"
  [ "$status" -eq 0 ]
}
marks() { cat "$1/.nightshift/usage/marks.tsv"; }

@test "an item ticked in its own turn is marked with the reading from that turn" {
  p="$(three_open marks-at-tick)"
  grow "$p"; fire "$p"                     # arm, and a first reading
  tick "$p" A1; grow "$p"; fire "$p"       # A1 finishes here
  tick "$p" A2; tick "$p" A3; grow "$p"; fire "$p"

  [ "$(marks "$p" | wc -l | tr -d ' ')" -eq 4 ]
  [ "$(marks "$p" | sed -n '2p' | cut -f2)" = A1 ]
  # The point of the change: A1 does not carry the total that A2 does.
  a1="$(marks "$p" | sed -n '2p' | cut -f3)"
  a2="$(marks "$p" | sed -n '3p' | cut -f3)"
  [ -n "$a1" ] && [ "$a1" != "$a2" ] || { echo "A1=$a1 A2=$a2"; return 1; }
}

@test "two items ticked in one turn share that turn's reading, and the report says so" {
  # Not a defect and not hidden: one pulse, one reading. The alternative would be inventing a split.
  p="$(three_open marks-same-turn)"
  grow "$p"; fire "$p"
  tick "$p" A1; tick "$p" A2; grow "$p"; fire "$p"
  [ "$(marks "$p" | sed -n '2p' | cut -f3)" = "$(marks "$p" | sed -n '3p' | cut -f3)" ]
}

@test "the gate still catches up when no pulse ever fired" {
  p="$(three_open marks-catchup)"
  tick "$p" A1; tick "$p" A2; tick "$p" A3
  cp "$FIX/claude-multiline.jsonl" "$p/transcript.jsonl"
  run env CLAUDE_PROJECT_DIR="$p" bash "$RUN" claude clock-out-gate <<<"$(printf '{"session_id":"sess-marks","transcript_path":"%s/transcript.jsonl","cwd":"%s","hook_event_name":"Stop"}' "$p" "$p")"
  [ "$(marks "$p" | wc -l | tr -d ' ')" -eq 4 ]
}

# ---------------------------------------------------------------------------------------------
# The shift starts where the transcript already stood.
#
# A conversation sets the night up before Start ever arms, and it writes to the same transcript the
# incremental reader is about to open. That reader begins at byte 0 for a file it has not seen, so
# every response spent planning the shift was billed to item one. The arm mark now stamps the
# transcript at its current size, and reading begins there.

@test "spend from before the shift armed is not billed to the first item" {
  p="$(three_open preshift-baseline)"
  cat "$FIX/claude-preshift.jsonl" >"$p/transcript.jsonl"
  before="$(wc -c <"$p/transcript.jsonl" | tr -d ' ')"
  fire "$p"

  # Arming records where the file already stood, and charges nothing for it.
  seg="$p/.nightshift/usage/segments.tsv"
  [ "$(cut -f5 "$seg")" = "$before" ]
  [ -z "$(cut -f7 "$seg")" ]

  # Only what arrives afterwards is the shift's.
  cat "$FIX/claude-multiline.jsonl" >>"$p/transcript.jsonl"
  fire "$p"
  [ "$(cut -f7 "$seg")" = 'input=17,cache_write=100,cache_read=3000,output=16,reasoning=6' ]
}

@test "a transcript first seen mid-shift is read from its beginning" {
  # Nothing in it predates the shift, so there is no baseline to skip.
  p="$(three_open preshift-latecomer)"
  : >"$p/transcript.jsonl"
  fire "$p"
  cat "$FIX/claude-multiline.jsonl" >>"$p/transcript.jsonl"
  fire "$p"
  [ "$(cut -f7 "$p/.nightshift/usage/segments.tsv")" = 'input=17,cache_write=100,cache_read=3000,output=16,reasoning=6' ]
}

# ---------------------------------------------------------------------------------------------
# Deduplication has to survive the read boundary as well as the read.
#
# One response is written as several lines carrying the same identity. A read that ends between
# them leaves the rest for next time, still carrying that identity, and counting it again bills the
# response twice. The reader hands back the last identity it counted and takes it on the next call.

@test "a response split across two reads is counted once" {
  p="$(new_project usage-carry)"
  cp "$FIX/claude-multiline.jsonl" "$p/whole.jsonl"
  head -3 "$FIX/claude-multiline.jsonl" >"$p/part.jsonl"

  # Cut inside req_a, which spans three lines.
  first="$(lib ns_usage_read_claude "$p/part.jsonl" 0 '')"
  [ "$(printf '%s' "$first" | cut -f5)" = req_a ]

  offset="$(printf '%s' "$first" | cut -f2)"
  carry="$(printf '%s' "$first" | cut -f5)"
  second="$(lib ns_usage_read_claude "$p/whole.jsonl" "$offset" "$carry")"

  # The two reads together must equal one read of the whole file, exactly.
  whole="$(lib ns_usage_read_claude "$p/whole.jsonl" 0 '')"
  sum="$(lib ns_usage_add "$(printf '%s' "$first" | cut -f1)" "$(printf '%s' "$second" | cut -f1)")"
  [ "$sum" = "$(printf '%s' "$whole" | cut -f1)" ] \
    || { echo "split=$sum whole=$(printf '%s' "$whole" | cut -f1)"; return 1; }
}

@test "without the carried identity the straddling response is billed twice" {
  # The defect this closes, stated as a measurement rather than a description.
  p="$(new_project usage-carry-absent)"
  cp "$FIX/claude-multiline.jsonl" "$p/whole.jsonl"
  head -3 "$FIX/claude-multiline.jsonl" >"$p/part.jsonl"
  first="$(lib ns_usage_read_claude "$p/part.jsonl" 0 '')"
  offset="$(printf '%s' "$first" | cut -f2)"
  naive="$(lib ns_usage_read_claude "$p/whole.jsonl" "$offset" '')"
  carried="$(lib ns_usage_read_claude "$p/whole.jsonl" "$offset" req_a)"
  [ "$(printf '%s' "$naive" | cut -f1)" != "$(printf '%s' "$carried" | cut -f1)" ]
}

@test "a transcript that shrank drops its carried identity with its offset" {
  # The identity describes a file that is no longer there, so keeping it could skip a real response.
  p="$(new_project usage-carry-shrank)"
  cp "$FIX/claude-multiline.jsonl" "$p/t.jsonl"
  size="$(wc -c <"$p/t.jsonl" | tr -d ' ')"
  head -1 "$FIX/claude-multiline.jsonl" >"$p/t.jsonl"
  run lib ns_usage_read_claude "$p/t.jsonl" "$size" req_a
  [ "$status" -eq 0 ]
}

# ---------------------------------------------------------------------------------------------
# One shift's accounting does not become the next shift's.
#
# `usage/` holds the offsets a shift reached, the marks it took and the totals it accumulated. Left
# in place it made the next shift open transcripts where the last one stopped and add to its totals,
# so two nights became one number nobody could separate. The Start preflight renames it aside when
# it clears the other leftovers, and Archive files what it renamed.

@test "a finished shift's accounting is retired, not carried into the next one" {
  p="$(three_open usage-retire)"
  cp "$FIX/claude-multiline.jsonl" "$p/transcript.jsonl"
  fire "$p"
  cat "$FIX/claude-multiline.jsonl" >>"$p/transcript.jsonl"
  fire "$p"
  first="$(cut -f7 "$p/.nightshift/usage/segments.tsv")"
  [ -n "$first" ]

  # The shift ends and the next one clears the leftovers.
  printf 'shiftId=aaaa1111bbbb2222\n' >"$p/.nightshift/.ended"
  run lib ns_usage_retire "$p/.nightshift" aaaa1111bbbb2222
  [ "$status" -eq 0 ]
  [ -d "$p/.nightshift/usage-aaaa1111bbbb2222" ]
  [ ! -d "$p/.nightshift/usage" ]

  # The second shift starts clean and bills only what it spends. Its first pulse re-arms and
  # stamps the baseline where the transcript now stands, so what came before is not its spend.
  rm -f "$p/.nightshift/.ended"
  fire "$p"
  cat "$FIX/claude-multiline.jsonl" >>"$p/transcript.jsonl"
  fire "$p"
  second="$(cut -f7 "$p/.nightshift/usage/segments.tsv")"
  [ "$second" = 'input=17,cache_write=100,cache_read=3000,output=16,reasoning=6' ] \
    || { echo "second shift billed $second"; return 1; }
  # And the first shift's record still says what it said.
  [ "$(cut -f7 "$p/.nightshift/usage-aaaa1111bbbb2222/segments.tsv")" = "$first" ]
}

@test "an open item keeps its spend across Reset and Start, in the receipt and the index" {
  p="$(new_project usage-reset-flow)"
  printf '## Items\n- [ ] **P01 - first.**\n' >"$p/.nightshift/punch-list.md"
  lib ns_usage_mark "$p/.nightshift" arm
  lib ns_usage_set_active "$p/.nightshift" P01
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 'input=30,output=3'

  bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/reset-shift.sh" --project "$p" >/dev/null
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/start-preflight.sh" --project "$p" --host claude
  [ "$status" -eq 0 ]
  : >"$p/.nightshift/.shift-armed"

  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/b 10 'input=10,output=1'
  printf '## Items\n- [x] **P01 - first.**\n' >"$p/.nightshift/punch-list.md"
  core ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 1

  grep -qF '| input | 40 |' "$p/.nightshift/receipts/P01.md"
  grep -qF '| output | 4 |' "$p/.nightshift/receipts/P01.md"
  grep -F '| P01 | ticked |' "$p/.nightshift/receipts/README.md" | grep -qF 'input 40 '
}

@test "retiring twice under one id keeps both records" {
  p="$(three_open usage-retire-twice)"
  cp "$FIX/claude-multiline.jsonl" "$p/transcript.jsonl"
  fire "$p"
  run lib ns_usage_retire "$p/.nightshift" dup
  [ "$status" -eq 0 ]
  fire "$p"
  run lib ns_usage_retire "$p/.nightshift" dup
  [ "$status" -eq 0 ]
  # Neither night's readings were written over the other's.
  [ "$(find "$p/.nightshift" -maxdepth 1 -name 'usage-dup*' -type d | wc -l | tr -d ' ')" -eq 2 ]
}

@test "readings set aside without a shift id are named by the UTC clock" {
  p="$(three_open usage-retire-utc)"
  mkdir -p "$p/.nightshift/usage"
  printf '1\tarm\n' >"$p/.nightshift/usage/marks.tsv"
  before="$(date -u +%Y%m%dT%H)"
  run env TZ=Etc/GMT-14 bash -c '. "$1"; ns_usage_retire "$2" ""' _ "$LIB" "$p/.nightshift"
  after="$(date -u +%Y%m%dT%H)"
  [ "$status" -eq 0 ]
  name="${output##*/}"
  case "$name" in
    "usage-$before"*Z | "usage-$after"*Z) ;;
    *) printf 'named %s, the UTC hour is %s\n' "$name" "$before"; return 1 ;;
  esac
}

@test "retiring is silent when there is nothing to retire" {
  p="$(three_open usage-retire-none)"
  run lib ns_usage_retire "$p/.nightshift" someid
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

# ------------------------------------------------------------------------------------------------
# Cross-host parity
#
# The POSIX shell and the PowerShell module keep the same books. Two files and two report lines, in
# the same formats, from the same transcript — so a shift worked on native Windows costs what the
# same shift costs anywhere else, and a reader comparing two nights is comparing like with like.

parity_site() {
  local p="$BATS_TEST_TMPDIR/$1"
  mkdir -p "$p/.nightshift"
  printf '# Punch list\n\n## Items\n\n- [x] **A1 — one.**\n- [x] **A2 — two.**\n- [ ] **A3 — three.**\n' \
    >"$p/.nightshift/punch-list.md"
  cp "$FIX/claude-multiline.jsonl" "$p/transcript.jsonl"
  : >"$p/.nightshift/.shift-armed"
  printf '%s' "$p"
}

# Everything the two sides cannot agree on because it is not accounting: where the workspace sits,
# and what the clock said.
parity_normalise() {
  sed -e "s|$1|<workspace>|g" \
      -e 's/^[0-9][0-9]*	/<epoch>	/' \
      -e 's/^Duration: .*/Duration: <span>/' \
      -e 's/\*\*[0-9][0-9]*s working\( · [0-9][0-9]*s paused\)\{0,1\}\*\*/**<span>**/g' \
      -e 's/\*\*[0-9][0-9]*m [0-9][0-9]*s working\( · [0-9][0-9]*s paused\)\{0,1\}\*\*/**<span>**/g' \
      -e 's/\*\*[0-9][0-9]*h [0-9][0-9]*m working\( · [0-9][0-9]*s paused\)\{0,1\}\*\*/**<span>**/g' \
      -e 's/\*\*[0-9][0-9]*s\*\*/**<span>**/g' \
      -e 's/\*\*[0-9][0-9]*m [0-9][0-9]*s\*\*/**<span>**/g' \
      -e 's/\*\*[0-9][0-9]*h [0-9][0-9]*m\*\*/**<span>**/g' \
      -e 's/| \*\*—\*\* | \(\[\[./\|  |\)$/| **<span>** | \1/' \
      -e 's/| working | [^|]* |/| working | <span> |/' \
      -e 's/| paused | [^|]* |/| paused | <span> |/' \
      -e 's/| wall | [^|]* |/| wall | <span> |/' \
      -e 's/| span | [^|]* |/| span | <span> |/'
}

@test "the PowerShell books match the POSIX books, file for file" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  a="$(parity_site parity-posix)"
  b="$(parity_site parity-pwsh)"

  bash -c '
    . "$1"; . "$2"; p="$3"
    ns_usage_mark_arm "$p/.nightshift"
    r="$(ns_usage_read_claude "$p/transcript.jsonl" 0 "")"
    ns_usage_record "$p/.nightshift" claude "$(printf "%s" "$r" | cut -f3)" transcript-incremental \
      "$p/transcript.jsonl" "$(printf "%s" "$r" | cut -f2)" "$(printf "%s" "$r" | cut -f1)" \
      "$(printf "%s" "$r" | cut -f5)"
    # A later reading with usage and no model, as a transcript can carry after a compaction.
    ns_usage_record "$p/.nightshift" claude "" transcript-incremental "$p/transcript.jsonl" 1400 \
      "input=2,cache_write=0,cache_read=0,output=1,reasoning=0" ""
    ns_gate_usage_sync "$p/.nightshift" "$p" "$p/.nightshift/punch-list.md" 2
  ' _ "$LIB" "$CORE" "$a"

  run env NS_PARITY_MODULE="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1" \
    NS_PARITY_PROJECT="$b" pwsh -NoProfile -NonInteractive -Command '
    Import-Module $env:NS_PARITY_MODULE -Force -DisableNameChecking
    $p = $env:NS_PARITY_PROJECT
    $ns = Join-Path $p ".nightshift"
    $t = Join-Path $p "transcript.jsonl"
    $null = Write-NSUsageMarkArm $ns
    $r = (Read-NSUsageClaude $t 0 "").Split([char]9)
    $null = Write-NSUsageRecord $ns "claude" $r[2] "transcript-incremental" $t $r[1] $r[0] $r[4]
    $null = Write-NSUsageRecord $ns "claude" "" "transcript-incremental" $t "1400" "input=2,cache_write=0,cache_read=0,output=1,reasoning=0" ""
    $null = Invoke-NSGateUsageSync $ns $p (Join-Path $ns "punch-list.md") 2
  '
  [ "$status" -eq 0 ]

  for f in usage/segments.tsv usage/marks.tsv receipts/README.md; do
    [ -f "$a/.nightshift/$f" ]
    [ -f "$b/.nightshift/$f" ]
    diff <(parity_normalise "$a" <"$a/.nightshift/$f") <(parity_normalise "$b" <"$b/.nightshift/$f")
  done
  # The model-less reading left the segment's model where both sides recorded it.
  [ "$(cut -f3 "$a/.nightshift/usage/segments.tsv")" = claude-opus-5 ]
  [ "$(cut -f3 "$b/.nightshift/usage/segments.tsv")" = claude-opus-5 ]
}

@test "the Windows hooks call the accounting, and its logic suite is registered" {
  PULSE_PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/windows/pulse.ps1"
  GATE_PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/windows/clock-out-gate.ps1"
  LOGIC="$BATS_TEST_DIRNAME/windows/usage-logic.ps1"
  # Ported functions are worth nothing until the hooks reach them: the defect this pairs with was a
  # module that had the accounting and two hooks that named none of it.
  grep -qF 'Invoke-NSPulseUsage' "$PULSE_PS1"
  grep -qF 'Invoke-NSPulseMarks' "$PULSE_PS1"
  grep -qF 'Invoke-NSGateUsageSync' "$GATE_PS1"
  [ -f "$LOGIC" ]
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  run pwsh -NoProfile -NonInteractive -File "$LOGIC"
  [ "$status" -eq 0 ]
}

# ---------------------------------------------------------------------------------------------
# A disabled report is not written by the accounting either.

@test "receipts.enabled=false leaves no item receipt behind, ticks or not" {
  p="$(three_open report-disabled-usage)"
  jq -n '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",
    source:"composition",verificationLevel:"none",toolingPolicy:"existing-tools",
    receipts:{enabled:false}}' >"$p/.nightshift/shift-policy.json"
  grow "$p"; fire "$p"
  tick "$p" A1; tick "$p" A2; grow "$p"; fire "$p"
  run env CLAUDE_PROJECT_DIR="$p" bash "$RUN" claude clock-out-gate <<<"$(printf '{"session_id":"sess-marks","transcript_path":"%s/transcript.jsonl","cwd":"%s","hook_event_name":"Stop"}' "$p" "$p")"
  [ ! -e "$p/.nightshift/receipts/A1.md" ]
  [ ! -e "$p/.nightshift/usage" ]
}

# pause_fixture <project> — marks at 1000, 1600, 2800 and 4000; pauses at 1100 (Esc), 1300 (a
# revival), 2000 (Esc) and 3900 (a usage limit), plus one at 4100 that no mark followed.
pause_fixture() {
  local u="$1/.nightshift/usage"
  mkdir -p "$u"
  printf '1000\tarm\t\n1600\t1. a.\t\ttick\n2800\t2. b.\t\ttick\n4000\t3. c.\t\tpause\n' >"$u/marks.tsv"
  printf '1100\towner pressed Esc\n1300\tthe session ended and the shift was revived\n2000\towner pressed Esc\n3900\tusage limit\n4100\towner stop-work\n' \
    >"$u/pauses.tsv"
}

@test "pauses by reason keep first-recorded order and sum to the paused total" {
  p="$(new_project pauses-by-reason)"
  pause_fixture "$p"
  run lib ns_usage_pauses_by_reason "$p/.nightshift" 1000 4200
  [ "$status" -eq 0 ]
  # Esc 1100→1300 and 2000→2800, the revival 1300→1600, the usage limit 3900→4000. The pause at
  # 4100 has no mark after it and is left out.
  [ "$output" = $'owner pressed Esc\t1000\nthe session ended and the shift was revived\t300\nusage limit\t100' ]
  [ "$(lib ns_usage_paused_between "$p/.nightshift" 1000 4200 | cut -f1)" = 1400 ]
}

@test "a pause is cut at the end of the span it is measured in" {
  p="$(new_project pauses-cut)"
  pause_fixture "$p"
  run lib ns_usage_pauses_by_reason "$p/.nightshift" 1000 1500
  [ "$status" -eq 0 ]
  [ "$output" = $'owner pressed Esc\t200\nthe session ended and the shift was revived\t200' ]
}

pulse_marks() {
  bash -c '. "$1"; . "$2"; ns_pulse_marks "$3" "$4" c1' _ "$LIB" "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh" \
    "$1/.nightshift" "$1"
}

@test "a pulse records one resume and a stop-work order keeps the pause open" {
  local p usage
  p="$(cursor_project usage-resume 1)"
  usage="$p/.nightshift/usage"
  lib ns_usage_pause "$p/.nightshift" 'owner stop-work'
  [ -f "$usage/pause-open" ]
  pulse_marks "$p"
  [ "$(wc -l <"$usage/resumes.tsv" | tr -d ' ')" = 1 ]
  [ ! -e "$usage/pause-open" ]
  pulse_marks "$p"
  [ "$(wc -l <"$usage/resumes.tsv" | tr -d ' ')" = 1 ]

  p="$(cursor_project usage-resume-stop 1)"
  usage="$p/.nightshift/usage"
  : >"$p/.nightshift/STOP"
  lib ns_usage_pause "$p/.nightshift" 'owner stop-work'
  pulse_marks "$p"
  [ ! -e "$usage/resumes.tsv" ]
  [ -f "$usage/pause-open" ]
  rm -f "$p/.nightshift/STOP"
  pulse_marks "$p"
  [ "$(wc -l <"$usage/resumes.tsv" | tr -d ' ')" = 1 ]
  [ ! -e "$usage/pause-open" ]
}

@test "a recorded pause with no reason is listed without one" {
  run lib ns_receipt_usage_section '- 1000 1600 540 5 1 ticked cw=- cr=- rea=- paused=60 host=claude/claude-opus-5'
  [ "$status" -eq 0 ]
  [[ "$output" == *$'| working | 9m 0s |\n| paused | 1m 0s |\n| wall | 10m 0s |'* ]] || false
}

ps_ready() {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
}

# timeline_item <project> <run> <label> <id> <start> <end> <input> <output> <extras> — one worked
# session of an item of run a, written by <run>.
timeline_item() {
  local f
  f="$(NIGHTSHIFT_RUN=a lib ns_receipt_path "$1" "$3" "$4")"
  NIGHTSHIFT_RUN="$2" lib ns_receipt_add_session "$f" "$3" s1 "$5" "$6" "$(($6 - $5))" "$7" "$8" ticked "$9"
}

@test "the receipts index opens with a timeline of the items, who worked them and what side by side saved" {
  p="$(two_runs index-timeline)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. Add auth to the login page.** <!-- id: aa11 -->\n- [x] **2. Add comments.** <!-- id: bb22 -->\n- [x] **3. Add search.** <!-- id: cc33 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a '1. Add auth to the login page.' aa11 1795880000 1795882100 100 50 'cw=200 cr=19100 host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. Add comments.' bb22 1795882100 1795885100 300 40 'host=claude/claude-opus-5-5'
  timeline_item "$p" a-helper-cc33 '3. Add search.' cc33 1795882100 1795884200 400 30 'host=codex/gpt-5.5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  svg="$p/.nightshift/runs/a/receipts/timeline.svg"
  grep -qxF '![Timeline](./timeline.svg)' "$idx"
  ! grep -q '```mermaid' "$idx" || false
  ! grep -q 'dateFormat' "$idx" || false
  [ -s "$svg" ]
  grep -qF 'Opus 5.5' "$svg"
  grep -qF '1h 25m' "$svg"
  grep -qF '19.7k in' "$svg"
  grep -qF '90 out' "$svg"
  grep -qF 'gpt-5.5' "$svg"
  grep -qF '0h 35m' "$svg"
  opus="$(awk -F '\t' '$1 == "opus" { print $2 }' "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/model-colours.tsv")"
  gpt="$(awk -F '\t' '$1 == "gpt" { print $2 }' "$BATS_TEST_DIRNAME/../plugins/nightshift/lib/model-colours.tsv")"
  grep -qF "fill=\"$opus\"" "$svg"
  grep -qF "fill=\"$gpt\"" "$svg"
  grep -qxF 'Took 1h 25m. One after another it would have taken 2h 0m. At most 2 at once.' "$idx"
  ! grep -q '^Side by side' "$idx" || false
  grep -qxF 'In includes cached context re-read on every turn.' "$idx"
  grep -qF '| 1. Add auth to the login page. | ticked | main worker · Opus 5.5 | **' "$idx"
  grep -qF '| 3. Add search. | ticked | helper · codex · gpt-5.5 | **' "$idx"
  # The chart, then the table, then the one summary line.
  [ "$(grep -n '^!\[Timeline\](./timeline.svg)$' "$idx" | cut -d: -f1)" -lt "$(grep -n '^| Item | State | Worker |' "$idx" | cut -d: -f1)" ]
  [ "$(grep -n '^| Item | State | Worker |' "$idx" | cut -d: -f1)" -lt "$(grep -n '^Took ' "$idx" | cut -d: -f1)" ]
  ps_ready
  mv "$idx" "$p/bash-index.md"
  mv "$svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
  diff -u "$p/bash-timeline.svg" "$p/.nightshift/runs/a/receipts/timeline.svg"
}

@test "the index totals the exact seconds its timeline adds up, not each item's rounded time" {
  p="$(two_runs index-exact-time)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. Add auth.** <!-- id: aa11 -->\n- [x] **2. Add comments.** <!-- id: bb22 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  # Each item works 1h 0m 40s, which its receipt writes as 1h 0m; together they are 2h 1m 20s.
  timeline_item "$p" a '1. Add auth.' aa11 1795880000 1795883640 100 50 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. Add comments.' bb22 1795883640 1795887280 300 40 'host=claude/claude-opus-5-5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  grep -qF '| **2h 1m working** |' "$idx" || { cat "$idx"; return 1; }
  # The chart's legend adds the same seconds.
  grep -qF '2h 01m ·' "$p/.nightshift/runs/a/receipts/timeline.svg"
  ps_ready
  mv "$idx" "$p/bash-index.md"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
}

@test "the timeline's name column fits the longest item name, counted in characters" {
  p="$(two_runs index-timeline-names)"
  long='1. Decision files a person can read, and notices that ask nothing, café naïve.'
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **%s** <!-- id: aa11 -->\n- [x] **2. Short.** <!-- id: bb22 -->\n' "$long" \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a "$long" aa11 1795880000 1795882100 100 50 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. Short.' bb22 1795882100 1795885100 300 40 'host=claude/claude-opus-5-5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  svg="$p/.nightshift/runs/a/receipts/timeline.svg"
  # 78 characters, each accented letter one: 20px of margin and 7px a character.
  grep -qF '<text x="566.00" y="' "$svg" || { grep '<text' "$svg"; return 1; }
  [ "$(grep -c 'text-anchor="end" fill="#222"' "$svg")" -eq 2 ]
  [ "$(grep -c '<text x="566.00" y="[0-9.]*" text-anchor="end" fill="#222"' "$svg")" -eq 2 ]
  first_bar="$(grep -o '<rect x="[0-9.]*" y="[0-9.]*" width="[0-9.]*" height="12.00" fill' "$svg" | head -1 | sed 's/<rect x="\([0-9.]*\)".*/\1/')"
  [ "${first_bar%.*}" -ge 598 ] || { echo "first bar at $first_bar"; return 1; }
  ps_ready
  mv "$svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-timeline.svg" "$svg"
}

@test "timeline pieces in sequence share a line and pieces at the same time stack" {
  p="$(two_runs index-timeline-lanes)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. One after another.** <!-- id: aa11 -->\n- [x] **2. At once.** <!-- id: bb22 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a '1. One after another.' aa11 1795880000 1795880600 10 5 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '1. One after another.' aa11 1795880900 1795881500 10 5 'host=codex/gpt-5.5'
  timeline_item "$p" a '2. At once.' bb22 1795880000 1795882000 10 5 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. At once.' bb22 1795880500 1795882500 10 5 'host=codex/gpt-5.5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  svg="$p/.nightshift/runs/a/receipts/timeline.svg"
  # The shift's 2500 seconds fill the 600px plot, so a second is 0.24px. The first piece runs on to
  # the next start: 900 seconds is 216px, so the next piece starts at 350 + 216.
  grep -qF 'x="350.00" y="96.00" width="216.00" height="12.00"' "$svg"
  grep -qF 'x="566.00" y="96.00"' "$svg"
  # The second item's two sessions overlap, so the later one is 12px lower, inside a 24px border.
  grep -qF 'x="350.00" y="120.00" width="480.00" height="12.00"' "$svg"
  grep -qF 'x="470.00" y="132.00"' "$svg"
  grep -qF 'y="120.00" width="600.00" height="24.00" rx="1" fill="none"' "$svg"
  ps_ready
  mv "$svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-timeline.svg" "$p/.nightshift/runs/a/receipts/timeline.svg"
}

@test "with nothing side by side, the index says the items took as long as one after another" {
  p="$(two_runs index-serial)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. First.** <!-- id: aa11 -->\n- [x] **2. Second.** <!-- id: bb22 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a '1. First.' aa11 1795880000 1795880600 10 5 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. Second.' bb22 1795880600 1795881800 10 5 'host=claude/claude-opus-5-5'
  NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  grep -qxF 'Took 30m 0s. One after another it would have taken 30m 0s.' "$idx" || { cat "$idx"; return 1; }
  ! grep -q '^Side by side' "$idx" || false
  ! grep -q 'At most' "$idx" || false
}

@test "an index of items that ran together says how many, once" {
  p="$(two_runs index-peak)"
  {
    printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n'
    i=1
    while [ "$i" -le 14 ]; do
      printf -- '- [x] **%d. Item %d.** <!-- id: a%03d -->\n' "$i" "$i" "$i"
      i=$((i + 1))
    done
  } >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  i=1
  while [ "$i" -le 14 ]; do
    timeline_item "$p" a "$i. Item $i." "$(printf 'a%03d' "$i")" 1795880000 1795883600 10 5 'host=claude/claude-opus-5-5'
    i=$((i + 1))
  done
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  [ "$(grep -c '^Took ' "$idx")" -eq 1 ]
  grep -qxF 'Took 1h 0m. One after another it would have taken 14h 0m. At most 14 at once.' "$idx" || { cat "$idx"; return 1; }
  ! grep -q '^Side by side' "$idx" || false
  [ "$(grep -n '^| Item | State | Worker |' "$idx" | cut -d: -f1)" -lt "$(grep -n '^Took ' "$idx" | cut -d: -f1)" ]
  ps_ready
  mv "$idx" "$p/bash-index.md"
  mv "$p/.nightshift/runs/a/receipts/timeline.svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
  diff -u "$p/bash-timeline.svg" "$p/.nightshift/runs/a/receipts/timeline.svg"
}

@test "an item a helper built names the helper, and a tick that recorded only zeros is unavailable" {
  p="$(two_runs index-helper-model)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. Built by the helper.** <!-- id: aa11 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a-helper-aa11 '1. Built by the helper.' aa11 1795880000 1795883600 - - 'cw=- cr=- rea=- host=cursor/-'
  timeline_item "$p" a '1. Built by the helper.' aa11 1795883600 1795883601 0 0 'cw=0 cr=0 rea=0 host=claude/claude-opus-5-5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  grep -F '· cursor' "$idx" >/dev/null || { cat "$idx"; return 1; }
  ! grep -q 'Opus' "$idx" || { cat "$idx"; return 1; }
  svg="$p/.nightshift/runs/a/receipts/timeline.svg"
  grep -F 'cursor' "$svg" >/dev/null || { cat "$svg"; return 1; }
  ! grep -q 'Opus' "$svg" || { cat "$svg"; return 1; }
  grep -qF '| 1. Built by the helper. | ticked | helper · cursor, main worker | **unavailable** |' "$idx"
  ! grep -q 'input 0' "$idx" || false
  grep -qF '**Tokens:** unavailable' "$p/.nightshift/runs/a/receipts/"*.md
  ! grep -qE '\| input \| 0 \|' "$p/.nightshift/runs/a/receipts/"*.md || false
  ps_ready
  mv "$idx" "$p/bash-index.md"
  mv "$p/.nightshift/runs/a/receipts/timeline.svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
  diff -u "$p/bash-timeline.svg" "$p/.nightshift/runs/a/receipts/timeline.svg"
}

@test "a coordinator's closing tick is not a bar, but its time and tokens count in its model's legend" {
  p="$(two_runs index-closing-tick)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. Helper work.** <!-- id: aa11 -->\n- [x] **2. Own work.** <!-- id: bb22 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a-helper-aa11 '1. Helper work.' aa11 1795880000 1795883600 10 5 'host=cursor/composer-2'
  # The coordinator merges, gates and ticks the helper's item: 30 minutes and tokens of its own.
  timeline_item "$p" a '1. Helper work.' aa11 1795883600 1795885400 200 20 'host=claude/claude-opus-5-5'
  timeline_item "$p" a '2. Own work.' bb22 1795885400 1795889000 300 40 'host=claude/claude-opus-5-5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  svg="$p/.nightshift/runs/a/receipts/timeline.svg"
  # Opus worked 1h 30m in all: the 30-minute tick and the hour on its own item.
  grep -qF '1h 30m · 500 in · 60 out' "$svg" || { grep -o '<text[^>]*>[^<]*' "$svg" | sed 's/<text[^>]*>//'; return 1; }
  grep -qF '| **2h 30m working** |' "$idx" || { cat "$idx"; return 1; }
  ps_ready
  mv "$idx" "$p/bash-index.md"
  mv "$svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
  diff -u "$p/bash-timeline.svg" "$svg"
}

@test "time a coordinator spends waiting on another item's helper is one Coordination row" {
  p="$(two_runs index-coordination)"
  printf '# Punch List — a\n\nDate: 2026-11-29\n\n## Items\n- [x] **1. Helper work.** <!-- id: aa11 -->\n- [x] **2. Waited.** <!-- id: bb22 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/receipts"
  timeline_item "$p" a-helper-aa11 '1. Helper work.' aa11 1795880000 1795882000 10 5 'host=cursor/composer-2'
  timeline_item "$p" a '2. Waited.' bb22 1795880000 1795881000 8 2 'host=claude/claude-opus-5-5'
  TZ=UTC NIGHTSHIFT_RUN=a lib ns_receipts_write_index "$p"
  idx="$p/.nightshift/runs/a/receipts/README.md"
  dash="$(printf '\342\200\224')"
  grep -qF "| 1. Helper work. | ticked | helper · cursor · composer-2 | **input 10 · cache_write unavailable · cache_read unavailable · output 5 · reasoning unavailable** | **33m 20s working** |" "$idx" \
    || { cat "$idx"; return 1; }
  grep -qF "| 2. Waited. | ticked | main worker · Opus 5.5 | **input 8 · cache_write unavailable · cache_read unavailable · output 2 · reasoning unavailable** | **${dash}** |" "$idx" \
    || { cat "$idx"; return 1; }
  grep -qxF "| Coordination |  |  | **${dash}** | **16m 40s working** |  |" "$idx" || { cat "$idx"; return 1; }
  grep -qF "| **Totals** |  |  | **input 18 · cache_write unavailable · cache_read unavailable · output 7 · reasoning unavailable** | **50m 0s working** |" "$idx" \
    || { cat "$idx"; return 1; }
  ps_ready
  mv "$idx" "$p/bash-index.md"
  mv "$p/.nightshift/runs/a/receipts/timeline.svg" "$p/bash-timeline.svg"
  TZ=UTC NIGHTSHIFT_RUN=a pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Write-NSReceiptsIndex '$p'"
  diff -u "$p/bash-index.md" "$idx"
  diff -u "$p/bash-timeline.svg" "$p/.nightshift/runs/a/receipts/timeline.svg"
}
