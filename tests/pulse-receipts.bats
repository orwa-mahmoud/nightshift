#!/usr/bin/env bats
# Receipt duty injected by the pulse, session-start, and clock-out reminder.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
PULSE="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/pulse-core.sh"
RUN="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/run.sh"
CORE="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh"
ADAPT="$BATS_TEST_DIRNAME/fixtures/receipts/adapttable/punch-list.md"

pulse() {
  bash -c '. "$1"; . "$2"; ns_pulse_receipts_notice "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$1"
}

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }

ps_ready() {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
}

due() {
  bash -c '. "$1"; . "$2"; ns_pulse_report_due "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$1"
}

armed() {
  : >"$1/.nightshift/.shift-armed"
}

# no_diagram <project> — the architecture step off, for checks of the notice's other clauses.
no_diagram() {
  jq '.receipts.evidence.architecture = "off"' "$1/.nightshift/rules.json" >"$1/.nightshift/rules.next"
  mv "$1/.nightshift/rules.next" "$1/.nightshift/rules.json"
}

@test "item start fires once when the open item changes" {
  p="$(new_project pulse-start-once)"
  printf '## Items\n- [ ] **36. First of the replay.**\n' >"$p/.nightshift/punch-list.md"
  armed "$p"
  no_diagram "$p"
  run pulse "$p"
  [ "$status" -eq 0 ]
  [[ "$output" == *'receipts: item 36. First of the replay. started — open .nightshift/receipts/36-first-of-the-replay.md with one paragraph on the approach; sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Check it yourself · Outputs · Parked decisions and snags'* ]] || false
  run pulse "$p"
  [[ "$output" != *'started —'* ]] || false
}

@test "an owner template replaces the sections clause" {
  p="$(new_project pulse-template)"
  printf '## Items\n- [ ] **36. First of the replay.**\n' >"$p/.nightshift/punch-list.md"
  armed "$p"
  jq '.receipts.templatePath = "notes/item.md"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  run pulse "$p"
  [[ "$output" == *"follow the owner's template at notes/item.md"* ]] || false
  [[ "$output" != *'sections: What was delivered'* ]] || false
}

@test "an item that asks for evidence is told the Evidence section, its folder, and how to write a gap" {
  p="$(new_project pulse-evidence)"
  printf '## Items\n- [ ] **36. Restyle the page.**\n  - Evidence: before/after screenshots\n- [ ] **37. Plain.**\n' \
    >"$p/.nightshift/punch-list.md"
  armed "$p"
  no_diagram "$p"
  run pulse "$p"
  [[ "$output" == *'.nightshift/receipts/36-restyle-the-page.md with one paragraph on the approach; sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Evidence · Check it yourself · Outputs · Parked decisions and snags; short evidence inline, large files in .nightshift/receipts/36-restyle-the-page/ linked relatively, and evidence that could not be produced written as `unavailable — <reason>`'* ]] || { printf '%s\n' "$output"; return 1; }
  line() { bash -c '. "$1"; . "$2"; ns_pulse_receipts_start_line "$3" "$4"' _ "$LIB" "$PULSE" "$p" "$1"; }
  # An item without the line reads exactly as before.
  [[ "$(line '37. Plain.')" == *'Verification · Not verified · Check it yourself · Outputs · Parked decisions and snags'* ]] || false
  jq '.receipts.templatePath = "notes/item.md"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  [[ "$(line '36. Restyle the page.')" == *"follow the owner's template at notes/item.md, linking the evidence wherever that template puts it; short evidence inline, large files in .nightshift/receipts/36-restyle-the-page/ linked relatively"* ]] || false
  [[ "$(line '37. Plain.')" == *"follow the owner's template at notes/item.md" ]] || false
  # Evidence the shift asks of every item reaches an item with no line of its own.
  jq '.receipts.templatePath = "" | .receipts.evidence.default = "the command run and its output"' \
    "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  [[ "$(line '37. Plain.')" == *'Verification · Not verified · Evidence · Check it yourself · Outputs · Parked decisions and snags; the shift asks every item for this evidence: the command run and its output; short evidence inline, large files in .nightshift/receipts/37-plain/ linked relatively'* ]] || { line '37. Plain.'; return 1; }
  command -v pwsh >/dev/null 2>&1 || return 0
  for label in '36. Restyle the page.' '37. Plain.'; do
    got="$(NS_MODULE="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1" NS_WS="$p" NS_LABEL="$label" \
      pwsh -NoProfile -NonInteractive -Command '[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false); Import-Module $env:NS_MODULE -Force -DisableNameChecking; Get-NSPulseReceiptsStartLine -Workspace $env:NS_WS -Label $env:NS_LABEL')"
    [ "$got" = "$(line "$label")" ] || { echo "bash: $(line "$label")"; echo "PowerShell: $got"; return 1; }
  done
}

@test "cadence text names the item and file, and a stale marker is rewritten" {
  p="$(new_project pulse-cadence)"
  printf '## Items\n- [x] **37. Second of the replay.**\n- [ ] **38. Third of the replay.**\n' \
    >"$p/.nightshift/punch-list.md"
  armed "$p"
  mkdir -p "$p/.nightshift/usage"
  now="$(date +%s)"
  printf '%s\tarm\t\n' "$((now - 25 * 60))" >"$p/.nightshift/usage/marks.tsv"
  printf 'receipts: progress update due for 37. Second of the replay. — refresh the progress paragraph in .nightshift/receipts/37-second-of-the-replay.md: where it stands, what is left.\n' \
    >"$p/.nightshift/.receipt-due"
  run due "$p"
  [ "$status" -eq 0 ]
  [[ "$output" == *'progress update due for 38. Third of the replay.'* ]] || false
  [[ "$output" == *'.nightshift/receipts/38-third-of-the-replay.md'* ]] || false
  [[ "$output" != *'37. Second of the replay.'* ]] || false
}

@test "a stale marker for another item is dropped when nothing is due" {
  p="$(new_project pulse-stale-quiet)"
  printf '## Items\n- [x] **37. Second of the replay.**\n- [ ] **38. Third of the replay.**\n' \
    >"$p/.nightshift/punch-list.md"
  armed "$p"
  mkdir -p "$p/.nightshift/usage"
  printf '%s\ttick\t\n' "$(( $(date +%s) - 60 ))" >"$p/.nightshift/usage/marks.tsv"
  printf 'receipts: progress update due for 37. Second of the replay. — refresh the progress paragraph in .nightshift/receipts/37-second-of-the-replay.md: where it stands, what is left.\n' \
    >"$p/.nightshift/.receipt-due"
  run due "$p"
  [ "$status" -ne 0 ]
  [ -z "$output" ]
  [ ! -f "$p/.nightshift/.receipt-due" ]
}

@test "tick injection names each newly ticked item once" {
  p="$(new_project pulse-tick)"
  printf '## Items\n- [ ] **36. First of the replay.**\n- [ ] **37. Second of the replay.**\n' \
    >"$p/.nightshift/punch-list.md"
  armed "$p"
  run pulse "$p"
  printf '## Items\n- [x] **36. First of the replay.**\n- [ ] **37. Second of the replay.**\n' \
    >"$p/.nightshift/punch-list.md"
  run pulse "$p"
  [ "$status" -eq 0 ]
  [[ "$output" == *'receipts: item 36. First of the replay. is ticked — write its closing paragraph in .nightshift/receipts/36-first-of-the-replay.md now, before starting the next item.'* ]] || false
  run pulse "$p"
  [[ "$output" != *'36. First of the replay. is ticked'* ]] || false
}

@test "no injection when receipts are disabled" {
  p="$(new_project pulse-off)"
  printf '## Items\n- [ ] **36. First of the replay.**\n' >"$p/.nightshift/punch-list.md"
  armed "$p"
  jq '.receipts.enabled = false' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
  mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
  run pulse "$p"
  [ "$status" -ne 0 ]
  [ -z "$output" ]
}

@test "clock-out lists ticked receipts that have no model text" {
  p="$(new_project pulse-clock-out)"
  printf '## Items\n- [x] **36. First of the replay.**\n- [x] **37. Second of the replay.**\n- [ ] **38. Third of the replay.**\n' \
    >"$p/.nightshift/punch-list.md"
  mkdir -p "$p/.nightshift/receipts"
  printf '# 36. First of the replay.\n\n**Usage:** input 1\n**Duration:** 1m\n' \
    >"$p/.nightshift/receipts/36-first-of-the-replay.md"
  printf '# 37. Second of the replay.\n\nWrote the closing paragraph.\n' \
    >"$p/.nightshift/receipts/37-second-of-the-replay.md"
  run bash -c '. "$1"; . "$2"; ns_gate_receipts_missing_note "$3"' _ "$LIB" "$CORE" "$p"
  [ "$output" = 'Receipts missing model text: 36' ]
}

@test "AdaptTable replay: seven ticks, seven files, no repeated cadence line" {
  p="$(new_project pulse-adapttable)"
  cp "$ADAPT" "$p/.nightshift/punch-list.md"
  armed "$p"
  ticks=""
  cadence_seen=""
  i=36
  while [ "$i" -le 42 ]; do
    awk -v n="$i" '
      BEGIN { done=0 }
      /^- \[ \] \*\*/ && !done {
        line=$0
        if (index(line, n ".") > 0) { sub(/^- \[ \]/, "- [x]"); done=1 }
      }
      { print }
    ' "$p/.nightshift/punch-list.md" >"$p/.nightshift/punch-list.next"
    mv "$p/.nightshift/punch-list.next" "$p/.nightshift/punch-list.md"
    run pulse "$p"
    tick_lines="$(printf '%s\n' "$output" | grep -c 'is ticked' || true)"
    [ "$tick_lines" -eq 1 ]
    file="$(printf '%s\n' "$output" | sed -n 's/.*receipts\/\([^ ]*\.md\).*/\1/p' | head -n1)"
    case "$ticks" in
      *"$file"*) echo "repeated tick file $file"; return 1 ;;
    esac
    ticks="$ticks $file"
    printf '%s\n' "$output" | grep 'progress update due' | while IFS= read -r cad; do
      case "$cadence_seen" in
        *"|$cad|"*) echo "repeated cadence: $cad"; return 1 ;;
      esac
      cadence_seen="$cadence_seen|$cad|"
    done
    i=$((i + 1))
  done
  [ "$(printf '%s' "$ticks" | wc -w | tr -d ' ')" -eq 7 ]
}

# ---------------------------------------------------------------- messages to a running shift
SEND="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/send-message.sh"

# pulse_sid <project> <session-id> — one PostToolUse pulse from a named conversation, its notice text.
pulse_sid() {
  hook_payload "$(jq -nc --arg sid "$2" '{hook_event_name:"PostToolUse",session_id:$sid,transcript_path:"",tool_name:"Bash",tool_input:{command:"true"}}')" \
    env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" bash "$RUN" claude pulse |
    jq -r '.hookSpecificOutput.additionalContext // empty'
}

@test "a message reaches only the named run's worker, once, with its text exact" {
  p="$(cd -P "$(two_runs pulse-messages)" && pwd)"
  msg="$(printf 'سؤال: هل "الملف" جاهز؟\nسطر ثانٍ مع '"'"'اقتباس'"'"' و `code` $HOME\n\n  indented line')"
  run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$SEND" --project "$p" --run b --text "$msg"
  [ "$status" -eq 0 ]
  [ "$output" = "$p/.nightshift/runs/b/inbox/messages.md" ]
  # Run a's worker never sees it.
  ctx="$(pulse_sid "$p" sid-a)"
  [[ "$ctx" != *"$msg"* ]] || false
  # Run b's worker sees it whole at its next tool call, and is told where to answer.
  ctx="$(pulse_sid "$p" sid-b)"
  [[ "$ctx" == *"$msg"* ]] || false
  [[ "$ctx" == *"$p/.nightshift/runs/b/inbox/messages.md"* ]] || false
  # Not again on the next call.
  ctx="$(pulse_sid "$p" sid-b)"
  [[ "$ctx" != *"$msg"* ]] || false
  # The worker's own reply is never shown back to it; the owner's next message is, alone.
  bash -c '. "$1"; NIGHTSHIFT_RUN=b ns_message_append "$2/.nightshift" Worker "the answer"' _ "$LIB" "$p"
  printf 'a second "question"\nover two lines' |
    env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$SEND" --project "$p" --run b >/dev/null
  ctx="$(pulse_sid "$p" sid-b)"
  [[ "$ctx" == *'a second "question"'$'\n''over two lines'* ]] || false
  [[ "$ctx" != *"the answer"* ]] || false
  [[ "$ctx" != *"$msg"* ]] || false
  # The file keeps every message exactly, in order.
  grep -qF '## Worker · ' "$p/.nightshift/runs/b/inbox/messages.md"
  [ "$(grep -c '^## Owner · ' "$p/.nightshift/runs/b/inbox/messages.md")" -eq 2 ]
  [[ "$(cat "$p/.nightshift/runs/b/inbox/messages.md")" == *"$msg"* ]] || false
  [ ! -e "$p/.nightshift/runs/a/inbox/messages.md" ]
}

@test "a message to a workspace whose layout keeps no messages file says so" {
  p="$(new_project pulse-message-layout)"
  run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$SEND" --project "$p" --text hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'this layout keeps no messages file'
}

@test "a message to a run that does not exist is refused with the runs" {
  p="$(two_runs pulse-message-unknown)"
  run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$SEND" --project "$p" --run c --text hello
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'no run named c; runs: a b'
}

# ---------------------------------------------------------------- a stop reaching a working shift
STOP_SH="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/stop-shift.sh"

# pulse_worker <project> <run> <session-id> [ENV=VAL ...] — one pulse from a worker of a named run.
pulse_worker() {
  local p="$1" r="$2" sid="$3"
  shift 3
  hook_payload "$(jq -nc --arg sid "$sid" '{hook_event_name:"PostToolUse",session_id:$sid,transcript_path:"",tool_name:"Bash",tool_input:{command:"true"}}')" \
    env -u CLAUDE_CODE_SESSION_ID "$@" NIGHTSHIFT_RUN="$r" CLAUDE_PROJECT_DIR="$p" bash "$RUN" claude pulse |
    jq -r '.hookSpecificOutput.additionalContext // empty'
}

@test "a stop-work order reaches the stopped run's worker at its next tool call, on both hosts" {
  p="$(cd -P "$(two_runs pulse-stop)" && pwd)"
  # Run b's worker holds the run's lease, as a background or revived worker does.
  claim="$(NIGHTSHIFT_RUN=b bash -c '. "$1"; ns_lease_takeover "$2/.nightshift" "" claude' _ "$LIB" "$p")"
  lease=(NIGHTSHIFT_REVIVAL=1 NIGHTSHIFT_LEASE_GENERATION="${claim%% *}" NIGHTSHIFT_LEASE_NONCE="${claim#* }")
  [[ "$(pulse_worker "$p" b worker-b "${lease[@]}")" != *"stop-work order"* ]] || false
  run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$STOP_SH" --project "$p" --run b
  [ "$status" -eq 0 ]
  # The stop dropped run b's session record; its lease holder is still told.
  ctx="$(pulse_worker "$p" b worker-b "${lease[@]}")"
  [[ "$ctx" == *"stop-work order is in place"* ]] || false
  [[ "$ctx" == *"Start nothing new"* ]] || false
  # Run a's worker and a conversation holding no lease are not.
  [[ "$(pulse_worker "$p" a sid-a)" != *"stop-work order"* ]] || false
  [[ "$(pulse_worker "$p" b some-helper)" != *"stop-work order"* ]] || false
  command -v pwsh >/dev/null 2>&1 || return 0
  ctx="$(hook_payload "$(jq -nc '{session_id:"worker-b",transcript_path:"",tool_name:"Bash"}')" \
    env -u CLAUDE_CODE_SESSION_ID "${lease[@]}" NIGHTSHIFT_RUN=b CLAUDE_PROJECT_DIR="$p" \
    pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/windows/pulse.ps1" -HostName claude |
    jq -r '.hookSpecificOutput.additionalContext // empty')"
  [[ "$ctx" == *"stop-work order is in place"* ]] || false
}

@test "an item that says it comes after others is reminded at its start of what is still open" {
  p="$(new_project pulse-order)"
  printf '# Punch List\n\n## Items\n- [ ] **3. Base.**\n- [ ] **5. Build on it.**\n  - Work this item after item 3, once its schema lands.\n' >"$p/.nightshift/punch-list.md"
  run lib ns_item_order_notice "$p/.nightshift/punch-list.md" '5. Build on it.'
  [ "$output" = 'order: this item says "Work this item after item 3, once its schema lands." — item 3 is still open.' ] ||
    { echo "$output"; return 1; }
  # Once item 3 is ticked the reminder says so; the item still starts either way.
  printf '# Punch List\n\n## Items\n- [x] **3. Base.**\n- [ ] **5. Build on it.**\n  - Work this item after item 3, once its schema lands.\n' >"$p/.nightshift/punch-list.md"
  armed "$p"
  run pulse "$p"
  [[ "$output" == *'receipts: item 5. Build on it. started —'* ]] || false
  [[ "$output" == *'order: this item says "Work this item after item 3, once its schema lands." — it is ticked.'* ]] || { echo "$output"; false; }
  # A range names each open item; an item with no order line gets no reminder.
  printf '# Punch List\n\n## Items\n- [ ] **4. A.**\n- [x] **5. B.**\n- [ ] **6. C.**\n- [ ] **8. Last.**\n  - Measure after items 4 to 6.\n' >"$p/.nightshift/punch-list.md"
  run lib ns_item_order_notice "$p/.nightshift/punch-list.md" '8. Last.'
  [ "$output" = 'order: this item says "Measure after items 4 to 6." — items 4 and 6 are still open.' ] || { echo "$output"; return 1; }
  run lib ns_item_order_notice "$p/.nightshift/punch-list.md" '4. A.'
  [ -z "$output" ]
  ps_ready
  run pwsh -NoProfile -NonInteractive -Command \
    "Import-Module '$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1' -Force -DisableNameChecking; Get-NSItemOrderNotice '$p/.nightshift/punch-list.md' '8. Last.'"
  [ "$output" = 'order: this item says "Measure after items 4 to 6." — items 4 and 6 are still open.' ] || { echo "$output"; return 1; }
}

@test "a contract that allows helpers says so at every item start, and a helper is not told to hand out" {
  p="$(new_project pulse-helpers)"
  printf '# Punch List\n\n## Contract\n\n<!-- Helpers: replace this comment with a line such as - Use at most one helper. -->\n\n## Items\n- [ ] **1. First.**\n- [ ] **2. Second.**\n' >"$p/.nightshift/punch-list.md"
  armed "$p"
  run pulse "$p"
  [[ "$output" == *'started —'* ]] || false
  [[ "$output" != *'contract allows helpers'* ]] || false
  printf '# Punch List\n\n## Contract\n\n- Use at most one helper.\n\n## Items\n- [ ] **3. Third.**\n' >"$p/.nightshift/punch-list.md"
  run pulse "$p"
  [[ "$output" == *'the contract allows helpers: before you start it, hand any open item that touches other files and needs nothing from this one to a helper with `ns start-helper --item <id> --host <host>`'* ]] || false
  # A helper of that shift reads the same contract and is not told to hand items out.
  h="$(two_runs pulse-helper-run)"
  printf '# Punch List\n\n## Contract\n\n- Use at most one helper.\n\n## Items\n- [ ] **1. a first.** <!-- id: ab12 -->\n' >"$h/.nightshift/runs/a/punch-list.md"
  helper_run "$h" a ab12 "" >/dev/null
  run env NIGHTSHIFT_RUN=a-helper-ab12 bash -c '. "$1"; . "$2"; ns_pulse_receipts_notice "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$h"
  [[ "$output" == *'started —'* ]] || false
  [[ "$output" != *'contract allows helpers'* ]] || false
}

@test "with a helper on the other items, an item with no receipt yet is not overdue, on both hosts" {
  p="$(two_runs pulse-waiting)"
  printf '## Items\n- [ ] **1. Handed out.** <!-- id: ab12 -->\n- [ ] **2. Not started.** <!-- id: cd34 -->\n' \
    >"$p/.nightshift/runs/a/punch-list.md"
  mkdir -p "$p/.nightshift/runs/a/run/usage"
  printf '%s\tarm\t\n' "$(($(date +%s) - 25 * 60))" >"$p/.nightshift/runs/a/run/usage/marks.tsv"
  win_due() {
    NIGHTSHIFT_RUN=a NS_MODULE="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1" NS_WS="$p" \
      pwsh -NoProfile -NonInteractive -Command 'Import-Module $env:NS_MODULE -Force -DisableNameChecking; Get-NSPulseReportDue (Join-Path $env:NS_WS ".nightshift") $env:NS_WS'
  }
  sleep 300 3>&- &
  hpid=$!
  helper_run "$p" a ab12 "$hpid" >/dev/null
  held="$(NIGHTSHIFT_RUN=a due "$p" || :)"
  held_ps=""
  if command -v pwsh >/dev/null 2>&1; then held_ps="$(win_due)"; fi
  kill "$hpid"
  wait "$hpid" 2>/dev/null || :
  [ -z "$held" ] || { echo "$held"; return 1; }
  [ -z "$held_ps" ] || { echo "$held_ps"; return 1; }
  # With no helper running, the open item is the coordinator's and its receipt is due.
  [[ "$(NIGHTSHIFT_RUN=a due "$p")" == *'progress update due for 1. Handed out.'* ]] || false
}
