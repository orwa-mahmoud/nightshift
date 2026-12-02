#!/usr/bin/env bats

load helpers

LOGIC="$BATS_TEST_DIRNAME/windows/session-end-logic.ps1"
HOSTS="$BATS_TEST_DIRNAME/../plugins/nightshift/hosts"
PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/windows/session-end.ps1"

@test "owner session-end reasons are one list per host" {
  for word in clear resume logout prompt_input_exit; do
    grep -qF "$word" "$HOSTS/claude.sh"
  done
  grep -qF "NS_HOST_OWNER_END_REASONS='aborted user_close'" "$HOSTS/cursor.sh"
  # Windows reads the same lists from the descriptors.
  grep -qF "Get-NSHostList \$hostData 'OWNER_END_REASONS'" "$PS1"
  grep -qF "NS_HOST_OWNER_END_REASONS='*'" "$HOSTS/codex.sh"
  grep -qF 'ns_lease_allows' "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/session-end.sh"
}

@test "Windows session-end logic passes when pwsh is present" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh not installed'
  fi
  run pwsh -NoProfile -NonInteractive -File "$LOGIC"
  [ "$status" -eq 0 ]
}
