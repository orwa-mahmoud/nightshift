#!/usr/bin/env bats
# Charging the item being worked: the active item comes from receipt evidence, a reading is taken
# whenever it changes, and each receipt keeps a Sessions table that carries across shifts.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
LIB="$ROOT/plugins/nightshift/lib/lib.sh"
CORE="$ROOT/plugins/nightshift/hooks/shared/gate-core.sh"
PULSE="$ROOT/plugins/nightshift/hooks/pulse.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
core() { bash -c '. "$1"; . "$2"; shift 2; "$@"' _ "$LIB" "$CORE" "$@"; }
pulse() { bash -c '. "$1"; . "$2"; . "$3"; shift 3; "$@"' _ "$LIB" "$CORE" "$PULSE" "$@"; }

LIST3='## Items
- [ ] **3. Blocked on a reply.** <!-- id: cc33 -->
- [ ] **4. The next one.** <!-- id: dd44 -->
- [ ] **5. Later.** <!-- id: ee55 -->
'

# site <name> — an armed shift with items 3, 4 and 5 open and the shift started at zero.
site() {
  local p
  p="$(new_project "$1")"
  printf '%s' "$LIST3" >"$p/.nightshift/punch-list.md"
  lib ns_session_claim "$p/.nightshift" test-shift-session /t/a '' '' claude
  mkdir -p "$p/.nightshift/receipts"
  lib ns_usage_mark_arm "$p/.nightshift"
  printf '%s' "$p"
}

# reading <project> <input> <output> — what the host reports was spent since the previous reading.
reading() {
  lib ns_usage_record "$1/.nightshift" claude claude-opus-5 transcript-incremental /t/a 10 "input=$2,output=$3"
}

# wrote <project> <receipt-stem> <stamp> — the model wrote that receipt at that time.
wrote() {
  printf '# %s\n\nWorking on it.\n' "$2" >>"$1/.nightshift/receipts/$2.md"
  touch -t "$3" "$1/.nightshift/receipts/$2.md"
}

# step <project> — what the pulse does after a tool call: catch up ticks, then follow the active item.
step() {
  pulse ns_pulse_marks "$1/.nightshift" "$1" test-shift-session ""
}

# sessions <receipt> — the recorded session lines: shift start end working input output ended.
sessions() { awk '/^<!-- session-data$/ { on = 1; next } on && /^-->$/ { exit } on { print }' "$1"; }

tick() { # <project> <number>
  sed -i.bak "s/^- \[ \] \*\*$2\./- [x] **$2./" "$1/.nightshift/punch-list.md"
}

use_item_clock() {
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  export ITEM_SESSION_CLOCK="$BATS_TEST_TMPDIR/clock"
  cat >"$BATS_TEST_TMPDIR/bin/date" <<'SH'
#!/bin/bash
if [ "$*" = '+%s' ]; then cat "$ITEM_SESSION_CLOCK"; else exec /bin/date "$@"; fi
SH
  chmod +x "$BATS_TEST_TMPDIR/bin/date"
  export PATH="$BATS_TEST_TMPDIR/bin:$PATH"
}

@test "the active item is the open item whose receipt was written last" {
  p="$(site active)"
  [ "$(pulse ns_pulse_active_item "$p")" = '3. Blocked on a reply.' ]
  wrote "$p" ee55-later 202609240300
  [ "$(pulse ns_pulse_active_item "$p")" = '5. Later.' ]
  wrote "$p" dd44-the-next-one 202609240310
  [ "$(pulse ns_pulse_active_item "$p")" = '4. The next one.' ]
  # A ticked item's receipt is never the evidence for what is being worked now.
  tick "$p" 4
  [ "$(pulse ns_pulse_active_item "$p")" = '5. Later.' ]
}

@test "a receipt named by label from an earlier shift still marks its item as the one worked" {
  p="$(site legacy-active)"
  wrote "$p" dd44-the-next-one 202609240300
  printf '# 5. Later.\n\nCarried over.\n' >"$p/.nightshift/receipts/5-later.md"
  touch -t 202609240310 "$p/.nightshift/receipts/5-later.md"
  [ "$(pulse ns_pulse_active_item "$p")" = '5. Later.' ]
}

@test "setting item 3 aside to tick item 4 charges each its own span" {
  p="$(site aside)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  reading "$p" 30 3
  wrote "$p" dd44-the-next-one 202609240310
  step "$p"
  reading "$p" 60 5
  tick "$p" 4
  step "$p"

  [ "$(cut -f2,4 "$p/.nightshift/usage/marks.tsv" | tr '\t' ':' | paste -sd'|' -)" = 'arm:|3. Blocked on a reply.:switch|4. The next one.:tick' ]
  r3="$p/.nightshift/receipts/cc33-blocked-on-a-reply.md"
  r4="$p/.nightshift/receipts/dd44-the-next-one.md"
  [ "$(sessions "$r3" | awk '{ print $5, $6, $7 }')" = '40 4 switched-away' ]
  [ "$(sessions "$r4" | awk '{ print $5, $6, $7 }')" = '60 5 ticked' ]
  grep -qF '| input | 60 |' "$r4"
  grep -qF '| switched away |' "$r3"
}

@test "returning to item 3 adds a second session, and its tick counts both" {
  p="$(site return)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  reading "$p" 30 3
  wrote "$p" dd44-the-next-one 202609240310
  step "$p"
  reading "$p" 60 5
  tick "$p" 4
  step "$p"
  wrote "$p" cc33-blocked-on-a-reply 202609240320
  step "$p"
  reading "$p" 30 3
  tick "$p" 3
  step "$p"

  r3="$p/.nightshift/receipts/cc33-blocked-on-a-reply.md"
  [ "$(sessions "$r3" | awk '{ print $5, $6, $7 }' | paste -sd'|' -)" = '40 4 switched-away|30 3 ticked' ]
  grep -qF '| input | 70 |' "$r3"
  grep -qE '^\| \*\*Total\*\* \| 2 sessions \|' "$r3"
}

@test "ticking an earlier item while another is worked closes the worked item's span first" {
  p="$(site earlier)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  reading "$p" 30 3
  wrote "$p" dd44-the-next-one 202609240310
  step "$p"
  reading "$p" 60 5
  tick "$p" 3
  step "$p"

  [ "$(cut -f2,4 "$p/.nightshift/usage/marks.tsv" | tr '\t' ':' | paste -sd'|' -)" = \
    'arm:|3. Blocked on a reply.:switch|4. The next one.:switch|3. Blocked on a reply.:tick' ]
  r3="$p/.nightshift/receipts/cc33-blocked-on-a-reply.md"
  r4="$p/.nightshift/receipts/dd44-the-next-one.md"
  # Item 4's work in hand is its own; item 3 is charged only for what it spent before.
  [ "$(sessions "$r4" | awk '{ print $5, $6, $7 }')" = '60 5 switched-away' ]
  grep -qF '| input | 40 |' "$r3"
}

@test "only a tick is a charge: an item switched away from still gets its tick" {
  p="$(site charge)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  wrote "$p" dd44-the-next-one 202609240310
  step "$p"
  printf '## Items\n- [x] **3. Blocked on a reply.** <!-- id: cc33 -->\n- [ ] **4. The next one.** <!-- id: dd44 -->\n- [ ] **5. Later.** <!-- id: ee55 -->\n' \
    >"$p/.nightshift/punch-list.md"
  [ "$(core ns_gate_uncharged_labels "$p/.nightshift" "$p/.nightshift/punch-list.md")" = '3. Blocked on a reply.' ]
}

@test "an item parked as stalled ends its session blocked" {
  p="$(site blocked)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  printf '# Parking lot\n\n- 3. Blocked on a reply. — stalled — needs human: the vendor has not answered.\n' \
    >"$p/.nightshift/parking-lot.md"
  wrote "$p" dd44-the-next-one 202609240310
  step "$p"
  [ "$(sessions "$p/.nightshift/receipts/cc33-blocked-on-a-reply.md" | awk '{ print $7 }')" = blocked ]
}

@test "the shift's end closes the open session as paused, and the next shift continues the receipt" {
  p="$(site carry)"
  reading "$p" 10 1
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  step "$p"
  reading "$p" 15 1
  core ns_gate_usage_flush "$p/.nightshift" "$p"
  r3="$p/.nightshift/receipts/cc33-blocked-on-a-reply.md"
  [ "$(sessions "$r3" | awk '{ print $5, $6, $7 }')" = '25 2 paused' ]

  # The next shift starts with fresh accounting and the same receipt.
  mv "$p/.nightshift/usage" "$p/.nightshift/usage-retired"
  lib ns_usage_mark_arm "$p/.nightshift"
  lib ns_usage_record "$p/.nightshift" claude claude-opus-5 transcript-incremental /t/b 10 'input=7,output=1'
  wrote "$p" cc33-blocked-on-a-reply 202609250300
  step "$p"
  tick "$p" 3
  step "$p"
  [ "$(sessions "$r3" | awk '{ print $5, $6, $7 }' | paste -sd'|' -)" = '25 2 paused|7 1 ticked' ]
  grep -qE '^\| \*\*Total\*\* \| 2 sessions \| .* \| \*\*32\*\* \| \*\*3\*\* \|' "$r3"
}

@test "Start reopens a completed item without charging the overnight gap or duplicating its tick" {
  p="$(new_project reopened)"
  ns="$p/.nightshift"
  punch="$ns/punch-list.md"
  r1="$ns/receipts/aa11-first.md"
  r2="$ns/receipts/bb22-second.md"
  printf '2\n' >"$ns/state-version"
  rm "$ns/.shift-armed"
  lib ns_layout_parent "$ns" armed
  armed="$(lib ns_layout_path "$ns" armed)"
  : >"$armed"
  mkdir -p "$ns/receipts"
  printf '## Items\n- [ ] **1. First.** <!-- id: aa11 -->\n- [ ] **2. Second.** <!-- id: bb22 -->\n' >"$punch"
  use_item_clock
  printf '2000000000\n' >"$ITEM_SESSION_CLOCK"
  lib ns_session_claim "$ns" test-shift-session '' '' '' cursor
  lib ns_usage_mark_arm "$ns"
  wrote "$p" aa11-first 202609240300
  step "$p"
  printf '2000000120\n' >"$ITEM_SESSION_CLOCK"
  lib ns_usage_record "$ns" cursor cursor-model stop-payload cursor-turn-1 0 'input=20,output=2'
  tick "$p" 1
  step "$p"
  original="$(sessions "$r1")"
  [ "$(printf '%s\n' "$original" | awk '{print $4, $7}')" = '120 ticked' ]
  wrote "$p" bb22-second 202609240310
  printf '2000000180\n' >"$ITEM_SESSION_CLOCK"
  lib ns_usage_record "$ns" cursor cursor-model stop-payload cursor-turn-2 0 'input=30,output=3'
  step "$p"
  printf '2000000300\n' >"$ITEM_SESSION_CLOCK"
  bash "$ROOT/plugins/nightshift/runtime/stop-shift.sh" --project "$p"

  sed -i.bak 's/^- \[x\] \*\*1\./- [ ] **1./' "$punch"
  printf '2000086700\n' >"$ITEM_SESSION_CLOCK"
  bash "$ROOT/plugins/nightshift/runtime/start-preflight.sh" --project "$p" --host codex
  : >"$armed"
  lib ns_session_claim "$ns" test-shift-session /synthetic-rollout '' '' codex
  lib ns_usage_record "$ns" codex codex-model rollout /synthetic-rollout 0 'input=500,output=20'
  step "$p"
  resumed="$(lib ns_usage_active "$ns")"
  printf '2000086790\n' >"$ITEM_SESSION_CLOCK"
  lib ns_usage_record "$ns" codex codex-model rollout /synthetic-rollout 0 'input=540,output=24'
  wrote "$p" aa11-first 204009250300
  step "$p"
  printf '2000086880\n' >"$ITEM_SESSION_CLOCK"
  lib ns_usage_record "$ns" codex codex-model rollout /synthetic-rollout 0 'input=560,output=26'
  tick "$p" 1
  step "$p"
  step "$p"
  lib ns_receipt_refresh "$r1"
  printf '2000086940\n' >"$ITEM_SESSION_CLOCK"
  lib ns_usage_record "$ns" codex codex-model rollout /synthetic-rollout 0 'input=570,output=27'
  bash "$ROOT/plugins/nightshift/runtime/stop-shift.sh" --project "$p"

  printf 'resumed %s\nItem 1\n%s\nItem 2\n%s\n' "$resumed" "$(sessions "$r1")" "$(sessions "$r2")"
  [ "$resumed" = '1. First.' ]
  [ "$(sessions "$r1" | head -n1)" = "$original" ]
  [ "$(sessions "$r1" | awk '{ print $2, $3, $4, $5, $6, $7 }' | tail -n1)" = '2000086700 2000086880 180 60 6 ticked' ]
  [ "$(sessions "$r1" | wc -l | tr -d ' ')" -eq 2 ]
  [ "$(sessions "$r2" | awk '{ print $2, $3, $4, $7 }' | paste -sd'|' -)" = \
    '2000000120 2000000300 180 paused|2000086880 2000086940 60 paused' ]
  sessions "$r1" | tail -n1 | grep -q ' host=codex/codex-model '
  sessions "$r2" | head -n1 | grep -q ' host=cursor/cursor-model '
  sessions "$r2" | tail -n1 | grep -q ' host=codex/codex-model '

  item1="$(sessions "$r1")"
  item2="$(sessions "$r2")"
  printf '2000090000\n' >"$ITEM_SESSION_CLOCK"
  bash "$ROOT/plugins/nightshift/runtime/start-preflight.sh" --project "$p" --host codex
  : >"$armed"
  lib ns_session_claim "$ns" test-shift-session /rollout-without-usage '' '' codex
  step "$p"
  lib ns_receipt_refresh "$r1"
  [ "$(sessions "$r1")" = "$item1" ]
  [ "$(sessions "$r2")" = "$item2" ]
  printf '2000090030\n' >"$ITEM_SESSION_CLOCK"
  bash "$ROOT/plugins/nightshift/runtime/stop-shift.sh" --project "$p"
  [ "$(sessions "$r2" | tail -n1 | awk '{print $4, $5, $6, $7}')" = '30 - - paused' ]
  sessions "$r2" | tail -n1 | grep -q ' host=codex/- '
}

@test "a receipt written after Start can still switch the active item" {
  use_item_clock
  printf '2000000000\n' >"$ITEM_SESSION_CLOCK"
  p="$(site intentional-switch)"
  ns="$p/.nightshift"
  wrote "$p" dd44-the-next-one 200001010000
  bash "$ROOT/plugins/nightshift/runtime/stop-shift.sh" --project "$p"
  printf '2000001000\n' >"$ITEM_SESSION_CLOCK"
  bash "$ROOT/plugins/nightshift/runtime/start-preflight.sh" --project "$p" --host codex
  : >"$ns/.shift-armed"
  lib ns_session_claim "$ns" test-shift-session '' '' '' codex
  step "$p"
  [ "$(lib ns_usage_active "$ns")" = '3. Blocked on a reply.' ]

  printf '2000001030\n' >"$ITEM_SESSION_CLOCK"
  wrote "$p" dd44-the-next-one 204009250300
  step "$p"
  [ "$(lib ns_usage_active "$ns")" = '4. The next one.' ]
  [ "$(sessions "$(lib ns_receipt_path "$p" '3. Blocked on a reply.')" | awk '{print $4, $7}')" = '30 switched-away' ]
}

@test "the runtime's own writes keep the receipt's modification time" {
  p="$(site mtime)"
  wrote "$p" cc33-blocked-on-a-reply 202609240300
  before="$(lib ns_mtime "$p/.nightshift/receipts/cc33-blocked-on-a-reply.md")"
  lib ns_receipt_track_label "$p/.nightshift/receipts/cc33-blocked-on-a-reply.md" '3. Blocked on a reply.'
  lib ns_receipt_add_session "$p/.nightshift/receipts/cc33-blocked-on-a-reply.md" '3. Blocked on a reply.' \
    1111222233334444 1790210000 1790210600 600 12 3 switched-away
  [ "$(lib ns_mtime "$p/.nightshift/receipts/cc33-blocked-on-a-reply.md")" = "$before" ]
}

@test "a helper bills only its own item, closed when it clocks out, never its coordinator's ticks" {
  p="$(two_runs helper-billing)"
  ns="$p/.nightshift"
  punch="$ns/runs/a/punch-list.md"
  printf '# Punch List — a\n\n## Items\n- [ ] **1. a first.** <!-- id: aa11 -->\n- [ ] **2. a second.** <!-- id: bb22 -->\n' >"$punch"
  h="$(helper_run "$p" a bb22 "")"
  NIGHTSHIFT_RUN="$h" lib ns_usage_mark_arm "$ns"
  NIGHTSHIFT_RUN="$h" lib ns_usage_set_active "$ns" '2. a second.'
  NIGHTSHIFT_RUN="$h" lib ns_usage_record "$ns" claude claude-opus-5 transcript-incremental /t/h 10 'input=7,output=3'
  # The coordinator ticks its own item while the helper works; the helper's sync charges nothing.
  sed -i.bak 's/^- \[ \] \*\*1\./- [x] **1./' "$punch"
  NIGHTSHIFT_RUN="$h" core ns_gate_usage_sync "$ns" "$p" "$punch" 1
  r1="$(NIGHTSHIFT_RUN=a lib ns_receipt_path "$p" '1. a first.' aa11)"
  [ ! -e "$r1" ]
  # Its clock-out closes its own item's session, in the coordinator's receipts, under its run.
  NIGHTSHIFT_RUN="$h" core ns_helper_end "$ns" a 'helper stopped'
  r2="$(NIGHTSHIFT_RUN=a lib ns_receipt_path "$p" '2. a second.' bb22)"
  [ "${r2%/*}" = "$ns/runs/a/receipts" ]
  row="$(sed -n '/^<!-- session-data$/,/^-->$/p' "$r2" | grep " run=$h")" || { cat "$r2"; return 1; }
  case "$row" in *' switched-away '*) ;; *) echo "$row"; return 1 ;; esac
  [ -f "$ns/runs/$h/run/.ended" ]
}

@test "a receipt in a run folder keeps its sessions in that run's ledger, whatever the model writes" {
  p="$(two_runs run-ledger)"
  f="$p/.nightshift/runs/a/receipts/01-a-first-aa11.md"
  mkdir -p "${f%/*}"
  [ "$(lib ns_receipt_session_file "$f")" = "$p/.nightshift/runs/a/run/item-sessions/01-a-first-aa11.md.tsv" ]
  lib ns_receipt_add_session "$f" '1. a first.' 1111222233334444 1790210000 1790210600 600 12 3 switched-away
  [ -f "$p/.nightshift/runs/a/run/item-sessions/01-a-first-aa11.md.tsv" ]
  # The model rewrites the receipt and drops the runtime section; the next session keeps both.
  printf '# 1. a first.\n\nRewritten by hand.\n' >"$f"
  lib ns_receipt_add_session "$f" '1. a first.' 1111222233334444 1790210700 1790211300 600 5 2 ticked
  [ "$(sed -n '/^<!-- session-data$/,/^-->$/p' "$f" | grep -c '^1111222233334444 ')" -eq 2 ]
  grep -qxF 'Rewritten by hand.' "$f"
  # A filed receipt has no live ledger.
  run lib ns_receipt_session_file "$p/.nightshift/archive/2026-11-28-a/runs/a/receipts/01-a-first-aa11.md"
  [ "$status" -eq 1 ]
}

@test "the Sessions table is not the model's text" {
  p="$(site model-text)"
  f="$p/.nightshift/receipts/ff66-runtime-only.md"
  lib ns_receipt_add_session "$f" '6. Runtime only.' 1111222233334444 1790210000 1790210600 600 12 3 ticked
  grep -qxF '# 6. Runtime only.' "$f"
  run lib ns_receipt_has_model_text "$f"
  [ "$status" -ne 0 ]
}

@test "a session records the decisions and snags added while the item was worked" {
  local p lot snag sessions_dir row f
  p="$(site inbox-count)"
  cat >"$p/.nightshift/punch-list.md" <<'EOF'
## Items
- [ ] **1. First.** <!-- id: a1a1 -->
- [ ] **2. Second.** <!-- id: b2b2 -->
- [ ] **3. Third.** <!-- id: c3c3 -->
- [ ] **4. Fourth.** <!-- id: d4d4 -->
- [ ] **5. Fifth.** <!-- id: e5e5 -->
EOF
  lot="$(lib ns_layout_path "$p/.nightshift" parking-lot)"
  snag="$(lib ns_layout_path "$p/.nightshift" snag-log)"
  mkdir -p "$(dirname "$lot")" "$(dirname "$snag")"
  printf '%s\n' '# Parking Lot' '' '---' '' '- one decision' '- another decision' >"$lot"
  printf '%s\n' '# Snag Log' '' '---' '' '- one finding' >"$snag"
  tick "$p" 1
  step "$p"
  f="$(lib ns_receipt_path "$p" '1. First.')"
  row="$(sessions "$f")"
  printf '%s\n' "$row" | grep -q ' parked=2'
  printf '%s\n' "$row" | grep -q ' snags=1'
  printf 'MEASURE %s\n' "$row" >&2

  tick "$p" 2
  step "$p"
  row="$(sessions "$(lib ns_receipt_path "$p" '2. Second.')")"
  printf '%s\n' "$row" | grep -q 'parked=' && return 1
  printf '%s\n' "$row" | grep -q 'snags=' && return 1

  grep -v '^- another decision$' "$lot" >"$lot.new"
  printf '%s\n' '- a different decision' >>"$lot.new"
  mv "$lot.new" "$lot"
  tick "$p" 3
  step "$p"
  row="$(sessions "$(lib ns_receipt_path "$p" '3. Third.')")"
  printf '%s\n' "$row" | grep -q ' parked=1'
  printf '%s\n' "$row" | grep -q 'snags=' && return 1

  printf '%s\n' '- late one' '- late two' >>"$lot"
  sessions_dir="$(lib ns_layout_path "$p/.nightshift" item-sessions)"
  chmod 555 "$sessions_dir"
  tick "$p" 4
  step "$p" || true
  chmod 755 "$sessions_dir"
  tick "$p" 5
  step "$p"
  row="$(sessions "$(lib ns_receipt_path "$p" '5. Fifth.')")"
  printf '%s\n' "$row" | grep -q ' parked=2'
  f="$(lib ns_receipt_path "$p" '4. Fourth.')"
  if [ -f "$f" ]; then
    sessions "$f" | grep -q 'parked=' && return 1
  fi
  [ "$(printf '%s\n' "$row" | grep -c 'parked=2')" = 1 ]
}

@test "a receipt draws token figures only where one exists" {
  local out
  out="$(lib ns_receipt_usage_section 'abc 1000 1600 600 - - ticked cw=- cr=- rea=- paused=0')"
  printf '%s\n' "$out" | grep -qxF '**Tokens:** unavailable'
  run grep -F '| Tokens | Amount |' <<<"$out"
  [ "$status" -ne 0 ]
  printf '%s\n' "$out" | grep -qxF '| # | Shift | Host · model | Start | End | Working | Paused | Ended |'
  out="$(lib ns_receipt_usage_section 'abc 1000 1600 600 1200 300 ticked cw=0 cr=0 rea=- paused=0')"
  printf '%s\n' "$out" | grep -qxF '| Tokens | Amount |'
  printf '%s\n' "$out" | grep -qxF '| # | Shift | Host · model | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |'
  # The shared reading from "items ticked inside one Cursor turn share the turn's reading".
  out="$(lib ns_receipt_usage_section 'abc 1000 1600 600 - - ticked turn=g2/input=800,cache_read=4000,output=20/P01;P02')"
  printf '%s\n' "$out" | grep -qxF '**Tokens:** not attributable to this item'
  printf '%s\n' "$out" | grep -qxF '**Shared turn**'
}

@test "the PowerShell half covers the same sessions and runs in the Windows suite" {
  grep -qF 'item-sessions-logic.ps1' "$BATS_TEST_DIRNAME/windows/run.ps1"
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/windows/item-sessions-logic.ps1"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
}
