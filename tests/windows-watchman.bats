load helpers

HELPER="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/watchman.ps1"
CLAUDE="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/claude/watchman.sh"
CODEX="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/codex/watchman.sh"
LOOP="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/shared/watchman-loop.sh"
OWNERSHIP="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/ownership.sh"
PSM1="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/Nightshift.psm1"

@test "Windows watchman unreadable-rules names Setup like POSIX" {
  grep -qF 'watchMinutes missing or not whole minutes' "$LOOP"
  grep -qF 'watchMinutes missing or not whole minutes' "$HELPER"
  grep -qF '%s absent or incomplete; %s' "$LOOP"
  grep -qF "SETUP_HINT='run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex" "$LOOP"
  grep -qF "\$(Get-NSLayoutName \$ns 'rules') absent or incomplete; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)" "$HELPER"
}

@test "watchmen never add bypass flags or broad sandbox grants" {
  for f in "$LOOP" "$CLAUDE" "$CODEX" "$HELPER"; do
    if grep -qE -- '--dangerously-skip-permissions|--yolo|--trust|danger-full-access' "$f"; then
      echo "watchman adds bypass permissions: $f"
      return 1
    fi
  done
  cursor="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/cursor/watchman.sh"
  if grep -qE -- '--dangerously-skip-permissions|--yolo|danger-full-access' "$cursor"; then
    echo "cursor watchman adds a bypass the record cannot name: $cursor"
    return 1
  fi
  grep -qF '[ "$force" = 1 ] && set -- "$@" --force' "$cursor"
  grep -qF 'if [ "$trust_known" != 1 ] || [ "$trust" = 1 ]; then' "$cursor"
  grep -qF 'set -- "$@" --trust' "$cursor"
}

@test "watchmen skip a symlink deadline" {
  grep -qF 'ns_gate_deadline_passed' "$LOOP"
  grep -qF '[ ! -L "$DEADLINE" ]' "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/shared/gate-core.sh"
  awk '/function Test-NSDeadlinePassed/,/^function Test-NSRealEnded/' "$HELPER" | grep -qF 'Test-NSReparsePoint $path'
}

@test "watchmen skip a symlink ended marker" {
  grep -qF '[ ! -L "$ENDED" ]' "$LOOP"
  grep -qF 'function Test-NSRealEnded' "$HELPER"
}

@test "watchmen skip a symlink session-end marker" {
  grep -qF '[ ! -L "$SESSION_END" ]' "$LOOP"
  grep -qF 'function Test-NSRealSessionEnd' "$HELPER"
}

@test "watchmen skip a symlink shift-session" {
  grep -qF '[ -L "$SESSION_FILE" ]' "$CLAUDE"
  grep -qF '[ -L "$SESSION_FILE" ]' "$CODEX"
  grep -qF 'ns_session_line' "$OWNERSHIP"
  grep -qF 'ns_session_present' "$OWNERSHIP"
  grep -qF '[ ! -L "$rec" ]' "$OWNERSHIP"
  grep -qF '[ -L "$rec" ] && rm -f "$rec"' "$OWNERSHIP"
  windows_module_source | awk '/function Read-NSSession/,/^function Write-NSSession/' | grep -qF 'Test-NSReparsePoint $path'
  windows_module_source | awk '/function Claim-NSSession/,/^function Read-NSSession/' | grep -qF 'Test-NSReparsePoint $path'
  windows_module_source | awk '/function Write-NSSession/,/^function Read-NSLease/' | grep -qF 'Test-NSReparsePoint $path'
}

@test "watchmen skip a symlink watchman pidfile" {
  claim="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/watchman-install.sh"
  grep -qF 'ns_watchman_claim' "$LOOP"
  grep -qF '[ -L "$pidfile" ]' "$claim"
  grep -qF 'Test-NSReparsePoint $pidFile' "$HELPER"
}

@test "watchmen bound terminal clock-out to one attempt" {
  grep -qF 'clock-out attempt 1/1' "$LOOP"
  grep -qF 'clock-out attempt 1/1' "$HELPER"
  grep -qF 'note clock-out-failed' "$LOOP"
  grep -qF "Write-NSReason \$ns 'clock-out-failed'" "$HELPER"
  grep -qF 'ns_lease_restore_interactive' "$OWNERSHIP"
  windows_module_source | grep -qF 'function Restore-NSLeaseInteractive'
  grep -qF 'Restore-NSLeaseInteractive $ns' "$HELPER"
  grep -qF 'Release-NSLease $ns' "$HELPER"
  grep -qF 'ns_lease_release' "$OWNERSHIP"
  if grep -q 'retrying next wake' "$CLAUDE"; then
    return 1
  fi
  if grep -q 'retrying next wake' "$CODEX"; then
    return 1
  fi
}

@test "Windows clocks out a finished Cursor shift without a stop hook" {
  logic="$BATS_TEST_DIRNAME/windows/clock-out-logic.ps1"
  [ -f "$logic" ]
  grep -qF 'Invoke-NSWatchmanDirectClockOut' "$BATS_TEST_DIRNAME/../plugins/nightshift/hosts/cursor.ps1"
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$logic"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
}

@test "Windows reads an idle usage-limit conversation the same way" {
  logic="$BATS_TEST_DIRNAME/windows/idle-after-limit-logic.ps1"
  [ -f "$logic" ]
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$logic"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
}

@test "Windows applies the same idle verdict, notice, and status line" {
  logic="$BATS_TEST_DIRNAME/windows/idle-logic.ps1"
  [ -f "$logic" ]
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$logic"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
}
