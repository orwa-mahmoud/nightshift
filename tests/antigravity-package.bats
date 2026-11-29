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
