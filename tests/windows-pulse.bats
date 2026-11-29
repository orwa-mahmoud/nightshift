load helpers

LOGIC="$BATS_TEST_DIRNAME/windows/pulse-logic.ps1"

@test "Windows pulse logic suite is registered with run.ps1" {
  [ -f "$LOGIC" ]
}

@test "Windows pulse logic passes when pwsh is present" {
  if ! command -v pwsh >/dev/null 2>&1; then
    skip 'pwsh not installed'
  fi
  run pwsh -NoProfile -NonInteractive -File "$LOGIC"
  [ "$status" -eq 0 ]
}
