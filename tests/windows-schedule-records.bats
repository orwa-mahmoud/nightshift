load helpers

LOGIC="$BATS_TEST_DIRNAME/windows/schedule-records-logic.ps1"
HELPER="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/schedule.ps1"

@test "Windows schedule records logic passes wherever pwsh runs" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip "pwsh not installed"
  fi
  run pwsh -NoProfile -NonInteractive -File "$LOGIC"
  [ "$status" -eq 0 ]
}
