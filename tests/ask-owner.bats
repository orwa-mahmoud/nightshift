#!/usr/bin/env bats
# The askOwner setting: a shift that asks the owner by phone, and how long it waits for a reply.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
PULSE="$PLUGIN/hooks/shared/pulse-core.sh"
TEMPLATE="$PLUGIN/config/nightshift-rules-template.json"
Q='Use soft-delete for accounts?'

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }
path() { lib ns_layout_path "$1/.nightshift" "$2"; }            # <project> <layout-key>
notice() { lib ns_ask_owner_notice "$1/.nightshift" "$1"; }      # <project>
turn_on() { jq '.askOwner.enabled = true' "$1/.nightshift/rules.json" >"$1/r.tmp" && mv "$1/r.tmp" "$1/.nightshift/rules.json"; }
park() { # <project> <question> — one waiting entry below the rule
  local f; f="$(path "$1" parking-lot)"; mkdir -p "${f%/*}"
  [ -f "$f" ] || printf '# Parking Lot\n\n---\n\n' >"$f"
  printf -- '- %s · default: soft-delete with 30-day purge · waiting for owner · 2026-12-04\n' "$2" >>"$f"
}
age() { # <project> <seconds> — move every first-seen time back
  local f; f="$(path "$1" ask-owner-seen)"
  awk -F'\t' -v OFS='\t' -v s="$2" '{ $1 -= s; print }' "$f" >"$f.t" && mv "$f.t" "$f"
}

@test "the template ships askOwner off with a 10 minute wait, and the reader still loads it" {
  jq -e '.askOwner == {"enabled": false, "waitMinutes": 10}' "$TEMPLATE" >/dev/null
  run bash -c '. "$1"; ns_rules_load "$2" && ns_rules_get_in "$2" askOwner waitMinutes' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = 10 ]
  p="$(new_project ask-default)"
  run lib ns_ask_owner_enabled "$p"
  [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
}

@test "a rules file without the block, or with bad values, reads as off and 10 minutes" {
  p="$(new_project ask-absent)"
  jq 'del(.askOwner)' "$TEMPLATE" >"$p/.nightshift/rules.json"
  run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
  [ "$(lib rule "$p" watchMinutes "")" = 10 ]          # the rest of the file still reads
  jq '.askOwner = {"enabled": "yes", "waitMinutes": 0}' "$TEMPLATE" >"$p/.nightshift/rules.json"
  run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  [ "$(lib ns_ask_owner_wait "$p")" = 10 ]
}

@test "the file turns it on, and the session overrides win over the file" {
  p="$(new_project ask-env)"
  turn_on "$p"
  lib ns_ask_owner_enabled "$p"
  NIGHTSHIFT_ASK_OWNER=0 run lib ns_ask_owner_enabled "$p"; [ "$status" -ne 0 ]
  cp "$TEMPLATE" "$p/.nightshift/rules.json"
  NIGHTSHIFT_ASK_OWNER=1 lib ns_ask_owner_enabled "$p"
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=3 lib ns_ask_owner_wait "$p")" = 3 ]
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=soon lib ns_ask_owner_wait "$p")" = 10 ]
  [ "$(NIGHTSHIFT_ASK_OWNER_WAIT=0 lib ns_ask_owner_wait "$p")" = 10 ]
}

# The deadline, in the pulse.
DUE="No reply from the owner on '$Q' after 10 minutes. Apply your default and close the entry with the no-reply note."
NOTE='Sent you a notification in the app and waited 10 minutes; no reply, so I went with the default.'
due_for() { printf "No reply from the owner on '%s' after 10 minutes. Apply your default and close the entry with the no-reply note." "$1"; }
edit() { sed "$2" "$1" >"$1.t" && mv "$1.t" "$1"; }                 # <file> <sed-script>
overdue() { turn_on "$1"; park "$1" "$Q"; notice "$1" >/dev/null; age "$1" 600; }   # <project>

@test "off: a waiting entry is not timed and no state file is written" {
  p="$(new_project ask-off)"; park "$p" "$Q"
  run notice "$p"; [ "$status" -eq 0 ]; [ -z "$output" ]
  [ ! -e "$(path "$p" ask-owner-seen)" ]
}

@test "the first pulse records the entry and says nothing; one short of the wait is still silent" {
  p="$(new_project ask-first)"; turn_on "$p"; park "$p" "$Q"
  run notice "$p"; [ -z "$output" ]
  grep -q "$(printf '^[0-9][0-9]*\twaiting\t%s$' "$Q")" "$(path "$p" ask-owner-seen)"
  age "$p" 590          # short of the wait by a margin: the clock moves on while the test runs
  run notice "$p"; [ -z "$output" ]
}

@test "after the wait the notice names the question, once" {
  p="$(new_project ask-due)"; turn_on "$p"; park "$p" "$Q"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$DUE" ]
  run notice "$p"; [ -z "$output" ]
}

@test "the wait and the switch follow the session overrides" {
  p="$(new_project ask-env-3)"; park "$p" "$Q"
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=3 notice "$p"; age "$p" 180
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=3 run notice "$p"
  [[ "$output" == *'after 3 minutes. Apply your default and close the entry with the no-reply note.' ]] || false
  p="$(new_project ask-env-1)"; park "$p" "$Q"
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=1 notice "$p"; age "$p" 60
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=1 run notice "$p"
  [[ "$output" == *'after 1 minute. Apply your default'* ]] || false
  p="$(new_project ask-env-0)"; turn_on "$p"; park "$p" "$Q"
  NIGHTSHIFT_ASK_OWNER=0 run notice "$p"; [ -z "$output" ]
}

@test "a question is forgotten once its marker is gone" {
  p="$(new_project ask-gone)"; turn_on "$p"; park "$p" "$Q"; notice "$p"
  lot="$(path "$p" parking-lot)"; f="$(path "$p" ask-owner-seen)"
  edit "$lot" "s/waiting for owner/$NOTE/"
  run notice "$p"; [ -z "$output" ]
  if [ -e "$f" ]; then run grep -F "$Q" "$f"; [ "$status" -ne 0 ]; fi
  run lib ns_snag_open_lines "$lot"; [[ "$output" == *"$Q"* ]] || false
  edit "$lot" "s/$NOTE/waiting for owner/"
  notice "$p"; age "$p" 590                          # a fresh wait, still running
  run notice "$p"; [ -z "$output" ]
}

@test "an answered entry is forgotten even with the marker still on it" {
  p="$(new_project ask-answered)"; turn_on "$p"; park "$p" "$Q"; notice "$p"
  edit "$(path "$p" parking-lot)" '/^- /s/$/ · answered by owner: hard-delete/'
  age "$p" 600
  run notice "$p"; [ -z "$output" ]
  f="$(path "$p" ask-owner-seen)"
  if [ -e "$f" ]; then run grep -F "$Q" "$f"; [ "$status" -ne 0 ]; fi
}

@test "two waiting entries each get a line, and one already told is not repeated" {
  p="$(new_project ask-two)"; overdue "$p"
  run notice "$p"; [ "$output" = "$DUE" ]
  park "$p" 'Rename the public id field?'; notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$(due_for 'Rename the public id field?')" ]
}

@test "the same question twice is one timer and one notice" {
  p="$(new_project ask-twice)"; turn_on "$p"; park "$p" "$Q"; park "$p" "$Q"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$DUE" ]
  [ "$(wc -l <"$(path "$p" ask-owner-seen)" | tr -d ' ')" -eq 1 ]
}

@test "a reworded question starts a fresh wait and the old one is forgotten" {
  p="$(new_project ask-reworded)"; overdue "$p"
  edit "$(path "$p" parking-lot)" 's/Use soft-delete for accounts?/Soft-delete accounts?/'
  run notice "$p"; [ -z "$output" ]
  f="$(path "$p" ask-owner-seen)"
  [ "$(wc -l <"$f" | tr -d ' ')" -eq 1 ]
  grep -q "$(printf '^[0-9][0-9]*\twaiting\tSoft-delete accounts?$')" "$f"
}

@test "the marker on a wrapped line, an apostrophe and a tab in the question, and CRLF endings are all timed" {
  p="$(new_project ask-wrapped)"; turn_on "$p"
  lot="$(path "$p" parking-lot)"; mkdir -p "${lot%/*}"
  printf '# Parking Lot\n\n---\n\n- Keep the owner'"'"'s legacy ids?\n  · waiting for owner · 2026-12-04\n' >"$lot"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$(due_for "Keep the owner's legacy ids?")" ]
  p="$(new_project ask-tab)"; turn_on "$p"; tq="$(printf 'Use\tsoft-delete for accounts?')"; park "$p" "$tq"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$(due_for "$tq")" ]
  p="$(new_project ask-crlf)"; turn_on "$p"
  lot="$(path "$p" parking-lot)"; mkdir -p "${lot%/*}"
  printf '# Parking Lot\r\n\r\n---\r\n\r\n- %s · default: soft-delete · waiting for owner · 2026-12-04\r\n' "$Q" >"$lot"
  notice "$p"; age "$p" 600
  run notice "$p"; [ "$output" = "$DUE" ]
  [[ "$output" != *$'\r'* ]] || false
}

@test "text above the rule and a paragraph that is not a bullet are never timed" {
  p="$(new_project ask-prose)"; turn_on "$p"
  lot="$(path "$p" parking-lot)"; mkdir -p "${lot%/*}"
  printf '# Parking Lot\n\nPark a question here · waiting for owner\n\n---\n\nA stray paragraph · waiting for owner\n' >"$lot"
  run notice "$p"; [ -z "$output" ]
  [ ! -e "$(path "$p" ask-owner-seen)" ]
}

@test "a damaged or linked state file keeps the pulse silent and is never written through" {
  p="$(new_project ask-damaged)"; turn_on "$p"; park "$p" "$Q"
  f="$(path "$p" ask-owner-seen)"; mkdir -p "${f%/*}"
  printf 'soon\twaiting\t%s\nno tabs at all\n' "$Q" >"$f"
  run notice "$p"; [ "$status" -eq 0 ]; [ -z "$output" ]
  grep -q "$(printf '^[0-9][0-9]*\twaiting\t%s$' "$Q")" "$f"
  p="$(new_project ask-linked)"; turn_on "$p"; park "$p" "$Q"
  f="$(path "$p" ask-owner-seen)"; mkdir -p "${f%/*}"
  printf '1\twaiting\t%s\n' "$Q" >"$BATS_TEST_TMPDIR/elsewhere"
  cp "$BATS_TEST_TMPDIR/elsewhere" "$BATS_TEST_TMPDIR/elsewhere.before"
  ln -s "$BATS_TEST_TMPDIR/elsewhere" "$f"
  run notice "$p"; [ "$status" -eq 0 ]; [ -z "$output" ]
  cmp "$BATS_TEST_TMPDIR/elsewhere" "$BATS_TEST_TMPDIR/elsewhere.before"
  [ -L "$f" ]
}

@test "a held site lock leaves this pulse silent and the next one gives the notice" {
  p="$(new_project ask-locked)"; overdue "$p"
  lib ns_lock "$p/.nightshift"
  # The lock records the pid of the shell that took it, which has exited; hold it for this test's
  # own process instead, so the pulse cannot break it as a dead holder's.
  printf '%s' "$$" >"$(path "$p" lock)/pid"
  run notice "$p"; [ -z "$output" ]
  grep -q "$(printf '^[0-9][0-9]*\twaiting\t%s$' "$Q")" "$(path "$p" ask-owner-seen)"
  lib ns_unlock "$p/.nightshift"
  run notice "$p"; [ "$output" = "$DUE" ]
}

@test "a stop-work order, a site that is not armed, and a helper run are silent" {
  p="$(new_project ask-stop)"; overdue "$p"
  f="$(path "$p" ask-owner-seen)"; cp "$f" "$f.before"
  : >"$(path "$p" stop)"
  run notice "$p"; [ -z "$output" ]; cmp "$f" "$f.before"
  rm -f "$(path "$p" stop)" "$(path "$p" armed)"
  run notice "$p"; [ -z "$output" ]; cmp "$f" "$f.before"
  w="$(runs_site ask-helper)"; turn_on "$w"
  mkdir -p "$w/.nightshift/runs/a/run"; : >"$w/.nightshift/runs/a/run/.shift-armed"
  export NIGHTSHIFT_RUN=a
  park "$w" "$Q"; notice "$w"; age "$w" 600
  f="$(path "$w" ask-owner-seen)"; cp "$f" "$f.before"
  h="$(helper_run "$w" a ab12 "")"
  NIGHTSHIFT_RUN="$h" run notice "$w"; [ -z "$output" ]; cmp "$f" "$f.before"
  run notice "$w"; [ "$output" = "$DUE" ]                # the parent run itself times it
}

@test "switched off mid-wait: silent, and the state file is left alone" {
  p="$(new_project ask-switched)"; overdue "$p"
  f="$(path "$p" ask-owner-seen)"; cp "$f" "$f.before"
  NIGHTSHIFT_ASK_OWNER=0 run notice "$p"; [ -z "$output" ]
  cmp "$f" "$f.before"
}

@test "the timer never runs notifyCommand" {
  p="$(new_project ask-no-ring)"; overdue "$p"
  NIGHTSHIFT_NOTIFY_CMD="touch $BATS_TEST_TMPDIR/rang" run bash -c '. "$1"; . "$2"; ns_pulse_notices "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$p"
  [[ "$output" == *"$DUE"* ]] || false
  [ ! -e "$BATS_TEST_TMPDIR/rang" ]
}

@test "the pulse carries the notice after the owner's messages and before the receipt lines" {
  p="$(two_runs ask-order)"; export NIGHTSHIFT_RUN=a      # messages live in a run's inbox
  overdue "$p"                                             # run a's punch list has an open item
  lib ns_message_append "$p/.nightshift" Owner hello
  run bash -c '. "$1"; . "$2"; ns_pulse_notices "$3/.nightshift" "$3"' _ "$LIB" "$PULSE" "$p"
  m="$(printf '%s\n' "$output" | grep -n 'The owner sent this shift a message' | cut -d: -f1)"
  a="$(printf '%s\n' "$output" | grep -n 'No reply from the owner on' | cut -d: -f1)"
  r="$(printf '%s\n' "$output" | grep -n 'receipts: item' | cut -d: -f1)"
  [ -n "$m" ] && [ -n "$a" ] && [ -n "$r" ]
  [ "$m" -lt "$a" ] && [ "$a" -lt "$r" ]
}

@test "the timer path has no jq and no python" {
  ! grep -nE 'jq|python' "$PLUGIN/lib/messages.sh" || false
}

@test "both runtimes give the same notice for the same parking lot, and share one state file" {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
  p="$(new_project ask-parity)"; turn_on "$p"; park "$p" "$Q"; park "$p" "Keep the owner's legacy ids?"
  notice "$p"; age "$p" 600                       # bash records, PowerShell reads the same rows
  got="$(NS_MODULE="$PLUGIN/lib/Nightshift.psm1" NS_WS="$p" pwsh -NoProfile -NonInteractive -Command \
    '[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false); Import-Module $env:NS_MODULE -Force -DisableNameChecking; Get-NSAskOwnerNotice -NightshiftDir (Join-Path $env:NS_WS ".nightshift") -Workspace $env:NS_WS')"
  [ "$(printf '%s\n' "$got" | tr -d '\r' | wc -l | tr -d ' ')" -eq 2 ]
  [[ "$got" == *"No reply from the owner on '$Q' after 10 minutes."* ]] || false
  run notice "$p"; [ -z "$output" ]                # bash sees PowerShell's `told`
}

@test "the two runtimes carry the same marker" {
  grep -qF "NS_ASK_OWNER_WAITING='waiting for owner'" "$PLUGIN/lib/messages.sh"
  grep -qF "\$script:NSAskOwnerWaiting = 'waiting for owner'" "$PLUGIN/lib/Nightshift.08.ps1"
}

@test "only a host that can carry a reply back names a ping tool" {
  grep -qxF "NS_HOST_OWNER_PING='PushNotification'" "$PLUGIN/hosts/claude.sh"
  for h in codex cursor antigravity; do
    if grep -q 'NS_HOST_OWNER_PING' "$PLUGIN/hosts/$h.sh"; then return 1; fi
  done
  grep -qF '`NS_HOST_OWNER_PING`' "$PLUGIN/hosts/README.md"
}

SKILLS="$PLUGIN/skills"
flat() { tr '\n' ' ' <"$1" | tr -s ' '; }

@test "the shift skill carries the whole phone-question procedure, with the runtime's own marker" {
  s="$(flat "$SKILLS/nightshift/SKILL.md")"
  marker="$(bash -c '. "$1"; printf %s "$NS_ASK_OWNER_WAITING"' _ "$LIB")"
  [[ "$s" == *"· $marker"* ]] || false
  [[ "$s" == *'**Asking by phone.**'* ]] || false
  [[ "$s" == *'ask-owner on'* ]] || false
  [[ "$s" == *'under 200 characters'* ]] || false
  [[ "$s" == *'Sent you a notification in the app and waited <N> minutes; no reply, so I went with the default.'* ]] || false
  [[ "$s" == *'no reply channel: could not reach your phone, went with the default'* ]] || false
  [[ "$s" == *'answered by owner: <decision>'* ]] || false
  [[ "$s" == *'never idle'* ]] || false
  [[ "$s" == *'A helper never pings'* ]] || false
  [[ "$s" == *'The question tool stays closed'* ]] || false
  [[ "$s" == *'Before clocking out, close every entry still marked `waiting for owner`'* ]] || false
}

@test "direct mode says which decisions ping and that a reply cannot widen the boundary" {
  d="$(flat "$SKILLS/nightshift/references/shift/direct-mode-decisions.md")"
  [[ "$d" == *'data model, public API, behaviour users rely on'* ]] || false
  [[ "$d" == *'Library picks, naming and internal structure never ping'* ]] || false
  [[ "$d" == *'a phone reply cannot authorise them'* ]] || false
}

@test "Start relays the verdict, Setup offers the switch, Customize lists the knobs" {
  [[ "$(flat "$SKILLS/start/SKILL.md")" == *'`ask-owner` verdict'* ]] || false
  grep -qF '| Phone questions | off |' "$SKILLS/setup/SKILL.md"
  grep -qF '`askOwner.enabled`, `askOwner.waitMinutes`' "$SKILLS/customize/SKILL.md"
  # The shift skill stays host-neutral: the tool's name reaches the model through the preflight verdict.
  if grep -n 'PushNotification' "$SKILLS/nightshift/SKILL.md"; then return 1; fi
}

@test "the docs name the setting, both overrides, the default wait and the fallback" {
  k="$BATS_TEST_DIRNAME/../docs/knobs.md"; h="$BATS_TEST_DIRNAME/../docs/how-it-works.md"
  grep -qF '| `NIGHTSHIFT_ASK_OWNER` |' "$k"
  grep -qF '| `NIGHTSHIFT_ASK_OWNER_WAIT` |' "$k"
  grep -qF '### Ask the owner by phone' "$k"
  grep -qF '"askOwner": {' "$k"
  grep -qF 'waiting for owner' "$k"
  tr '\n' ' ' <"$h" | grep -qF '`askOwner`'
  tr '\n' ' ' <"$h" | grep -qF 'knobs.md#ask-the-owner-by-phone'
}
