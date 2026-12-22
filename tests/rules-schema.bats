load helpers

SCHEMA="$BATS_TEST_DIRNAME/../plugins/nightshift/config/nightshift-rules.schema.json"
TEMPLATE="$BATS_TEST_DIRNAME/../plugins/nightshift/config/nightshift-rules-template.json"
VALIDATOR="$BATS_TEST_DIRNAME/helpers/validate-json-schema.py"
FIXTURES="$BATS_TEST_DIRNAME/fixtures/rules-schema"
KNOBS="$BATS_TEST_DIRNAME/../docs/knobs.md"
SETUP="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/setup/SKILL.md"

validate() {
  python3 "$VALIDATOR" "$SCHEMA" "$1"
}

@test "the rules schema is valid JSON and describes the shipped keys" {
  jq -e 'type == "object"' "$SCHEMA" >/dev/null
  jq -e '.additionalProperties == false' "$SCHEMA" >/dev/null
  for k in toolDeny forbiddenCommands neverCommitPatterns expectedEmail protectedDirs elevation \
    stallMax stallWarnEvery longUnitWarnMinutes watchMinutes watchRetrySeconds watchAgent receiptsAutoCommit \
    notifyCommand askOwner baselineGates revivalPrompt freshRevivalPrompt clockOutMessage shift handoff archive retention; do
    jq -e --arg k "$k" '.properties | has($k)' "$SCHEMA" >/dev/null \
      || { echo "schema missing $k"; return 1; }
  done
  jq -e '.properties["$schema"]' "$SCHEMA" >/dev/null
  jq -e '.required | index("toolDeny")' "$SCHEMA" >/dev/null
  jq -e '.properties.toolDeny.required | index("AskUserQuestion")' "$SCHEMA" >/dev/null
  jq -e '.properties.toolDeny.required | index("request_user_input")' "$SCHEMA" >/dev/null
  jq -e '.properties.toolDeny.required | index("AskQuestion")' "$SCHEMA" >/dev/null
}

@test "the shipped rules template validates against the schema" {
  validate "$TEMPLATE"
}

@test "a copied rules file still validates after setup copies the template" {
  p="$(new_project)"
  validate "$p/.nightshift/rules.json"
}

@test "unknown properties, wrong types, and invalid values are rejected" {
  for f in unknown-property stallMax-string watchMinutes-negative \
    toolDeny-not-object toolDeny-value-number watchRetrySeconds-bad \
    askOwner-unknown-field askOwner-waitMinutes-zero askOwner-enabled-string; do
    run validate "$FIXTURES/$f.json"
    [ "$status" -ne 0 ] || { echo "fixture should fail: $f"; return 1; }
  done
}

@test "a partial owner file with only valid keys still validates" {
  f="$BATS_TEST_TMPDIR/partial.json"
  printf '%s\n' '{"toolDeny":{"AskUserQuestion":"","request_user_input":"","AskQuestion":""},"stallMax":4,"watchMinutes":0}' >"$f"
  validate "$f"
}

@test "all three native question-tool keys are required explicitly" {
  f="$BATS_TEST_TMPDIR/missing-native-tool.json"
  printf '%s\n' '{"toolDeny":{"AskUserQuestion":"park"}}' >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
  printf '%s\n' '{"toolDeny":{"AskUserQuestion":"park","request_user_input":"park"}}' >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
  printf '%s\n' '{"stallMax":4}' >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
}

@test "elevation carries all five categories, closed to any other" {
  jq -e '.properties.elevation.additionalProperties == false' "$SCHEMA" >/dev/null
  for c in sudo containers global-packages daemons external-services; do
    jq -e --arg c "$c" '.properties.elevation.properties | has($c)' "$SCHEMA" >/dev/null \
      || { echo "schema missing elevation.$c"; return 1; }
    jq -e --arg c "$c" '
      .properties.elevation.properties[$c]
      | .additionalProperties == false
        and (.required | index("policy"))
        and (.properties.policy.enum == ["deny", "allow"])
        and (.properties.pattern.type == "string")
    ' "$SCHEMA" >/dev/null || { echo "elevation.$c is not policy+pattern"; return 1; }
  done
}

@test "the template denies every category and ships the pattern the owner can edit" {
  ere_ok() {
    printf '' | grep -qE "$1" 2>/dev/null
    [ "$?" -le 1 ]
  }
  for c in sudo containers global-packages daemons external-services; do
    jq -e --arg c "$c" '.elevation[$c].policy == "allow"' "$TEMPLATE" >/dev/null \
      || { echo "template does not allow $c"; return 1; }
    pat="$(jq -r --arg c "$c" '.elevation[$c].pattern' "$TEMPLATE")"
    [ -n "$pat" ] || { echo "template has no pattern for $c"; return 1; }
    ere_ok "$pat" || { echo "template pattern for $c is not a valid ERE"; return 1; }
  done
  # forbiddenCommands stays the owner's own list; the categories are the visible switch.
  jq -e '.forbiddenCommands == ""' "$TEMPLATE" >/dev/null
}

@test "an unknown category, an unknown field, and a bad policy are rejected" {
  for f in elevation-unknown-category elevation-unknown-field elevation-bad-policy \
    elevation-missing-policy elevation-empty-pattern; do
    run validate "$FIXTURES/$f.json"
    [ "$status" -ne 0 ] || { echo "fixture should fail: $f"; return 1; }
  done
}

@test "rules without an elevation object still validate" {
  f="$BATS_TEST_TMPDIR/no-elevation.json"
  printf '%s\n' '{"toolDeny":{"AskUserQuestion":"","request_user_input":"","AskQuestion":""}}' >"$f"
  validate "$f"
}

@test "the fresh-session threshold is a whole number of tokens from 0, 150000 when absent" {
  jq -e '.properties.shift.properties.freshSessionAboveTokens
    | .type == "integer" and .minimum == 0 and (.description | test("Absent means 150000"))' \
    "$SCHEMA" >/dev/null
  jq -e '.shift.freshSessionAboveTokens == 150000' "$TEMPLATE" >/dev/null
  f="$BATS_TEST_TMPDIR/fresh-session.json"
  jq '.shift.freshSessionAboveTokens = 0' "$TEMPLATE" >"$f"
  validate "$f"
  for bad in -1 1.5 '"150000"' null; do
    jq --argjson v "$bad" '.shift.freshSessionAboveTokens = $v' "$TEMPLATE" >"$f"
    run validate "$f"
    [ "$status" -ne 0 ] || { echo "should not validate: $bad"; return 1; }
  done
}

@test "a numeric bound applies to numbers and says nothing about null" {
  # A nullable field carrying a bound has to validate when it is unset. Its `type` is what
  # rejects a wrong type; `minimum` is only about numbers.
  f="$BATS_TEST_TMPDIR/hours.json"
  jq '.shift.hours = null' "$TEMPLATE" >"$f"
  validate "$f"
  jq '.shift.hours = 1' "$TEMPLATE" >"$f"
  validate "$f"
  jq '.shift.hours = 6' "$TEMPLATE" >"$f"
  validate "$f"

  # And the bound still bites where it applies.
  jq '.shift.hours = 0' "$TEMPLATE" >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
  printf '%s\n' "$output" | grep -qF 'below minimum 1'
  jq '.shift.hours = -3' "$TEMPLATE" >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
  # A wrong type is still a wrong type, and it is `type` that says so.
  jq '.shift.hours = "six"' "$TEMPLATE" >"$f"
  run validate "$f"
  [ "$status" -ne 0 ]
  printf '%s\n' "$output" | grep -qF 'expected integer|null'
}
