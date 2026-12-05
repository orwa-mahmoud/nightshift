load ../helpers

setup() {
  WATCHMAN="$BATS_TEST_DIRNAME/../../plugins/nightshift/runtime/cursor/watchman.sh"
  P="$BATS_TEST_TMPDIR/proj"
  mkdir -p "$P/.nightshift"
  cp "$BATS_TEST_DIRNAME/../../plugins/nightshift/config/nightshift-rules-template.json" "$P/.nightshift/rules.json"
  printf '## Items\n- [ ] **1.**\n' >"$P/.nightshift/punch-list.md"
  # Cursor names no scope for a session's permissions, so the shipped inherit setting has nothing
  # to inherit and a revival refuses. A site that means to be revived says which scope a revival
  # may use, and these tests are about reviving.
  jq '.recovery.launchScope = "host-default"' "$P/.nightshift/rules.json" >"$P/.nightshift/r.json"
  mv "$P/.nightshift/r.json" "$P/.nightshift/rules.json"
  : >"$P/.nightshift/.shift-armed"
  printf 'origin-ide\n%s\n\n\ncursor\n' "$BATS_TEST_TMPDIR/origin.jsonl" >"$P/.nightshift/.shift-session"
  : >"$BATS_TEST_TMPDIR/origin.jsonl"

  BIN="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$BIN"
  cat >"$BIN/tick.sh" <<'STUB'
#!/usr/bin/env bash
echo "called $NIGHTSHIFT_REVIVAL" >>.nightshift/agent-calls
if ! grep -qE '^- \[ \]' .nightshift/punch-list.md \
  || { [ -f .nightshift/deadline ] && [ "$(date +%s)" -ge "$(tr -d '[:space:]' <.nightshift/deadline)" ]; }; then
  : >.nightshift/.ended
  rm -f .nightshift/.shift-armed .nightshift/.shift-lease
  exit 0
fi
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
STUB
  cat >"$BIN/agent" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${AGENT_LOG:-/tmp/agent-argv}"
if [ "$1" = "create-chat" ]; then
  printf 'minted-from-agent\n'
  exit 0
fi
exit 0
STUB
  chmod +x "$BIN"/*.sh "$BIN/agent"
}

watch() {
  env NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --agent "bash $BIN/tick.sh" "$@"
}

calls() { grep -c called "$P/.nightshift/agent-calls" 2>/dev/null || echo 0; }

stale_pulse() {
  local sid="${1:-origin-ide}"
  printf '%s %s\n' "$(($(date +%s) - 100000))" "$sid" >"$P/.nightshift/.shift-pulse"
}

@test "interval 0 is the disabled spelling: exits at once, arms nothing" {
  run "$WATCHMAN" --project "$P" --interval 0
  [ "$status" -eq 0 ]
  [ ! -f "$P/.nightshift/.watchman" ]
}

@test "a claude-owned shift stands the cursor watchman down" {
  printf 'sid\n\n\n\nclaude\n' >"$P/.nightshift/.shift-session"
  run watch --max-wakes 1
  [ "$status" -eq 0 ]
  [ "$(calls)" -eq 0 ]
  grep -q 'owned by claude' "$P/.nightshift/shift-log.md"
}

@test "a clean session end stands it down" {
  echo 'clean session end (user_close)' >"$P/.nightshift/.session-end"
  run watch --agent "bash $BIN/tick.sh" --max-wakes 3
  [ "$status" -eq 0 ]
  grep -q 'the owner closed it' "$P/.nightshift/shift-log.md"
  [ "$(calls)" -eq 0 ]
}

@test "empty pid with no pulse on the first wake stands by" {
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 0 ]
  [ ! -f "$P/.nightshift/.shift-worker" ]
  if grep -q 'minting a CLI worker' "$P/.nightshift/shift-log.md"; then
    return 1
  fi
}

@test "a stale pulse with no growth and no session-end mints a CLI worker then resumes it" {
  stale_pulse
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -ge 1 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "minted-cli-worker" ]
  [ "$(sed -n 1p "$P/.nightshift/.shift-session")" = "origin-ide" ]
  grep -q 'minting a CLI worker' "$P/.nightshift/shift-log.md"
  grep -q 'agent --resume="minted-cli-worker"' "$P/.nightshift/parking-lot.md"
  grep -q 'run this in a terminal' "$P/.nightshift/parking-lot.md"
  grep -q 'ask Nightshift to stop' "$P/.nightshift/parking-lot.md"
}

@test "a missing pulse with an old enough armed marker mints a CLI worker" {
  touch -t 202001010000 "$P/.nightshift/.shift-armed"
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -ge 1 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "minted-cli-worker" ]
  grep -q 'minting a CLI worker' "$P/.nightshift/shift-log.md"
}

@test "a live lease pid stands by even if the pulse is stale" {
  stale_pulse
  start="$(ps -o lstart= -p $$ | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')"
  printf 'origin-ide\ncursor\n1\n\n%s\n%s\n' "$$" "$start" >"$P/.nightshift/.shift-lease"
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 0 ]
  [ ! -f "$P/.nightshift/.shift-worker" ]
}

@test "mint-failed skips create-chat and still resumes an existing worker" {
  stale_pulse
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  : >"$P/.nightshift/.mint-failed"
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "kept-cli-worker" ]
  [ -f "$AGENT_LOG" ]
  grep -q 'resume=kept-cli-worker' "$AGENT_LOG"
  if grep -q 'create-chat' "$AGENT_LOG"; then
    return 1
  fi
}

@test "a second wake resumes the stored CLI worker instead of minting again" {
  stale_pulse
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "kept-cli-worker" ]
  grep -q 'resuming CLI worker kept-cli-worker' "$P/.nightshift/shift-log.md"
  if grep -q 'minting a CLI worker' "$P/.nightshift/shift-log.md"; then
    return 1
  fi
}

@test "the live agent binary never receives the origin IDE conversation id" {
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  [ -f "$AGENT_LOG" ]
  grep -q 'create-chat' "$AGENT_LOG"
  grep -q 'resume=minted-from-agent' "$AGENT_LOG"
  if grep -q 'origin-ide' "$AGENT_LOG"; then
    return 1
  fi
  # The stub exits without moving the shift, so the minted id is not left as the owner.
  [ ! -e "$P/.nightshift/.shift-worker" ]
}

@test "a CLI-store origin is recorded as the worker without minting a new id" {
  cli_transcript="$BATS_TEST_TMPDIR/.cursor/chats/cli-origin/chat.jsonl"
  mkdir -p "$(dirname "$cli_transcript")"
  : >"$cli_transcript"
  printf 'cli-origin\n%s\n\n\ncursor\n' "$cli_transcript" >"$P/.nightshift/.shift-session"
  stale_pulse cli-origin
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "cli-origin" ]
  [ "$(sed -n 1p "$P/.nightshift/.shift-session")" = "cli-origin" ]
}

# Disarm is total on every host: with the marker gone there is no shift to revive.
@test "a missing armed marker stands the cursor watchman down" {
  rm -f "$P/.nightshift/.shift-armed"
  run watch --max-wakes 3
  [ "$status" -eq 0 ]
  [ "$(calls)" -eq 0 ]
  grep -qF 'watchman: the armed marker is gone — standing down' "$P/.nightshift/shift-log.md"
  [ "$(sed -n 1p "$P/.nightshift/.watch-reason" | tr -d '[:space:]')" = "owner-disarm" ]
  [ ! -e "$P/.nightshift/.shift-armed" ]
}

# A site that inherits a recorded scope it cannot read refuses before it mints: a chat no
# revival runs must not be recorded as the worker the origin tab is pointed at.
@test "an unrecorded Cursor scope is refused once, then left alone, including the clock-out" {
  jq '.recovery.launchScope = "inherit-recorded-scope"' "$P/.nightshift/rules.json" >"$P/.nightshift/r.json"
  mv "$P/.nightshift/r.json" "$P/.nightshift/rules.json"
  printf '## Items\n- [x] **1.**\n' >"$P/.nightshift/punch-list.md"
  stale_pulse
  run env PATH="$BIN:$PATH" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 2
  [ "$status" -eq 7 ]
  [ "$(grep -c 'Recovery cannot restore this configured scope' "$P/.nightshift/shift-log.md")" -eq 1 ]
  [ "$(grep -c 'unattended revival and watchman clock-out are stuck' "$P/.nightshift/parking-lot.md")" -eq 1 ]
  [ "$(sed -n 1p "$P/.nightshift/.watch-reason" | tr -d '[:space:]')" = recovery-stuck ]
  if grep -q 'spawning the clock-out' "$P/.nightshift/shift-log.md"; then return 1; fi
  [ ! -e "$P/.nightshift/.shift-worker" ]
}

@test "a mid-shift host-default clears a stuck Cursor revival" {
  printf 'recovery-stuck\nunavailable:unrecorded\n' >"$P/.nightshift/.watch-reason"
  run env PATH="$BIN:$PATH" NIGHTSHIFT_WATCH_SLEEP=0 \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(sed -n 1p "$P/.nightshift/.watch-reason" | tr -d '[:space:]')" != recovery-stuck ]
  if grep -q 'stay refused until recovery.launchScope changes' "$P/.nightshift/shift-log.md"; then return 1; fi
}

@test "an unavailable launch scope refuses without minting or recording a worker" {
  jq '.recovery.launchScope = "inherit-recorded-scope"' "$P/.nightshift/rules.json" >"$P/.nightshift/r.json"
  mv "$P/.nightshift/r.json" "$P/.nightshift/rules.json"
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  grep -q 'Recovery cannot restore this configured scope' "$P/.nightshift/shift-log.md"
  [ ! -e "$P/.nightshift/.shift-worker" ]
  [ ! -e "$AGENT_LOG" ]
}

@test "a host-default launch scope mints, records the worker, and launches it" {
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  grep -q 'reviving under launch scope host-default' "$P/.nightshift/shift-log.md"
  grep -q '^create-chat' "$AGENT_LOG"
  grep -q 'resume=minted-from-agent' "$AGENT_LOG"
}

# The origin tab can come back while create-chat runs; a revival launched then would fence it.
@test "a session that comes back while the worker is minted is not revived over" {
  stale_pulse
  cat >"$BIN/agent" <<STUB
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"$P/.nightshift/agent-argv"
if [ "\$1" = "create-chat" ]; then
  printf '%s origin-ide\n' "\$(date +%s)" >"$P/.nightshift/.shift-pulse"
  printf 'minted-late\n'
fi
exit 0
STUB
  run env PATH="$BIN:$PATH" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  grep -q 'session activity while the CLI worker was minted' "$P/.nightshift/shift-log.md"
  [ ! -e "$P/.nightshift/.shift-worker" ]
  if grep -q -- '--resume' "$P/.nightshift/agent-argv"; then
    return 1
  fi
  [ "$(grep -c 'resume attempt' "$P/.nightshift/shift-log.md")" -eq 1 ]
}

@test "a fresh worker id is dropped when its revival cannot take the lease" {
  stale_pulse
  printf 'not a lease\n' >"$P/.nightshift/.shift-lease"
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  grep -q 'process lease transfer failed' "$P/.nightshift/shift-log.md"
  [ ! -e "$P/.nightshift/.shift-worker" ]
  [ "$(calls)" -eq 0 ]
}



# `agent -p` runs no stop hook, so the gate never holds a headless worker: it exits when its
# turn ends. The watchman relaunches it while each run ticks a box.
@test "a headless worker that exits with open boxes is relaunched while it makes progress" {
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n- [ ] **3.**\n' >"$P/.nightshift/punch-list.md"
  stale_pulse
  run watch --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 3 ]
  [ "$(grep -c 'exited with .* open — relaunching it' "$P/.nightshift/shift-log.md")" -eq 2 ]
  [ "$(grep -c '^- \[ \]' "$P/.nightshift/punch-list.md")" -eq 0 ]
}

@test "a relaunched worker that ticks nothing hands the site back to the wake cycle" {
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n- [ ] **3.**\n' >"$P/.nightshift/punch-list.md"
  cat >"$BIN/once.sh" <<'STUB'
#!/usr/bin/env bash
echo "called" >>.nightshift/agent-calls
[ "$(grep -c called .nightshift/agent-calls)" -eq 1 ] || exit 0
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
STUB
  chmod +x "$BIN/once.sh"
  stale_pulse
  run watch --agent "bash $BIN/once.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 2 ]
  [ "$(grep -c 'relaunching it' "$P/.nightshift/shift-log.md")" -eq 1 ]
}

@test "a stop-work order ends the relaunches" {
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n- [ ] **3.**\n' >"$P/.nightshift/punch-list.md"
  cat >"$BIN/stop.sh" <<'STUB'
#!/usr/bin/env bash
echo "called" >>.nightshift/agent-calls
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
printf 'owner\n' >.nightshift/STOP
STUB
  chmod +x "$BIN/stop.sh"
  stale_pulse
  run watch --agent "bash $BIN/stop.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 1 ]
}

@test "a revival and a relaunch pass the recorded model and flags" {
  printf 'model=composer-2\nforce=1\ntrust=1\n' >"$P/.nightshift/.cursor-launch"
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n' >"$P/.nightshift/punch-list.md"
  cat >"$BIN/agent" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${AGENT_LOG:-/tmp/agent-argv}"
if [ "$1" = "--list-models" ]; then
  printf 'composer-2\n'
  exit 0
fi
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
exit 0
STUB
  chmod +x "$BIN/agent"
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(grep -c -- '--resume=kept-cli-worker' "$AGENT_LOG")" -eq 2 ]
  [ "$(grep -c -- '--output-format stream-json' "$AGENT_LOG")" -eq 2 ]
  [ "$(grep -c -- '--model composer-2' "$AGENT_LOG")" -eq 2 ]
  [ "$(grep -c -- '--force' "$AGENT_LOG")" -eq 2 ]
  [ "$(grep -c -- '--trust' "$AGENT_LOG")" -eq 2 ]
}

@test "a shift with no recorded flags keeps the CLI model and force and passes trust" {
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  grep -q -- '--resume=kept-cli-worker' "$AGENT_LOG"
  if grep -q -- '--model\|--force' "$AGENT_LOG"; then return 1; fi
  grep -q -- '--trust' "$AGENT_LOG"
  grep -qF 'use the CLI default' "$P/.nightshift/shift-log.md"
}

@test "an unavailable model is left off and the host default is used" {
  printf 'model=missing-model\nforce=1\ntrust=1\n' >"$P/.nightshift/.cursor-launch"
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  cat >"$BIN/agent" <<'STUB'
#!/usr/bin/env bash
if [ "$1" = "--list-models" ]; then
  printf 'other-model\n'
  exit 0
fi
printf '%s\n' "$*" >>"${AGENT_LOG:-/tmp/agent-argv}"
exit 0
STUB
  chmod +x "$BIN/agent"
  stale_pulse
  AGENT_LOG="$P/.nightshift/agent-argv"
  run env PATH="$BIN:$PATH" AGENT_LOG="$AGENT_LOG" NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1
  [ "$status" -eq 7 ]
  grep -qF 'using the CLI default' "$P/.nightshift/shift-log.md"
  grep -qF 'missing-model is not available' "$P/.nightshift/parking-lot.md"
  grep -qF 'host default' "$P/.nightshift/parking-lot.md"
  [ "$(grep -c 'missing-model is not available' "$P/.nightshift/parking-lot.md")" -eq 1 ]
  [ "$(grep -c -- '--force' "$AGENT_LOG")" -ge 1 ]
  [ "$(grep -c -- '--trust' "$AGENT_LOG")" -ge 1 ]
  if grep -q -- '--model' "$AGENT_LOG"; then return 1; fi
  if grep -q 'other-model' "$AGENT_LOG"; then return 1; fi
}

noop_agent() {
  cat >"$BIN/noop.sh" <<'STUB'
#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
exit 0
STUB
  chmod +x "$BIN/noop.sh"
}

morning_receipt() {
  find "$P/.nightshift/receipts" -name 'morning-*.md' -type f 2>/dev/null | head -n 1
}

@test "a ticked shift whose worker ends without a stop hook clocks out on the next wake" {
  noop_agent
  printf '## Items\n- [x] **1.**\n' >"$P/.nightshift/punch-list.md"
  stale_pulse
  run watch --agent "bash $BIN/noop.sh" --max-wakes 1
  [ "$status" -eq 0 ]
  [ "$(calls)" -eq 0 ]
  [ -f "$P/.nightshift/.ended" ]
  [ ! -L "$P/.nightshift/.ended" ]
  [ ! -e "$P/.nightshift/.shift-armed" ]
  [ -n "$(morning_receipt)" ]
  grep -qF 'watchman: clocking out' "$P/.nightshift/shift-log.md"
  if grep -q 'spawning the clock-out' "$P/.nightshift/shift-log.md"; then return 1; fi
}

@test "a stop-work order clocks out when the session is gone" {
  noop_agent
  printf 'owner stop\n' >"$P/.nightshift/STOP"
  stale_pulse
  run watch --agent "bash $BIN/noop.sh" --max-wakes 1
  [ "$status" -eq 0 ]
  [ "$(calls)" -eq 0 ]
  [ -f "$P/.nightshift/.ended" ]
  [ ! -e "$P/.nightshift/.shift-armed" ]
  [ -n "$(morning_receipt)" ]
  grep -qF 'watchman: clocking out' "$P/.nightshift/shift-log.md"
}

@test "a clock-out that cannot take the site lock names the reason" {
  noop_agent
  printf '## Items\n- [x] **1.**\n' >"$P/.nightshift/punch-list.md"
  stale_pulse
  sleep 30 &
  holder=$!
  mkdir -p "$P/.nightshift/.lock.d"
  printf '%s' "$holder" >"$P/.nightshift/.lock.d/pid"
  run watch --agent "bash $BIN/noop.sh" --max-wakes 1
  kill "$holder" 2>/dev/null || true
  [ "$status" -eq 0 ]
  [ ! -e "$P/.nightshift/.ended" ]
  [ -f "$P/.nightshift/.shift-armed" ]
  grep -qF 'clock-out refused: site lock' "$P/.nightshift/shift-log.md"
  if grep -q 'returned without releasing' "$P/.nightshift/shift-log.md"; then return 1; fi
}

@test "an open shift is never clocked out by the direct path" {
  noop_agent
  stale_pulse
  run watch --agent "bash $BIN/noop.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ ! -e "$P/.nightshift/.ended" ]
  [ -f "$P/.nightshift/.shift-armed" ]
  if grep -qF 'watchman: clocking out' "$P/.nightshift/shift-log.md"; then return 1; fi
}

@test "a ticked shift whose session is still working is not clocked out" {
  noop_agent
  printf '## Items\n- [x] **1.**\n' >"$P/.nightshift/punch-list.md"
  printf '%s origin-ide\n' "$(date +%s)" >"$P/.nightshift/.shift-pulse"
  run watch --agent "bash $BIN/noop.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(calls)" -eq 0 ]
  [ ! -e "$P/.nightshift/.ended" ]
  [ -f "$P/.nightshift/.shift-armed" ]
}

@test "watchAgent stays a verbatim command" {
  printf 'model=composer-2\nforce=1\ntrust=1\n' >"$P/.nightshift/.cursor-launch"
  printf 'kept-cli-worker\n' >"$P/.nightshift/.shift-worker"
  cat >"$BIN/verbatim.sh" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>.nightshift/agent-argv
exit 0
STUB
  chmod +x "$BIN/verbatim.sh"
  stale_pulse
  run env NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --max-wakes 1 --agent "bash $BIN/verbatim.sh"
  [ "$status" -eq 7 ]
  [ -f "$P/.nightshift/agent-argv" ]
  if grep -q -- '--model\|--force\|--trust' "$P/.nightshift/agent-argv"; then return 1; fi
}

clean_shift_env() {
  env -u NIGHTSHIFT_REVIVAL -u NIGHTSHIFT_LEASE_NONCE -u NIGHTSHIFT_LEASE_GENERATION \
    -u NIGHTSHIFT_WORKER_MARK -u NIGHTSHIFT_RUN "$@"
}

@test "a revival that does nothing gives the chat back" {
  cat >"$BIN/noop.sh" <<'STUB'
#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
exit 0
STUB
  chmod +x "$BIN/noop.sh"
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n' >"$P/.nightshift/punch-list.md"
  lease_record "$P" origin-ide cursor 1 "" "" ""
  stale_pulse
  run clean_shift_env NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --agent "bash $BIN/noop.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ ! -e "$P/.nightshift/.shift-worker" ]
  [ "$(sed -n 1p "$P/.nightshift/.shift-lease")" = "origin-ide" ]
  [ -z "$(sed -n 4p "$P/.nightshift/.shift-lease")" ]
  [ -z "$(sed -n 5p "$P/.nightshift/.shift-lease")" ]
  if grep -q 'revived in a CLI worker' "$P/.nightshift/parking-lot.md"; then return 1; fi
  run hook_payload "$(jq -nc --arg p "$P" '{conversation_id:"origin-ide",session_id:"origin-ide",cwd:$p,hook_event_name:"stop",status:"completed",loop_count:0}')" \
    clean_shift_env CURSOR_PROJECT_DIR="$P" \
    bash "$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks/run.sh" cursor clock-out-gate
  [ "$status" -eq 0 ]
  printf '%s' "$output" | grep -q 'followup_message'
  [ ! -e "$P/.nightshift/.ended" ]
  run hook_payload "$(jq -nc --arg p "$P" '{tool_name:"Shell",conversation_id:"origin-ide",transcript_path:"",cwd:$p,tool_input:{command:"echo hi"}}')" \
    clean_shift_env CURSOR_PROJECT_DIR="$P" \
    bash "$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks/run.sh" cursor hardhat
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "a revival that ticks an item releases the old chat and names the worker" {
  cat >"$BIN/once.sh" <<'STUB'
#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
[ "$(grep -c called .nightshift/agent-calls)" -eq 1 ] || exit 0
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
STUB
  chmod +x "$BIN/once.sh"
  printf '## Items\n- [ ] **1.**\n- [ ] **2.**\n' >"$P/.nightshift/punch-list.md"
  lease_record "$P" origin-ide cursor 1 "" "" ""
  stale_pulse
  run clean_shift_env NIGHTSHIFT_WATCH_SLEEP=0 NIGHTSHIFT_WATCH_RETRY="0 0" \
    "$WATCHMAN" --project "$P" --interval 20 --agent "bash $BIN/once.sh" --max-wakes 1
  [ "$status" -eq 7 ]
  [ "$(cat "$P/.nightshift/.shift-worker")" = "minted-cli-worker" ]
  [ -n "$(sed -n 4p "$P/.nightshift/.shift-lease")" ]
  [ "$(grep -c '^- \[x\]' "$P/.nightshift/punch-list.md")" -eq 1 ]
  [ "$(grep -c '^- \[ \]' "$P/.nightshift/punch-list.md")" -eq 1 ]
  grep -q 'agent --resume="minted-cli-worker"' "$P/.nightshift/parking-lot.md"
  run hook_payload "$(jq -nc --arg p "$P" '{conversation_id:"origin-ide",session_id:"origin-ide",cwd:$p,hook_event_name:"stop",status:"completed",loop_count:0}')" \
    clean_shift_env CURSOR_PROJECT_DIR="$P" \
    bash "$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks/run.sh" cursor clock-out-gate
  [ "$status" -eq 0 ]
  [ -z "$output" ]
  [ ! -e "$P/.nightshift/.ended" ]
  [ -f "$P/.nightshift/.shift-armed" ]
  run hook_payload "$(jq -nc --arg p "$P" '{tool_name:"Shell",conversation_id:"origin-ide",transcript_path:"",cwd:$p,tool_input:{command:"echo hi"}}')" \
    clean_shift_env CURSOR_PROJECT_DIR="$P" \
    bash "$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks/run.sh" cursor hardhat
  [ "$status" -eq 0 ]
  printf '%s' "$output" | grep -q 'agent --resume='
  printf '%s' "$output" | grep -q 'minted-cli-worker'
}

@test "a removed watchman pidfile stands the Cursor watchman down" {
  cat >"$BIN/unclaim.sh" <<'STUB'
#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
rm -f .nightshift/.watchman
exit 0
STUB
  chmod +x "$BIN/unclaim.sh"
  stale_pulse
  run watch --agent "bash $BIN/unclaim.sh" --max-wakes 2
  [ "$status" -eq 0 ]
  [ "$(calls)" -eq 3 ]
  grep -qF 'watchman: the watchman pidfile is gone — standing down' "$P/.nightshift/shift-log.md"
}
