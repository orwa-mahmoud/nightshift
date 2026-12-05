#!/usr/bin/env bash
# hosts/cursor.sh — Cursor. What the shared hooks cannot know about this host: its wire format,
# its tool names, and the CLI-worker handover only it has. hosts/README.md lists every field.
# shellcheck disable=SC2034 # read by the shared hooks and hook-io.sh

NS_HOST=cursor
# Where the host installs plugins, under the user's home. A copy installed there answers only this host.
NS_HOST_PLUGIN_DIR='.cursor/plugins'
# The plugin's manifest folder for this host, which carries the version.
NS_HOST_MANIFEST_DIR='.cursor-plugin'
NS_HOST_TITLE='Cursor'
# What `ns hosts` runs. Version, sign-in and the model list — never a prompt.
NS_HOST_BIN='agent'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS='status'
NS_HOST_MODELS_ARGS='--list-models'
NS_HOST_PROJECT_ENV='CURSOR_PROJECT_DIR CLAUDE_PROJECT_DIR'
# Variables whose presence says a command runs under this host: its agent shell sets CURSOR_AGENT,
# its hooks the rest. When the environment names more hosts and this copy's installer settles
# nothing, this host wins.
NS_HOST_DETECT_ENV='CURSOR_AGENT CURSOR_PROJECT_DIR CURSOR_PLUGIN_ROOT CURSOR_VERSION CURSOR_TRACE_ID'
NS_HOST_DETECT_WINS=1
# Cursor has been seen to deliver an empty stdin on stop and to hand over a descriptor that never
# closes; the payload then arrives as the first argument or in one of these variables.
NS_HOST_INPUT_ENV='CURSOR_HOOK_INPUT HOOK_INPUT'
NS_HOST_TRANSCRIPT_ENV='CURSOR_TRANSCRIPT_PATH_ENV'
NS_HOST_IN_SESSION='.conversation_id // .session_id'
NS_HOST_IN_COMMAND='.tool_input.command // .tool_input.cmd'
NS_HOST_IN_CWD='.cwd // .workspace_roots[0]'
NS_HOST_IN_FILEPATH='.tool_input.file_path // .tool_input.path'
NS_HOST_IN_TRANSCRIPT='.transcript_path'
NS_HOST_IN_TOOL='.tool_name'
NS_HOST_IN_PROMPT='.prompt'
NS_HOST_IN_STOP_STATUS='.status'
NS_HOST_IN_TOOL_INPUT='.tool_input'

NS_HOST_SHELL_TOOLS='Shell Bash PowerShell'
NS_HOST_QUESTION_TOOLS='AskQuestion request_user_input AskUserQuestion'
# Said at Start: the host asks through a tool no hook sees, so its toolDeny entry cannot stop it.
NS_HOST_UNFENCED_QUESTIONS='Cursor runs no hook for its question tool (the Questions card), so the AskQuestion entry in toolDeny cannot stop it. While that entry denies questions, never open the question tool during the shift: park the decision and keep working.'
NS_HOST_BINDING_TOOLS='Shell Bash AskQuestion AskUserQuestion request_user_input apply_patch Edit Write'
# Tools whose payload names the files they write.
NS_HOST_WRITE_TOOLS='Edit Write MultiEdit NotebookEdit apply_patch'

NS_HOST_DENY='{"permission":"deny","agent_message":@R@,"user_message":@R@}'
NS_HOST_BLOCK='{"followup_message":@R@}'
NS_HOST_RELEASE=''
NS_HOST_PROMPT_BLOCK='{"continue":false,"user_message":@R@}'
NS_HOST_CONTEXT='{"additional_context":@R@}'
NS_HOST_CONTEXT_EVENTS='PostToolUse'
# Events whose output this host ignores. The pulse for one of them returns once the payload is read
# and finishes with its streams closed.
NS_HOST_SILENT_EVENTS='afterAgentThought'

NS_HOST_OWNER_END_REASONS='aborted user_close'
NS_HOST_END_REASON_DEFAULT=unknown
NS_HOST_VOUCHES_ANCESTRY=0
# A dead IDE session is handed to a CLI worker with a conversation id of its own (.shift-worker);
# that worker then owns the shift and its usage, and its output is kept for the morning.
NS_HOST_CLI_WORKER=1
# Cursor IDE also runs the Claude marketplace hooks, which lease as claude; this host's own hooks
# take that lease over for the conversation the record names.
NS_HOST_ADOPTS_LEASE_FROM='claude'
# Cursor puts the token figures on the payload itself; no transcript carries them.
NS_HOST_USAGE_SOURCE=payload
# What is already counted inside what in this host's token figures, said once in the receipts.
NS_HOST_USAGE_OVERLAP='The input figure overlaps the cache figures. A hook payload reports no reasoning or subagent tokens; a worker result reports the reasoning tokens it was given.'
# The launch scope is read from the session's ancestor process arguments, and only where one of these
# is set: a hook's environment, never a shell the model runs a command in.
NS_HOST_SCOPE_FROM_ARGS='CLAUDE_PROJECT_DIR CLAUDE_PLUGIN_ROOT CURSOR_PLUGIN_ROOT'
# Said at Start when this host records no launch scope at all, so inheriting one can never succeed.
NS_HOST_UNRECORDED_SCOPE='Cursor records no launch scope, so under inherit-recorded-scope an unattended revival and a watchman clock-out are impossible.'
# What the watchman tells the owner when this host has been working and no Nightshift hook has run.
NS_HOST_HOOKS_TRUST='Start a new Cursor agent chat once Nightshift shows as installed, and leave its hooks enabled.'

# The live Stop button sends status "aborted". Like Esc on Claude Code it releases the stop
# without reinjecting or clocking out; "error" is not the owner.
host_stop_released() { # <stop-status>
  [ "${1:-}" = aborted ]
}

# The origin IDE tab once a CLI worker holds the shift. Its tools are refused with a pointer to
# the worker, its stops are released, and its prompts are turned back unless they ask to stop.
host_stale_origin() { # <ns> <sid>
  ns_cursor_stale_origin "$1" "${2:-}"
}
host_stale_origin_message() { # <ns> <project>
  ns_cursor_pointer_message "$1" "$2"
}
host_prompt_allowed_at_stale_origin() { # <prompt>
  ns_cursor_stop_request "${1:-}"
}

# Whose session end is the owner's hand on the door: the CLI worker's once one has run, otherwise
# the recorded conversation's, and only for a session the record names as Cursor's.
host_session_end_owner() { # <ns> <sid> <session-file>
  local rec worker host_line
  [ -f "$3" ] && [ ! -L "$3" ] || return 0
  rec="$(sed -n 1p "$3" 2>/dev/null)"
  worker="$(ns_cursor_worker_id "$1")"
  if [ -n "$worker" ] && ns_cursor_worker_ran "$1"; then
    [ -n "$2" ] && [ "$2" = "$worker" ] || return 1
  else
    if [ -n "$rec" ] && [ -n "$2" ] && [ "$2" != "$rec" ]; then return 1; fi
  fi
  host_line="$(sed -n 5p "$3" 2>/dev/null)"
  [ -z "$host_line" ] || [ "$host_line" = cursor ]
}

# The launch the owner's tab made, recorded so the watchman can name it in the morning.
host_after_pulse() { # <ns> <raw-payload>
  ns_cursor_launch_note "$1" "${2:-}"
}

# The install the Cursor client records: its plugin cache, then its local plugin folder; a
# marketplace install wins over a local one.
host_current_install() { # <home>
  local found
  found="$(ns_cursor_scan_installs "$1/.cursor/plugins/cache" cursor)"
  if [ -n "$found" ]; then
    printf '%s' "$found"
    return 0
  fi
  ns_cursor_scan_installs "$1/.cursor/plugins/local" cursor
}

# Start's permission note.
host_check_permissions() {
  warn "permissions arm the Cursor watchman only; revival mints or resumes a CLI worker in .shift-worker and never passes the IDE conversation id to agent --resume"
}

# The pulse's usage reading, from the figures on the payload. Each Cursor generation is one agent turn
# with its own counter, so a turn that reads higher than the last is still its own spend.
host_usage_read() { # <ns> <sid> <raw-payload>
  local ns="$1" sid="$2" src="$3" reading generation identity
  ns_usage_mark_arm "$ns" || return 0
  reading="$(ns_usage_read_cursor "$src")" || return 0
  generation="$(printf '%s' "$reading" | cut -f4)"
  identity="cursor:$sid"
  [ -z "$generation" ] || [ "$generation" = 0 ] || identity="$identity:$generation"
  ns_usage_record "$ns" cursor "$(printf '%s' "$reading" | cut -f3)" stop-payload \
    "$identity" 0 "$(printf '%s' "$reading" | cut -f1)" || return 0
  ns_pulse_turn "$ns" "$identity" "$(printf '%s' "$reading" | cut -f1)" "$(printf '%s' "$reading" | cut -f3)"
}

# A finished CLI worker's stream-json log. The model comes from the first init event and the
# tokens from the last result's usage. With no result, the model is kept and the tokens stay
# unavailable. A worker that exits at once is read as text by ns_worker_cli_text, not here.
host_worker_usage() { # <ns> <log>
  local ns="$1" log="$2" bin awkf parsed model fields id pulse
  [ -n "$ns" ] && [ -n "$log" ] && [ -f "$log" ] && [ ! -L "$log" ] || return 0
  awkf="${_NS_USAGE_CURSOR_STREAM_AWK:-${BASH_SOURCE[0]%/*}/../lib/usage-cursor-stream.awk}"
  [ -f "$awkf" ] || return 0
  bin="$(ns_usage_awk_bin 2>/dev/null)" || return 0
  parsed="$("$bin" -v mode=usage -f "$awkf" "$log" 2>/dev/null)" || parsed=""
  case "$parsed" in
    *$'\t'*) ;;
    *) return 0 ;;
  esac
  model="${parsed%%$'\t'*}"
  fields="${parsed#*$'\t'}"
  model="${model%%$'\n'*}"
  # Cursor names a model the way its picker does, "Grok 4.7 256K Extra High". A recorded name is one word.
  model="${model// /-}"
  fields="${fields%%$'\n'*}"
  case "$model" in
    '' | *[!A-Za-z0-9._:+-]*) model="" ;;
  esac
  id="$(ns_cursor_worker_id "$ns" 2>/dev/null || true)"
  [ -n "$id" ] || id=worker
  if [ -z "$fields" ]; then
    [ -n "$model" ] || return 0
    ns_usage_record "$ns" cursor "$model" stop-payload "cursor:$id" 0 unmeasured || return 0
    return 0
  fi
  ns_usage_record "$ns" cursor "$model" stop-payload "cursor:$id" 0 "$fields" || return 0
  if ! declare -F ns_pulse_turn >/dev/null 2>&1; then
    pulse="${BASH_SOURCE[0]%/*}/../hooks/shared/pulse-core.sh"
    # shellcheck source=plugins/nightshift/hooks/shared/pulse-core.sh
    [ -f "$pulse" ] && . "$pulse"
  fi
  if declare -F ns_pulse_turn >/dev/null 2>&1; then
    ns_pulse_turn "$ns" "cursor:$id" "$fields" "$model" || true
  fi
}

# A helper or background worker's command line at <scope>, in NS_WORKER_ARGV. The worker runs in a
# CLI chat minted for it and recorded where the watchman resumes it; a plan mints nothing. A model
# is --model; an effort is joined into that id. Status 1 for a scope this host cannot launch at or
# for a model and effort that disagree, 4 when no chat could be minted.
host_worker_command() { # <ns> <scope> <project> <prompt> [plan] [model] [effort]
  local minted=chat
  NS_WORKER_SESSION=""
  [ "$2" = host-default ] || return 1
  ns_worker_launch_choice cursor "${6:-}" "${7:-}" || return 1
  if [ "${5:-}" != plan ]; then
    minted="$(agent create-chat 2>/dev/null | tr -d '[:space:]')"
    if [ -z "$minted" ] || ! ns_cursor_worker_write "$1" "$minted"; then return 4; fi
    NS_WORKER_SESSION="$minted"
  fi
  NS_WORKER_ARGV=(agent --resume="$minted" -p --workspace "$3" --output-format stream-json "$4")
  ns_worker_choice_insert
}
