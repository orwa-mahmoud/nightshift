#!/usr/bin/env bash
# hosts/antigravity.sh — Antigravity. What the shared hooks cannot know about this host: its wire
# format, its tool names, and the few behaviours only it has. hosts/README.md lists every field.
# shellcheck disable=SC2034 # read by the shared hooks and hook-io.sh

NS_HOST=antigravity
# Where the host installs plugins, under the user's home. A copy installed there answers only this host.
NS_HOST_PLUGIN_DIR='.gemini/config/plugins'
# The plugin's manifest folder for this host, which carries the version.
NS_HOST_MANIFEST_DIR='.antigravity-plugin'
NS_HOST_TITLE='Antigravity'
# What `ns hosts` runs. Version and the model list — never a prompt. This CLI cannot say
# whether it is signed in.
NS_HOST_BIN='agy'
NS_HOST_VERSION_ARGS='--version'
NS_HOST_AUTH_ARGS=''
NS_HOST_MODELS_ARGS='models'
# Antigravity names no project variable: the payload's cwd is the workspace. Nightshift sets this one
# for the processes it starts, and their hooks read it first.
NS_HOST_PROJECT_ENV='NIGHTSHIFT_PROJECT_DIR'
NS_HOST_DETECT_ENV='ANTIGRAVITY_AGENT ANTIGRAVITY_CONVERSATION_ID'
NS_HOST_INPUT_ENV=''
NS_HOST_TRANSCRIPT_ENV=''
NS_HOST_IN_SESSION='.conversationId'
NS_HOST_IN_COMMAND='.toolCall.args.CommandLine'
NS_HOST_IN_CWD='.cwd // .workspacePaths[0]'
NS_HOST_IN_FILEPATH='.toolCall.args.Path'
NS_HOST_IN_TRANSCRIPT='.transcriptPath'
NS_HOST_IN_TOOL='.toolCall.name'
NS_HOST_IN_PROMPT='.lastUserInput'
NS_HOST_IN_STOP_STATUS='.terminationReason'
NS_HOST_IN_TOOL_INPUT='.toolCall.args'

NS_HOST_SHELL_TOOLS='run_command'
NS_HOST_QUESTION_TOOLS='ask_question'
NS_HOST_BINDING_TOOLS='run_command ask_question write_file edit_file'
# Tools whose payload names the files they write.
NS_HOST_WRITE_TOOLS='write_file edit_file'

NS_HOST_DENY='{"decision":"deny","reason":@R@}'
# A stop the gate holds: "continue" re-enters the loop with the reason as a system message.
NS_HOST_BLOCK='{"decision":"continue","reason":@R@}'
NS_HOST_RELEASE=''
NS_HOST_PROMPT_BLOCK=''
NS_HOST_CONTEXT='{"injectSteps":[{"systemMessage":{"systemMessage":@R@}}]}'
# Only a session start hands the model context; a tool's result carries none.
NS_HOST_CONTEXT_EVENTS='SessionStart'

# Antigravity has no session-end event.
NS_HOST_OWNER_END_REASONS=''
NS_HOST_END_REASON_DEFAULT=unknown
NS_HOST_VOUCHES_ANCESTRY=0
NS_HOST_USAGE_SOURCE=transcript
# Said at Start when this host records no launch scope at all, so inheriting one can never succeed.
NS_HOST_UNRECORDED_SCOPE='Antigravity records no launch scope, so under inherit-recorded-scope an unattended revival and a watchman clock-out are impossible.'
# What the watchman tells the owner when this host has been working and no Nightshift hook has run.
NS_HOST_HOOKS_TRUST='Install Nightshift where Antigravity loads plugins, in the user profile or .agents/plugins for one workspace, and allow its hooks.'

# The owner cancelled the turn: release without reinjecting or clocking out.
host_stop_released() { # <stop-status>
  [ "${1:-}" = USER_CANCELED ]
}

# The install Antigravity holds for Nightshift, under its global plugins folder.
host_current_install() { # <home>
  local p="$1/$NS_HOST_PLUGIN_DIR/nightshift"
  [ -d "$p" ] && ns_plugin_install_usable "$p" antigravity || return 0
  ns_watchman_canon_dir "$p"
}

# Start's permission note.
host_check_permissions() {
  warn "permissions Antigravity asks before tools its policy does not allow; a prompt mid-shift waits for the owner, and a headless revival (agy -p) answers none - allow the commands the shift needs in Antigravity's settings"
}

# A helper or background worker's command line at <scope>, in NS_WORKER_ARGV. Optional model and
# effort become --model and --effort. Status 1 for a scope this host cannot launch at, or for a
# model or effort that is not one word.
host_worker_command() { # <ns> <scope> <project> <prompt> [plan] [model] [effort]
  NS_WORKER_SESSION=""
  [ "$2" = host-default ] || return 1
  NS_WORKER_ARGV=(agy --add-dir "$3" "-p=$4")
  ns_worker_launch_choice antigravity "${6:-}" "${7:-}" || return 1
  ns_worker_choice_insert
}
