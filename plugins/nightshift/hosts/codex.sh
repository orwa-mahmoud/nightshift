#!/usr/bin/env bash
# hosts/codex.sh — Codex. What the shared hooks cannot know about this host: its wire format and
# its tool names. hosts/README.md lists every field.
# shellcheck disable=SC2034 # read by the shared hooks and hook-io.sh

NS_HOST=codex
# Where the host installs plugins, under the user's home. A copy installed there answers only this host.
NS_HOST_PLUGIN_DIR='.codex/plugins'
# The plugin's manifest folder for this host, which carries the version.
NS_HOST_MANIFEST_DIR='.codex-plugin'
# Codex names no project-dir variable for hooks; CODEX_PROJECT_DIR is honoured as an explicit
# override, and the payload cwd is the documented carrier.
NS_HOST_PROJECT_ENV='CODEX_PROJECT_DIR'
# Variables whose presence says a command runs under this host.
NS_HOST_DETECT_ENV='CODEX_PROJECT_DIR CODEX_HOME CODEX_SANDBOX CODEX_SANDBOX_MODE CODEX_THREAD_ID CODEX_SESSION_ID'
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
NS_HOST_QUESTION_TOOLS='request_user_input AskUserQuestion'
NS_HOST_BINDING_TOOLS='Bash AskUserQuestion request_user_input apply_patch Edit Write'
# Tools whose payload names the files they write.
NS_HOST_WRITE_TOOLS='Edit Write MultiEdit NotebookEdit apply_patch'

NS_HOST_DENY='{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":@R@}}'
NS_HOST_BLOCK='{"decision":"block","reason":@R@}'
# Codex reads JSON on every Stop that exits 0, so a permitted stop says so.
NS_HOST_RELEASE='{"continue":true}'
NS_HOST_PROMPT_BLOCK=''
NS_HOST_CONTEXT='{"hookSpecificOutput":{"hookEventName":"@EVENT@","additionalContext":@R@}}'
NS_HOST_CONTEXT_EVENTS='PostToolUse UserPromptSubmit'

# Codex fires SessionEnd with reason `other` for close, archive or delete, and idle unload alike,
# so every reason counts.
NS_HOST_OWNER_END_REASONS='*'
NS_HOST_END_REASON_DEFAULT=other
NS_HOST_VOUCHES_ANCESTRY=0
NS_HOST_USAGE_SOURCE=transcript
# What is already counted inside what in this host's token figures, said once in the receipts.
NS_HOST_USAGE_OVERLAP='Cache reads and cache writes are separate from the input figure; reasoning is inside output.'
# The launch scope the host reports, and the scopes a revival may name on its command line.
NS_HOST_SCOPE_ENV='CODEX_SANDBOX_MODE CODEX_SANDBOX'
NS_HOST_LAUNCH_SCOPES='read-only workspace-write'
# The host's name as the owner reads it, and the headless command a scheduled entry runs.
NS_HOST_TITLE='Codex'
# What `ns hosts` runs. Version and sign-in only — never a prompt. This CLI lists no models.
NS_HOST_BIN='codex'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS='login status'
NS_HOST_MODELS_ARGS=''
NS_HOST_SCHEDULE_AGENT='codex exec -s danger-full-access'
# What the watchman tells the owner when this host has been working and no Nightshift hook has run.
NS_HOST_HOOKS_TRUST='Open Codex and trust Nightshift hooks with /hooks, or in the app use Review hooks or Settings then Hooks. Codex asks again after every update.'

# The install Codex records for Nightshift: the newest usable version under plugins/cache for each
# marketplace config.toml enables.
host_current_install() { # <home>
  local root last="" market dir
  root="${CODEX_HOME:-$1/.codex}"
  while IFS= read -r market; do
    [ -n "$market" ] || continue
    dir="$(ns_newest_usable_child "$root/plugins/cache/$market/nightshift" codex)"
    [ -n "$dir" ] && last="$dir"
  done <<EOF
$(ns_codex_enabled_markets "$root/config.toml")
EOF
  [ -n "$last" ] && printf '%s' "$last"
}

# Start's permission note.
host_check_permissions() {
  warn "permissions approvals are per launch - an unattended shift is started codex -a never -s danger-full-access, and the workspace-write sandbox blocks git commit; a contract that only ticks needs only workspace-write"
}

# Start's identity check: only a resumable recorded thread may be resumed by the watchman.
host_check_identity() { # <sid>
  local SID="$1" KIND
  KIND="$(ns_codex_identity_kind "$SID")"
  case "$KIND" in
    resumable)
      ok "codex-identity resumable" ;;
    missing)
      warn "codex-identity missing - same-thread recovery is unavailable until an identity is recorded, so revival falls back to a fresh session whose handover is the punch list" ;;
    *)
      refuse "codex-identity $KIND - the watchman must not claim it resumed that thread"
      repair "remove the markers this start created (.shift-armed and its new .shift-session) and reset the lease in the same call, append one failed-preflight line to shift-log.md, and stop before the watchman or item work" ;;
  esac
}

# Doctor's identity fact: a recorded thread the watchman cannot resume blocks overnight revival.
host_doctor_identity() { # <sid>
  local kind
  kind="$(ns_codex_identity_kind "$1")"
  fact "Codex identity kind $kind"
  if [ "$kind" != "resumable" ]; then
    warn "recorded Codex identity is $kind — watchman must not claim it resumed that thread"
    act blocked "capture a resumable Codex session id before relying on overnight revival"
  fi
}

# The pulse's usage reading: the rollout the host handed the hook carries the session's running
# token total, and one tail reads it.
host_usage_read() { # <ns> <sid> <rollout>
  local ns="$1" src="$3" reading
  ns_usage_mark_arm "$ns" || return 0
  reading="$(ns_usage_read_codex "$src")" || return 0
  ns_usage_record "$ns" codex "$(printf '%s' "$reading" | cut -f3)" rollout \
    "$src" 0 "$(printf '%s' "$reading" | cut -f1)" || return 0
}

# The schedule preflight's check that a Codex --agent carries a headless sandbox grant.
host_schedule_check() { # <project> <home> <agent>
  printf 'OK   recommended agent: %s\n' "$NS_HOST_SCHEDULE_AGENT"
  case "$3" in
    *codex*)
      case "$3" in
        *danger-full-access* | *bypass*) printf 'OK   --agent carries a headless sandbox grant\n' ;;
        *) printf 'WARN --agent names Codex without a headless grant; the run may stall on the first tool\n' ;;
      esac
      ;;
  esac
}

# A helper or background worker's command line at <scope>, in NS_WORKER_ARGV. A recorded sandbox
# is passed as it was recorded. Optional model and effort become -m and -c model_reasoning_effort=.
# Status 1 for a scope this host cannot launch at, or for a model or effort that is not one word.
host_worker_command() { # <ns> <scope> <project> <prompt> [plan] [model] [effort]
  NS_WORKER_SESSION=""
  case "$2" in
    host-default) NS_WORKER_ARGV=(codex exec --add-dir "$3" "$4") ;;
    recorded:*) NS_WORKER_ARGV=(codex exec -s "${2#recorded:}" --add-dir "$3" "$4") ;;
    *) return 1 ;;
  esac
  ns_worker_launch_choice codex "${6:-}" "${7:-}" || return 1
  ns_worker_choice_insert
}
