#!/usr/bin/env bats

ROOT="$BATS_TEST_DIRNAME/.."

@test "Antigravity package exposes one attended skill and shared workspace commands" {
  package="$BATS_TEST_TMPDIR/Antigravity plugin"
  project="$BATS_TEST_TMPDIR/project"
  version="$(jq -r '.version' "$ROOT/plugins/nightshift/.claude-plugin/plugin.json")"

  run bash "$ROOT/integrations/antigravity/build.sh" "$package"
  [ "$status" -eq 0 ]
  jq -e --arg version "$version" '.name == "nightshift" and .version == $version' "$package/plugin.json"
  [ -f "$package/skills/nightshift-shift/SKILL.md" ]
  [ "$(find "$package/skills" -name SKILL.md | wc -l | tr -d ' ')" -eq 1 ]
  [ -x "$package/runtime/ns" ]
  [ -x "$package/scripts/ns-agy" ]
  jq -e '.nightshift | has("PreInvocation") and has("Stop")' "$package/hooks.json"

  mkdir "$project"
  git -C "$project" init -q
  cd "$project"
  run "$package/runtime/ns" scaffold
  [ "$status" -eq 0 ]
  punch="$("$package/runtime/ns" path punch-list)"
  cmp "$ROOT/integrations/antigravity/punch-list.md" "$punch"
  printf '\n- [ ] **One approved item.**\n  - Verify: inspect the result\n' >>"$punch"
  run "$package/runtime/ns" status
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'open=1 ticked=0'
  [ ! -e "$("$package/runtime/ns" path armed)" ]

  run bash "$ROOT/integrations/antigravity/build.sh" "$package"
  [ "$status" -ne 0 ]
  [ -x "$package/runtime/ns" ]
}

@test "Antigravity runner retries only its bound conversation and clocks out on verified state" {
  export PACKAGE="$BATS_TEST_TMPDIR/plugin"
  project="$BATS_TEST_TMPDIR/project"
  bash "$ROOT/integrations/antigravity/build.sh" "$PACKAGE"
  mkdir "$project" "$BATS_TEST_TMPDIR/bin"
  git -C "$project" init -q
  cd "$project"
  "$PACKAGE/runtime/ns" scaffold
  export PUNCH
  PUNCH="$("$PACKAGE/runtime/ns" path punch-list)"
  printf '\n- [ ] **One approved item.**\n  - Verify: inspect the result\n' >>"$PUNCH"
  export CALLS="$BATS_TEST_TMPDIR/calls"
  cat >"$BATS_TEST_TMPDIR/bin/agy" <<'MOCK'
#!/usr/bin/env bash
set -eu
sid=943e80b2-1b87-4b3d-87af-1061c1d4ef79
[ "$1" = --sandbox ]
printf '%s\n' "$4" >>"$CALLS"
hook() {
  jq -cn --arg cwd "$PWD" --arg sid "$2" --arg prompt "${3-}" '{
    workspacePaths:[$cwd],conversationId:$sid,lastUserInput:$prompt,
    terminationReason:"model_stop",fullyIdle:true
  }' | bash "$PACKAGE/scripts/lifecycle.sh" "$1"
}
if [ "$4" = -p ]; then
  hook bind "$sid" "$5" | jq -e '.injectSteps | length == 1'
  if [ "${TEST_MODE:-}" = change ]; then
    printf '# Unexpected plan change\n' >"$PUNCH"
    exit 0
  fi
  hook stop 75986f11-fbf1-4c48-8b48-65a31d133068 | jq -e '.decision == "stop"'
  hook stop "$sid" | jq -e '.decision == "continue"'
  hook stop "$sid" | jq -e '.decision == "stop"'
  exit 7
fi
[ "$4" = --conversation ] && [ "$5" = "$sid" ]
sed 's/^- \[ \] /- [x] /' "$PUNCH" >"$PUNCH.tmp"
mv "$PUNCH.tmp" "$PUNCH"
hook stop "$sid" | jq -e '.decision == "stop"'
MOCK
  chmod +x "$BATS_TEST_TMPDIR/bin/agy"
  export PATH="$BATS_TEST_TMPDIR/bin:$PATH"
  cp "$PUNCH" "$PUNCH.approved"
  run env TEST_MODE=change "$PACKAGE/scripts/ns-agy"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'the approved punch list changed'
  [ ! -e "$("$PACKAGE/runtime/ns" path ended)" ]
  mv "$PUNCH.approved" "$PUNCH"
  : >"$CALLS"
  run "$PACKAGE/scripts/ns-agy"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  [ "$(wc -l <"$CALLS" | tr -d ' ')" -eq 2 ]
  [ -f "$("$PACKAGE/runtime/ns" path ended)" ]
  [ ! -e "$("$PACKAGE/runtime/ns" path armed)" ]
}

@test "Antigravity runner leaves open work unarmed when the CLI exits before binding" {
  package="$BATS_TEST_TMPDIR/plugin"
  project="$BATS_TEST_TMPDIR/project"
  bash "$ROOT/integrations/antigravity/build.sh" "$package"
  mkdir "$project" "$BATS_TEST_TMPDIR/bin"
  git -C "$project" init -q
  cd "$project"
  "$package/runtime/ns" scaffold
  punch="$("$package/runtime/ns" path punch-list)"
  printf '\n- [ ] **One approved item.**\n' >>"$punch"
  printf '#!/usr/bin/env bash\nexit 9\n' >"$BATS_TEST_TMPDIR/bin/agy"
  chmod +x "$BATS_TEST_TMPDIR/bin/agy"
  export PATH="$BATS_TEST_TMPDIR/bin:$PATH"
  run "$package/scripts/ns-agy"
  [ "$status" -eq 9 ]
  grep -qF -- '- [ ] **One approved item.**' "$punch"
  [ ! -e "$("$package/runtime/ns" path armed)" ]
  [ ! -e "$("$package/runtime/ns" path ended)" ]
}
