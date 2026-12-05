#!/usr/bin/env bash
# hosts/claude.sh — Claude Code. What the shared hooks cannot know about this host: its wire
# format, its tool names, and the few behaviours only it has. hosts/README.md lists every field.
# shellcheck disable=SC2034 # read by the shared hooks and hook-io.sh

NS_HOST=claude
# Where the host installs plugins, under the user's home. A copy installed there answers only this host.
NS_HOST_PLUGIN_DIR='.claude/plugins'
# The plugin's manifest folder for this host, which carries the version.
NS_HOST_MANIFEST_DIR='.claude-plugin'
NS_HOST_PROJECT_ENV='CLAUDE_PROJECT_DIR'
# Variables whose presence says a command runs under this host. Cursor also sets CLAUDE_PROJECT_DIR as
# a compatibility alias, so this host's signals count only where Cursor's are absent.
NS_HOST_DETECT_ENV='CLAUDE_PROJECT_DIR CLAUDECODE CLAUDE_PLUGIN_ROOT'
NS_HOST_DETECT_MASKED_BY='cursor'
NS_HOST_INPUT_ENV=''
NS_HOST_TRANSCRIPT_ENV=''
NS_HOST_IN_SESSION='.session_id'
NS_HOST_IN_COMMAND='.tool_input.command'
NS_HOST_IN_CWD='.cwd'
NS_HOST_IN_FILEPATH='.tool_input.file_path'
NS_HOST_IN_TRANSCRIPT='.transcript_path'
NS_HOST_IN_TOOL='.tool_name'
NS_HOST_IN_PROMPT='.prompt'
NS_HOST_IN_STOP_STATUS='.status'
NS_HOST_IN_TOOL_INPUT='.tool_input'

NS_HOST_SHELL_TOOLS='Bash PowerShell'
NS_HOST_QUESTION_TOOLS='AskUserQuestion'
# The tool that reaches the owner's phone and whose reply returns to the session, for askOwner.
NS_HOST_OWNER_PING='PushNotification'
NS_HOST_BINDING_TOOLS='Bash AskUserQuestion Edit Write MultiEdit NotebookEdit'
# Tools whose payload names the files they write.
NS_HOST_WRITE_TOOLS='Edit Write MultiEdit NotebookEdit apply_patch'

NS_HOST_DENY='{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":@R@}}'
NS_HOST_BLOCK='{"decision":"block","reason":@R@}'
NS_HOST_RELEASE=''
NS_HOST_PROMPT_BLOCK=''
NS_HOST_CONTEXT='{"hookSpecificOutput":{"hookEventName":"@EVENT@","additionalContext":@R@}}'
NS_HOST_CONTEXT_EVENTS='PostToolUse UserPromptSubmit UserPromptExpansion SessionStart'

# SessionEnd reasons that are the owner's hand on the door. other, a missing reason, and a reason
# this list does not name write nothing, so the watchman's liveness ladder decides.
NS_HOST_OWNER_END_REASONS='clear resume logout prompt_input_exit'
NS_HOST_END_REASON_DEFAULT=unknown
# Claude Code is the ancestor of every hook process, so its pid and start time identify the
# interactive conversation that owns the shift.
NS_HOST_VOUCHES_ANCESTRY=1
# Where a session's token use is read: the transcript the payload names.
NS_HOST_USAGE_SOURCE=transcript
# What is already counted inside what in this host's token figures, said once in the receipts.
NS_HOST_USAGE_OVERLAP='Cache reads and cache writes are separate from the input figure; reasoning is inside output.'
# The launch scope is read from the session's ancestor process arguments, and only where one of these
# is set: a hook's environment, never a shell the model runs a command in.
NS_HOST_SCOPE_FROM_ARGS='CLAUDE_PROJECT_DIR CLAUDE_PLUGIN_ROOT CURSOR_PLUGIN_ROOT'
# The host's name as the owner reads it, and the headless command a scheduled entry runs.
NS_HOST_TITLE='Claude Code'
# What `ns hosts` runs. Version and sign-in only — never a prompt. This CLI lists no models.
NS_HOST_BIN='claude'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS='auth status'
NS_HOST_MODELS_ARGS=''
NS_HOST_SCHEDULE_AGENT='claude -p'
# What the watchman tells the owner when this host has been working and no Nightshift hook has run.
NS_HOST_HOOKS_TRUST='Restart Claude Code so the installed plugin hooks load.'

# Cursor IDE loads this Claude marketplace plugin beside the Cursor host plugin and runs its hooks in
# the same Agent tab. Inside a Cursor conversation (a transcript under ~/.cursor, or a session
# recorded as Cursor's) the Cursor copy owns the shift, so this copy stands down.
host_stands_down() { # <ns> <transcript>
  case "${2:-}" in
    */.cursor/*) return 0 ;;
  esac
  [ "$(ns_session_host "$1")" = cursor ]
}

# The install Claude Code records for Nightshift, from installed_plugins.json: the last usable one.
host_current_install() { # <home>
  local root last="" p
  root="${CLAUDE_CODE_PLUGIN_CACHE_DIR:-$1/.claude/plugins}"
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    ns_plugin_install_usable "$p" claude || continue
    last="$p"
  done <<EOF
$(ns_claude_plugin_installs "$root/installed_plugins.json")
EOF
  [ -n "$last" ] || return 0
  ns_watchman_canon_dir "$last"
}

# The host a claimed conversation belongs to, read from where its transcript lives.
host_session_host() { # <transcript>
  ns_claude_session_host "${1:-}"
}

# A usage limit ends the turn whatever the gate answers: Claude Code tells the model to wrap up,
# and blocking only spends the grace on re-prompts until it overrides the hook.
host_stop_at_limit() { # <transcript>
  ns_claude_limit_turn "${1:-}" note
}

# Start's permission note: a headless worker or revival starts in the work target and reads that
# folder's project settings and the owner's user settings. A worktree Start has yet to make holds
# the checkout's committed files only, so its project settings are the committed settings.json.
host_check_permissions() {
  USER_SETTINGS="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json"
  READS="$WORK_TARGET/.claude"
  GRANT_AT=""
  CHOSEN_BRANCH=""
  if ns_layout_set BRANCH_RECORD "$NS" run-branch 2>/dev/null && [ -f "$BRANCH_RECORD" ]; then
    IFS= read -r CHOSEN_BRANCH <"$BRANCH_RECORD" || CHOSEN_BRANCH=""
  fi
  if [ "$(ns_policy_pref "$WORKSPACE" shift isolation 2>/dev/null)" = worktree ] &&
    ! ns_shift_worktree_current "$WORKSPACE" >/dev/null 2>&1 &&
    { [ -z "$CHOSEN_BRANCH" ] || [ "$(git -C "$WORK_TARGET" symbolic-ref --quiet --short HEAD 2>/dev/null)" != "$CHOSEN_BRANCH" ]; }; then
    READS="the new worktree's .claude (committed in $WORK_TARGET)"
    if git -C "$WORK_TARGET" show HEAD:.claude/settings.json 2>/dev/null | grep -q 'bypassPermissions\|"allow"'; then
      GRANT_AT="$WORK_TARGET/.claude/settings.json as committed"
    fi
  else
    for f in "$WORK_TARGET/.claude/settings.local.json" "$WORK_TARGET/.claude/settings.json"; do
      [ -f "$f" ] && grep -q 'bypassPermissions\|"allow"' "$f" 2>/dev/null && { GRANT_AT="$f"; break; }
    done
  fi
  # A project grant counts only in a repository Claude Code has trusted; elsewhere it is ignored.
  IGNORED_AT=""
  if [ -n "$GRANT_AT" ]; then
    ns_claude_trusts_repo "$WORK_TARGET"
    [ "$?" -ne 1 ] || { IGNORED_AT="$GRANT_AT"; GRANT_AT=""; }
  fi
  if [ -z "$GRANT_AT" ] && [ -f "$USER_SETTINGS" ] && grep -q 'bypassPermissions\|"allow"' "$USER_SETTINGS" 2>/dev/null; then
    GRANT_AT="$USER_SETTINGS"
  fi
  if [ -n "$GRANT_AT" ]; then
    ok "permissions frictionless permissions are granted in $GRANT_AT, which a headless worker reads"
  elif [ -n "$IGNORED_AT" ]; then
    warn "permissions the grant in $IGNORED_AT is ignored: Claude Code has not trusted $(ns_claude_repo_root "$WORK_TARGET"), and nothing in $USER_SETTINGS grants permissions - open Claude Code there once and accept its trust dialog; a permission prompt mid-shift freezes the night and a headless revival is denied outright"
  else
    warn "permissions no frictionless grant in $READS or $USER_SETTINGS, the settings a headless worker or revival reads - a permission prompt mid-shift freezes the night and a headless revival is denied outright; Setup offers the fix"
  fi
}

# true or false when the settings file sets the key to that word; nothing when it is missing,
# unreadable, broken or silent on the key.
_host_claude_setting() { # <file> <key>
  local m
  [ -f "$1" ] && [ -r "$1" ] || return 0
  m="$(grep -oE "\"$2\"[[:space:]]*:[[:space:]]*(true|false)" "$1" 2>/dev/null | head -n 1)"
  case "$m" in
  *true) printf true ;;
  *false) printf false ;;
  esac
}

# What the owner's Claude Code settings files do not show for askOwner, one sentence per line.
# Managed settings, the account's saved value and a session connected by hand are out of sight, so
# each sentence says what a file says. Reads only.
host_owner_ping_gaps() { # <project>
  local u="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" p="$1" f v
  if [ "$(_host_claude_setting "$u" remoteControlAtStartup)" != true ]; then
    printf '%s\n' "Remote Control is not set to connect at startup in $u, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc"
  else
    for f in "$p/.claude/settings.local.json" "$p/.claude/settings.json"; do
      if [ "$(_host_claude_setting "$f" remoteControlAtStartup)" = false ]; then
        printf '%s\n' "remoteControlAtStartup is false in $f, which keeps this project's sessions off Remote Control at startup"
        break
      fi
    done
  fi
  for f in "$p/.claude/settings.local.json" "$p/.claude/settings.json" "$u"; do
    v="$(_host_claude_setting "$f" agentPushNotifEnabled)"
    [ -n "$v" ] || continue
    [ "$v" = false ] && printf '%s\n' "agentPushNotifEnabled is false in $f, so pushes are off"
    return 0
  done
  printf '%s\n' "agentPushNotifEnabled is not set in $p/.claude or $u, so pushes may be off"
  return 0
}

# The schedule preflight's check of the grant a headless scheduled run reads.
host_schedule_check() { # <project> <home> <agent>
  local f
  for f in "$1/.claude/settings.local.json" "$1/.claude/settings.json" \
    "$2/.claude/settings.local.json" "$2/.claude/settings.json"; do
    [ -f "$f" ] && grep -q 'bypassPermissions\|allow' "$f" 2>/dev/null && {
      printf 'OK   headless permissions look granted\n'
      return 0
    }
  done
  printf 'WARN no bypassPermissions/allow in .claude/settings*.json — a headless Claude run may stall\n'
}

# The pulse's usage reading. The shift's own start is stood up before the first reading so it sits at
# zero, with the transcripts: whatever the setting-up conversation already wrote is where reading
# begins, not byte zero. A Task-spawned agent writes its own transcript beside this one, and its usage
# is there rather than in the parent; each is its own segment, so a child that replays history it did
# not spend cannot inflate the shift.
host_usage_read() { # <ns> <sid> <transcript>
  local ns="$1" src="$3" reading agent
  # shellcheck disable=SC2046 # each subagent path is its own argument
  ns_usage_mark_arm "$ns" "$src" $(ns_usage_subagents "$src" 2>/dev/null) || return 0
  reading="$(ns_usage_read_claude "$src" "$(ns_usage_offset "$ns" "$src")" "$(ns_usage_carry "$ns" "$src")")" || return 0
  ns_usage_record "$ns" claude "$(printf '%s' "$reading" | cut -f3)" transcript-incremental \
    "$src" "$(printf '%s' "$reading" | cut -f2)" "$(printf '%s' "$reading" | cut -f1)" \
    "$(printf '%s' "$reading" | cut -f5)" || return 0
  ns_usage_subagents "$src" 2>/dev/null | while IFS= read -r agent; do
    [ -n "$agent" ] || continue
    reading="$(ns_usage_read_claude "$agent" "$(ns_usage_offset "$ns" "$agent")" "$(ns_usage_carry "$ns" "$agent")")" || continue
    ns_usage_record "$ns" claude "$(printf '%s' "$reading" | cut -f3)" transcript-incremental \
      "$agent" "$(printf '%s' "$reading" | cut -f2)" "$(printf '%s' "$reading" | cut -f1)" \
      "$(printf '%s' "$reading" | cut -f5)" || continue
  done
}

# A helper or background worker's command line at <scope>, in NS_WORKER_ARGV, with the session id
# it is started under in NS_WORKER_SESSION. Optional model and effort become --model and --effort.
# Status 1 for a scope this host cannot launch at, or for a model or effort that is not one word.
host_worker_command() { # <ns> <scope> <project> <prompt> [plan] [model] [effort]
  NS_WORKER_SESSION=""
  [ "$2" = host-default ] || return 1
  [ "${5:-}" = plan ] || NS_WORKER_SESSION="$(ns_new_uuid)"
  if [ -n "$NS_WORKER_SESSION" ]; then
    NS_WORKER_ARGV=(claude --add-dir "$3" --session-id "$NS_WORKER_SESSION" -p "$4")
  else
    NS_WORKER_ARGV=(claude --add-dir "$3" -p "$4")
  fi
  ns_worker_launch_choice claude "${6:-}" "${7:-}" || return 1
  ns_worker_choice_insert
}
