#!/usr/bin/env bats

load helpers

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

# ag_hook <hook> <payload-json> — one Antigravity hook run through the shared entry.
ag_hook() {
  printf '%s' "$2" | bash "$PLUGIN/hooks/run.sh" antigravity "$1"
}

# ag_payload <project> <event> [extra-jq-object] — an Antigravity payload from conversation ag-1.
ag_payload() {
  jq -nc --arg p "$1" --arg e "$2" --argjson x "${3:-{\}}" \
    '{hookEventName:$e,conversationId:"ag-1",cwd:$p,workspacePaths:[$p],transcriptPath:""} + $x'
}

@test "Antigravity's hooks.json runs every Nightshift hook through the shared entry" {
  for pair in PreToolUse:hardhat PostToolUse:pulse PreInvocation:prompt-submit Stop:clock-out-gate; do
    event="${pair%%:*}"
    hook="${pair#*:}"
    jq -e --arg e "$event" --arg h "$hook" \
      '[.nightshift[$e][] | (.hooks // [.])[] | .command] | any(. == "bash hooks/run.sh antigravity \($h)")' \
      "$PLUGIN/hooks.json" >/dev/null
    [ -f "$PLUGIN/hooks/$hook.sh" ]
  done
}

@test "an Antigravity question during a shift is denied with the park message" {
  p="$(new_project ag-question)"
  punch_open "$p"
  bind_session "$p" ag-1 antigravity
  out="$(ag_hook hardhat "$(ag_payload "$p" PreToolUse '{"toolCall":{"id":"t1","name":"ask_question","args":{"questions":[]}}}')")"
  printf '%s' "$out" | jq -e '.decision == "deny" and (.reason | test("park"))' >/dev/null
}

@test "an Antigravity shell command is read from toolCall.args.CommandLine" {
  p="$(new_project ag-command)"
  punch_open "$p"
  bind_session "$p" ag-1 antigravity
  payload="$(ag_payload "$p" PreToolUse '{"toolCall":{"id":"t2","name":"run_command","args":{"CommandLine":"git push origin main"}}}')"
  out="$(printf '%s' "$payload" | NIGHTSHIFT_FORBIDDEN_COMMANDS='git push' bash "$PLUGIN/hooks/run.sh" antigravity hardhat)"
  printf '%s' "$out" | jq -e '.decision == "deny"' >/dev/null
  out="$(printf '%s' "$payload" | bash "$PLUGIN/hooks/run.sh" antigravity hardhat)"
  [ -z "$out" ]
}

@test "the Antigravity gate holds an open shift with continue and lets a finished one stop" {
  p="$(new_project ag-gate)"
  punch_open "$p"
  bind_session "$p" ag-1 antigravity
  stop='{"terminationReason":"NO_TOOL_CALL","fullyIdle":true,"continuationActive":false}'
  out="$(ag_hook clock-out-gate "$(ag_payload "$p" Stop "$stop")")"
  printf '%s' "$out" | jq -e '.decision == "continue" and (.reason | length > 0)' >/dev/null
  punch_done "$p"
  out="$(ag_hook clock-out-gate "$(ag_payload "$p" Stop "$stop")")"
  if printf '%s' "$out" | grep -q '"continue"'; then
    printf '%s\n' "$out"
    return 1
  fi
}

@test "a cancelled Antigravity turn is the owner's interrupt, never reinjected" {
  p="$(new_project ag-cancel)"
  punch_open "$p"
  bind_session "$p" ag-1 antigravity
  out="$(ag_hook clock-out-gate "$(ag_payload "$p" Stop '{"terminationReason":"USER_CANCELED","fullyIdle":true,"continuationActive":false}')")"
  if printf '%s' "$out" | grep -q '"continue"'; then
    printf '%s\n' "$out"
    return 1
  fi
}


@test "the binding probe binds an Antigravity conversation to an armed shift" {
  p="$(new_project ag-probe)"
  punch_open "$p"
  out="$(ag_hook hardhat "$(ag_payload "$p" PreToolUse '{"toolCall":{"id":"t3","name":"run_command","args":{"CommandLine":": nightshift-binding-probe"}}}')")"
  [ -z "$out" ]
  [ "$(sed -n 1p "$p/.nightshift/.shift-session")" = ag-1 ]
  [ "$(sed -n 5p "$p/.nightshift/.shift-session")" = antigravity ]
}
