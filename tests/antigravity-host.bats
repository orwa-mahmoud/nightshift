#!/usr/bin/env bats

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"

@test "Antigravity shares the plugin directory and the release version" {
  manifest="$PLUGIN/.antigravity-plugin/plugin.json"
  version="$(jq -er '.version' "$PLUGIN/.claude-plugin/plugin.json")"
  jq -e --arg version "$version" '.name == "nightshift" and .version == $version' "$manifest"
  logo="$(jq -er '.logo' "$manifest")"
  [ -f "$PLUGIN/$logo" ]
  [ -f "$PLUGIN/skills/nightshift/SKILL.md" ]
  jq -e 'type == "object"' "$PLUGIN/hooks.json"
  jq -e '.packages["."]."extra-files" | any(.path == "plugins/nightshift/.antigravity-plugin/plugin.json" and .jsonpath == "$.version")' "$ROOT/release-please-config.json"
}

@test "an Antigravity install is fenced from other hosts" {
  # shellcheck source=/dev/null
  . "$PLUGIN/lib/lib.sh"
  installed="$HOME/.gemini/config/plugins/nightshift"
  [ "$(ns_installing_host "$installed")" = antigravity ]
  ns_copy_serves_host "$installed" antigravity
  if ns_copy_serves_host "$installed" codex; then
    return 1
  fi
  [ "$(ns_installing_host "$HOME/.gemini/config/plugins-other/nightshift")" = any ]
  run env NIGHTSHIFT_HOST=antigravity "$PLUGIN/runtime/ns" help
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -F 'host antigravity'
}
