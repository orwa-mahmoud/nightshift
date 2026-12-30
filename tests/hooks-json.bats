load helpers

# run_command_files <plugin-root> <root-variable> <command> — a `run.sh <host> <hook>` manifest
# command reaches a hook the core runs: driven from an unarmed folder, it exits cleanly.
run_command_files() {
  local prog host hook dir
  read -r prog host hook <<<"${3//\"/}"
  prog="${prog/\$\{$2\}/$1}"
  dir="$(mktemp -d "$BATS_TEST_TMPDIR/hook.XXXXXX")"
  (cd "$dir" && printf '{}' | "$prog" "$host" "$hook") >/dev/null || {
    echo "hooks.json names a hook the core does not run: $3"
    return 1
  }
}

# The plugin root can live at a path containing spaces (e.g. a local marketplace checkout);
# an unquoted ${CLAUDE_PLUGIN_ROOT} makes the shell split the path and every hook fails.

@test "hooks.json declares every hook command" {
  json="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/claude/hooks.json"
  # The names, not a count: a hook added to the tree but never registered here never runs, and a
  # number alone cannot say which one is missing.
  for hook in claude-hardhat claude-pulse claude-session-start claude-session-end claude-clock-out \
    claude-prompt-expansion claude-prompt-submit claude-subagent-stop claude-core-check; do
    jq -r '[.. | .command? // empty][]' "$json" | grep -qF "$hook" \
      || { echo "hooks.json does not declare $hook"; return 1; }
  done
  # The pulse answers a command that ended either way: the host sends a failed one as its own event.
  for event in PostToolUse PostToolUseFailure; do
    jq -e --arg e "$event" '.hooks[$e][0].hooks[0].command | test("claude-pulse")' "$json" >/dev/null \
      || { echo "hooks.json does not send $event to the pulse"; return 1; }
  done
  n="$(jq -r '[.. | .command? // empty] | length' "$json")"
  [ "$n" -eq 10 ] || { echo "hooks.json declares $n commands, expected 10"; return 1; }
}

@test "every hooks.json command quotes the plugin root (spaced-path safe)" {
  while IFS= read -r cmd; do
    case "$cmd" in
      '. "${CLAUDE_PLUGIN_ROOT}'*'"') : ;;
      *) echo "unquoted command: $cmd"; return 1 ;;
    esac
  done < <(jq -r '.. | .command? // empty' "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/claude/hooks.json")
}

@test "hook commands run from a directory whose path contains a space" {
  dir="$BATS_TEST_TMPDIR/plugin root with spaces"
  mkdir -p "$dir"
  cp -R "$BATS_TEST_DIRNAME/../plugins/nightshift/." "$dir/"
  mkdir -p "$dir/bin" && cp "$(core_bin)" "$dir/bin/ns"
  p="$(new_project)"
  cmd="$(jq -r '.hooks.Stop[0].hooks[0].command' "$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/claude/hooks.json")"
  CLAUDE_PLUGIN_ROOT="$dir" CLAUDE_PROJECT_DIR="$p" run sh -c "printf '{}' | $cmd"
  [ "$status" -eq 0 ]
}

# A path or matcher that no longer resolves disables a guard in total silence: the hook simply
# never runs, and every other test — which invokes the scripts directly — stays green. These
# assert the wiring itself, which is the only thing standing between the config and no guard.

@test "every hooks.json command points at a file that exists" {
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  while IFS= read -r cmd; do
    path="${cmd#*\"}"
    path="${path%\"}"
    path="${path/\$\{CLAUDE_PLUGIN_ROOT\}/$root}"
    [ -f "$path" ] || { echo "hooks.json names a file that does not exist: $path"; return 1; }
  done < <(jq -r '.. | .command? // empty' "$root/hooks/claude/hooks.json")
}

@test "hooks.json registers the events and matchers the guards rely on" {
  f="$BATS_TEST_DIRNAME/../plugins/nightshift/hooks/claude/hooks.json"
  [ "$(jq -r '[.hooks.PreToolUse[].matcher] | join(",")' "$f")" = "*" ]
  [ "$(jq -r '.hooks.Stop | length' "$f")" -eq 1 ]
  [ "$(jq -r '.hooks.SessionEnd | length' "$f")" -eq 1 ]
  [ "$(jq -r '.hooks.PostToolUse | length' "$f")" -eq 1 ]
  jq -e '.hooks.SessionEnd[0].hooks[0].command | test("session-end")' "$f" >/dev/null
  jq -e '.hooks.PostToolUse[0].hooks[0].command | test("pulse")' "$f" >/dev/null
  jq -e '.hooks.PreToolUse[] | select(.matcher=="*") | .hooks[0].command | test("hardhat")' "$f" >/dev/null
  jq -e '.hooks.Stop[0].hooks[0].command | test("clock-out")' "$f" >/dev/null
  [ "$(jq -r '.hooks.UserPromptExpansion | length' "$f")" -eq 1 ]
  jq -e '.hooks.UserPromptExpansion[0].hooks[0].command | test("claude-prompt-expansion")' "$f" >/dev/null
  # A new session checks for the core; a compaction starts none, and only gets its words again.
  session_start_hooks() {
    jq -r --arg s "$1" '.hooks.SessionStart[] | select(.matcher | split("|") | index($s)) | .hooks[].command' "$f" |
      sed 's|.*/claude-\(.*\)\.ps1"$|\1|' | sort | paste -sd, -
  }
  [ "$(session_start_hooks startup)" = core-check,session-start ]
  [ "$(session_start_hooks clear)" = core-check,session-start ]
  [ "$(session_start_hooks resume)" = core-check,session-start ]
  [ "$(session_start_hooks compact)" = session-start ]
}

@test "the hooks wired in hooks.json actually decide when driven through their own config" {
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  p="$(new_project)"
  punch_open "$p"
  cmd="$(jq -r '.hooks.PreToolUse[] | select(.matcher=="*") | .hooks[0].command' "$root/hooks/claude/hooks.json")"
  out="$(jq -nc '{tool_name:"Bash",tool_input:{command:"git push"}}' |
    CLAUDE_PLUGIN_ROOT="$root" CLAUDE_PROJECT_DIR="$p" NIGHTSHIFT_FORBIDDEN_COMMANDS='git push' sh -c "$cmd")"
  is_deny "$out"
  out="$(jq -nc '{tool_name:"WebSearch",tool_input:{query:"nightshift"}}' |
    CLAUDE_PLUGIN_ROOT="$root" CLAUDE_PROJECT_DIR="$p" NIGHTSHIFT_TOOL_RULES='{"AskUserQuestion":"","request_user_input":"","WebSearch":"no browsing"}' sh -c "$cmd")"
  is_deny "$out"
  printf '%s' "$out" | grep -q "no browsing"

  cmd="$(jq -r '.hooks.Stop[0].hooks[0].command' "$root/hooks/claude/hooks.json")"
  out="$(printf '{}' | CLAUDE_PLUGIN_ROOT="$root" CLAUDE_PROJECT_DIR="$p" sh -c "$cmd")"
  is_block "$out"
}

@test "Codex hooks use the catch-all PreToolUse matcher and valid commands" {
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  f="$root/hooks/codex/hooks.json"
  [ "$(jq -r '[.hooks.PreToolUse[].matcher] | join(",")' "$f")" = "*" ]
  [ "$(jq -r '[.. | .command? // empty] | length' "$f")" -eq 7 ]
  [ "$(jq -r '[.. | .commandWindows? // empty] | length' "$f")" -eq 7 ]
  jq -e '.hooks.PreToolUse[0].hooks[0].command | test("run.sh.? codex hardhat$")' "$f" >/dev/null
  jq -e '.hooks.PostToolUse[0].hooks[0].command | test("run.sh.? codex pulse$")' "$f" >/dev/null
  jq -e '.hooks.SessionEnd[0].hooks[0].command | test("run.sh.? codex session-end$")' "$f" >/dev/null
  jq -e '.hooks.Stop[0].hooks[0].command | test("run.sh.? codex clock-out-gate$")' "$f" >/dev/null
  jq -e '.hooks.UserPromptSubmit[0].hooks[0].command | test("run.sh.? codex prompt-submit$")' "$f" >/dev/null
  jq -e '.hooks.SessionStart[0].hooks[0].command | test("run.sh.? codex core-check$")' "$f" >/dev/null
  jq -e '.hooks.SessionStart[0].matcher | split("|") | index("startup") and (index("compact") | not)' "$f" >/dev/null
  jq -e '.hooks.SessionStart[1].hooks[0].command | test("run.sh.? codex session-start$")' "$f" >/dev/null
  jq -e '.hooks.SessionStart[1].matcher | split("|") | index("startup") and index("compact")' "$f" >/dev/null
  jq -e '[.. | .commandWindows? // empty]
    | all(test("^powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand [A-Za-z0-9+/]+={0,2}$"))' "$f" >/dev/null
  while IFS="$(printf '\t')" read -r event at cmd; do
    case "$event" in
      PreToolUse) hook=hardhat ;;
      PostToolUse) hook=pulse ;;
      SessionEnd) hook=session-end ;;
      Stop) hook=clock-out-gate ;;
      UserPromptSubmit) hook=prompt-submit ;;
      SessionStart) if [ "$at" -eq 0 ]; then hook=core-check; else hook=session-start; fi ;;
      *) echo "unexpected Codex Windows hook event: $event"; return 1 ;;
    esac
    # PowerShell encodes the payload as UTF-16LE, not the UTF-8 that jq decodes.
    script="$(printf '%s' "${cmd##* }" | openssl base64 -d -A | iconv -f UTF-16LE -t UTF-8)"
    expected="\$ErrorActionPreference = 'Stop'; \$ProgressPreference = 'SilentlyContinue'; \$input | & (Join-Path -Path \$env:PLUGIN_ROOT -ChildPath 'runtime/windows/ns.ps1') hook codex $hook; exit \$LASTEXITCODE"
    [ "$script" = "$expected" ] || { echo "unexpected Codex Windows payload for $event: $script"; return 1; }
  done < <(jq -r '.hooks | to_entries[] | .key as $event | .value | to_entries[] | [$event, .key, .value.hooks[0].commandWindows] | @tsv' "$f")
  while IFS= read -r cmd; do
    run_command_files "$root" PLUGIN_ROOT "$cmd"
  done < <(jq -r '.. | .command? // empty' "$f")
}

@test "Cursor hooks.json wires hardhat, clock-out, session-end, pulse, and the core check" {
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  f="$root/hooks/cursor/hooks.json"
  [ "$(jq -r '.version' "$f")" = "1" ]
  [ "$(jq -r '[.hooks.preToolUse[].command] | length' "$f")" -eq 1 ]
  [ "$(jq -r '[.hooks.postToolUse[].command] | length' "$f")" -eq 1 ]
  [ "$(jq -r '[.hooks.afterAgentThought[].command] | length' "$f")" -eq 1 ]
  [ "$(jq -r '[.hooks.stop[].command] | length' "$f")" -eq 2 ]
  [ "$(jq -r '[.hooks.sessionEnd[].command] | length' "$f")" -eq 1 ]
  [ "$(jq -r '[.hooks.beforeSubmitPrompt[].command] | length' "$f")" -eq 1 ]
  jq -e '.hooks.preToolUse[0].command | test("run.sh cursor hardhat$")' "$f" >/dev/null
  jq -e '.hooks.postToolUse[0].command | test("run.sh cursor pulse$")' "$f" >/dev/null
  jq -e '.hooks.afterAgentThought[0].command | test("run.sh cursor pulse$")' "$f" >/dev/null
  jq -e '.hooks.stop[0].command | test("run.sh cursor clock-out-gate$")' "$f" >/dev/null
  jq -e '.hooks.stop[1].command | test("run.sh cursor pulse$")' "$f" >/dev/null
  jq -e '.hooks.sessionEnd[0].command | test("run.sh cursor session-end$")' "$f" >/dev/null
  jq -e '.hooks.beforeSubmitPrompt[0].command | test("run.sh cursor prompt-submit$")' "$f" >/dev/null
  jq -e '.hooks.sessionStart[0].command | test("run.sh cursor core-check$")' "$f" >/dev/null
  jq -e '.hooks.sessionStart[1].command | test("run.sh cursor session-start$")' "$f" >/dev/null
  while IFS= read -r cmd; do
    run_command_files "$root" CURSOR_PLUGIN_ROOT "$cmd"
  done < <(jq -r '.. | .command? // empty' "$f")
}

@test "Codex catch-all wiring reaches configured MCP tools" {
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  f="$root/hooks/codex/hooks.json"
  p="$(new_project)"
  punch_open "$p"
  cmd="$(jq -r '.hooks.PreToolUse[0].hooks[0].command' "$f")"
  out="$(jq -nc '{tool_name:"mcp__web__search",tool_input:{query:"nightshift"}}' |
    PLUGIN_ROOT="$root" CODEX_PROJECT_DIR="$p" NIGHTSHIFT_TOOL_RULES='{"AskUserQuestion":"","request_user_input":"","mcp__web__search":"no MCP browsing"}' sh -c "$cmd")"
  is_deny "$out"
  printf '%s' "$out" | grep -q "no MCP browsing"
}

@test "every Claude hook dispatcher runs under a POSIX sh" {
  command -v dash >/dev/null 2>&1 || skip 'dash is not installed'
  root="$BATS_TEST_DIRNAME/../plugins/nightshift"
  p="$BATS_TEST_TMPDIR/cold"
  mkdir -p "$p"
  for d in "$root"/hooks/dispatch/claude-*.ps1; do
    run env CLAUDE_PLUGIN_ROOT="$root" CLAUDE_PROJECT_DIR="$p" dash -c ". \"$d\"" </dev/null
    [ "$status" -eq 0 ] || { echo "$d: $output"; return 1; }
    if printf '%s' "$output" | grep -qiE 'bad substitution|not found|syntax error'; then
      echo "$d: $output"
      return 1
    fi
  done
}
