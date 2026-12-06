#!/usr/bin/env bats
# Setup and status may name the local app once. Nothing else in the plugin does.

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"
SETUP="$PLUGIN/skills/setup/SKILL.md"
STATUS="$PLUGIN/skills/status/SKILL.md"
LINE='The same records open in a local app with `npx nightshift-agents`.'

@test "setup and status each give the local app line once, and only when it is published" {
  for f in "$SETUP" "$STATUS"; do
    [ "$(grep -cF "$LINE" "$f")" -eq 1 ]
    [ "$(grep -cF 'npx nightshift-agents' "$f")" -eq 1 ]
    grep -qF 'npm view nightshift-agents version' "$f"
    grep -qF 'Otherwise omit it.' "$f"
    grep -qF 'do not install or start the app.' "$f"
  done
}

@test "nothing else in the plugin names the app" {
  while IFS= read -r f; do
    case "$f" in
      "$SETUP" | "$STATUS") continue ;;
    esac
    if grep -I -qF 'nightshift-agents' "$f"; then
      echo "plugin file names the app: ${f#"$ROOT/"}"
      return 1
    fi
  done < <(find "$PLUGIN" -type f)
}

@test "Claude Code and Codex load one shared setup and one shared status" {
  [ "$(find "$PLUGIN" -path '*/setup/SKILL.md' | wc -l | tr -d ' ')" -eq 1 ]
  [ "$(find "$PLUGIN" -path '*/status/SKILL.md' | wc -l | tr -d ' ')" -eq 1 ]
  jq -e '.skills == "./skills/"' "$PLUGIN/.codex-plugin/plugin.json" >/dev/null
  [ -f "$PLUGIN/.claude-plugin/plugin.json" ]
  [ -f "$PLUGIN/skills/setup/SKILL.md" ]
  [ -f "$PLUGIN/skills/status/SKILL.md" ]
}
