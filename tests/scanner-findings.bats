#!/usr/bin/env bats
# A failed plugin scan names each finding's rule, level and file in the job summary and as an
# annotation, read from the scanner's own SARIF report.

FINDINGS="$BATS_TEST_DIRNAME/../.github/scanner-findings.sh"

setup() {
  SARIF="$BATS_TEST_TMPDIR/scan.sarif"
  cat >"$SARIF" <<'JSON'
{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"plugin-scanner"}},"results":[
  {"ruleId":"GITHUB_ACTIONS_UNTRUSTED_CHECKOUT","level":"error",
   "message":{"text":"gate.yaml combines a privileged trigger\nwith a head checkout"},
   "locations":[{"physicalLocation":{"artifactLocation":{"uri":".github/workflows/gate.yaml"},"region":{"startLine":12}}}]},
  {"ruleId":"RISKY_APPROVAL_DEFAULT","level":"warning",
   "message":{"text":"a | b, 50% sure: default"},
   "locations":[{"physicalLocation":{"artifactLocation":{"uri":"docs/a,b.md"}}}]},
  {"ruleId":"MISSING_LICENSE","level":"note","message":{"text":"no license file"}}
]}]}
JSON
}

@test "the summary lists every finding with its level, rule and place, one row each" {
  run "$FINDINGS" summary "$SARIF"
  [ "$status" -eq 0 ]
  [ "$output" = '### Scanner findings

| Level | Rule | File | Message |
| --- | --- | --- | --- |
| error | `GITHUB_ACTIONS_UNTRUSTED_CHECKOUT` | `.github/workflows/gate.yaml:12` | gate.yaml combines a privileged trigger with a head checkout |
| warning | `RISKY_APPROVAL_DEFAULT` | `docs/a,b.md` | a \| b, 50% sure: default |
| note | `MISSING_LICENSE` | — | no license file |' ] || { echo "$output"; return 1; }
}

@test "each finding becomes an annotation on its file and line, escaped as workflow commands need" {
  run "$FINDINGS" annotations "$SARIF"
  [ "$status" -eq 0 ]
  [ "$output" = '::error file=.github/workflows/gate.yaml,line=12,title=GITHUB_ACTIONS_UNTRUSTED_CHECKOUT::gate.yaml combines a privileged trigger%0Awith a head checkout
::warning file=docs/a%2Cb.md,title=RISKY_APPROVAL_DEFAULT::a | b, 50%25 sure: default
::notice title=MISSING_LICENSE::no license file' ] || { echo "$output"; return 1; }
}

@test "a clean report says so, and a missing report is an error rather than an empty summary" {
  printf '{"version":"2.1.0","runs":[{"results":[]}]}' >"$SARIF"
  run "$FINDINGS" summary "$SARIF"
  [ "$status" -eq 0 ]
  [ "$output" = '### Scanner findings

No findings.' ]
  run "$FINDINGS" summary "$BATS_TEST_TMPDIR/none.sarif"
  [ "$status" -eq 1 ]
  [[ "$output" == *"no report at $BATS_TEST_TMPDIR/none.sarif"* ]] || false
  run "$FINDINGS" both "$SARIF"
  [ "$status" -eq 2 ]
}
