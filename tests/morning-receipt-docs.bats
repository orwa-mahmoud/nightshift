PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
START="$PLUGIN/skills/start/SKILL.md"
TEMPLATES="$PLUGIN/skills/nightshift/references/receipts/morning.md"

@test "the receipt templates carry the morning receipt block" {
  grep -qF '# Morning receipt' "$TEMPLATES"
  grep -qF 'The clock-out gate renders this page' "$TEMPLATES"
  grep -qF 'Receipts:' "$TEMPLATES"
  grep -qF -- '- [index] (./README.md)' "$TEMPLATES"
  grep -qF -- '- Policy record:' "$TEMPLATES"
  for field in '- Shift:' '- Ending:' '- Gates:' '- Verified:' '- Disabled by owner:' \
    '- Unavailable:'; do
    grep -qF -- "$field" "$TEMPLATES" || { echo "missing field: $field"; return 1; }
  done
}

@test "the hand-written page carries every verdict section" {
  for heading in '## How it ended' '## Time and tokens' '## Items' '## Review first' \
    '## Interruptions' '## Decisions for you' '## Found but not fixed' '## Next step'; do
    grep -qxF "$heading" "$TEMPLATES" || { echo "missing: $heading"; return 1; }
  done
}

@test "the hand-written page says what the conversation held at Start, and where that is kept" {
  local line
  line="$(sed -n '/^## Time and tokens$/,/^## Items$/p' "$TEMPLATES" \
    | grep -F -- '- Started with: <n> tokens already in the conversation')"
  [[ "$line" == *usage/conversation-at-start* ]] || { echo "the template doesn't say where it is kept: $line"; return 1; }
  # The page leaves it out with the tokens, as the core's page does under `- Tokens: off`.
  [[ "$line" == *"not with tokens off"* ]] || { echo "the template keeps it with tokens off: $line"; return 1; }
}
