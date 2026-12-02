#!/usr/bin/env bash
# hook-io.sh — every host's wire format, driven by the host descriptor in hosts/<host>.sh. The
# hooks decide; this file is the only place that parses a payload or prints a reply.
#
# Reading fills NS_IN_* from the payload: session id, transcript path, tool name, command, cwd,
# stop status, session-end reason, file path, prompt, session-start source and typed command name.
# jq is preferred; without it each field is pulled out with sed so no guard goes dark. When no
# command can be extracted the raw payload stands in as the match target, so a broken parse never
# disables a string guard.

# _ns_hook_sed_field <raw> <jq-expression> — the first non-empty value among the expression's
# plain keys, read with sed. `.a.b // .c` tries b, then c; array steps are left to jq.
_ns_hook_sed_field() {
  local raw="$1" rest="$2" alt key value
  while [ -n "$rest" ]; do
    alt="${rest%%//*}"
    case "$rest" in *//*) rest="${rest#*//}" ;; *) rest="" ;; esac
    case "$alt" in *'['*) continue ;; esac
    key="${alt##*.}"
    key="${key//[[:space:]]/}"
    [ -n "$key" ] || continue
    if [ "$key" = command ]; then
      # Greedy: a command keeps every quote inside it.
      value="$(printf '%s' "$raw" | sed -n 's/.*"command"[[:space:]]*:[[:space:]]*"\(.*\)".*/\1/p')"
    else
      value="$(printf '%s' "$raw" | sed -n 's/.*"'"$key"'"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')"
    fi
    if [ -n "$value" ]; then
      printf '%s' "$value"
      return 0
    fi
  done
}

# ns_hook_read_input [payload] — read the payload under a bound, so neither a manual run nor a
# descriptor that never closes hangs the hook, and fill NS_IN_*.
ns_hook_read_input() {
  local name expressions value i
  NS_IN_RAW="$(ns_read_stdin_bounded 2)"
  [ -n "$NS_IN_RAW" ] || NS_IN_RAW="${1:-}"
  for name in $NS_HOST_INPUT_ENV; do
    [ -z "$NS_IN_RAW" ] || break
    NS_IN_RAW="${!name:-}"
  done
  expressions=(
    "$NS_HOST_IN_SESSION" "$NS_HOST_IN_TRANSCRIPT" "$NS_HOST_IN_TOOL" "$NS_HOST_IN_COMMAND" "$NS_HOST_IN_CWD"
    "$NS_HOST_IN_STOP_STATUS" '.reason' "$NS_HOST_IN_FILEPATH" "$NS_HOST_IN_PROMPT" '.source' '.command_name'
  )
  local -a values=()
  if command -v jq >/dev/null 2>&1; then
    # One jq run for every field. A payload jq cannot parse yields no fields at all, never a
    # guess: the guards that need them then fall back to the raw payload.
    local program="" sep=""
    for i in "${expressions[@]}"; do
      program="$program$sep((try ($i) catch null) // \"\" | tostring | gsub(\"\\u0000\"; \"\"))"
      sep=", "
    done
    while IFS= read -r -d '' value; do
      values+=("$value")
    done < <(printf '%s' "$NS_IN_RAW" | jq -j "[$program] | map(. + \"\\u0000\") | add" 2>/dev/null)
    if [ "${#values[@]}" -ne "${#expressions[@]}" ]; then
      values=()
      for i in "${expressions[@]}"; do values+=(""); done
    fi
  else
    for i in "${expressions[@]}"; do
      values+=("$(_ns_hook_sed_field "$NS_IN_RAW" "$i")")
    done
  fi
  NS_IN_SESSION_ID="${values[0]}"
  NS_IN_TRANSCRIPT="${values[1]}"
  NS_IN_TOOL="${values[2]}"
  NS_IN_CMD="${values[3]}"
  NS_IN_CWD="${values[4]}"
  NS_IN_STOP_STATUS="${values[5]}"
  NS_IN_END_REASON="${values[6]}"
  NS_IN_FILEPATH="${values[7]}"
  NS_IN_PROMPT="${values[8]}"
  NS_IN_SOURCE="${values[9]}"
  NS_IN_COMMAND_NAME="${values[10]}"
  [ -n "$NS_IN_CMD" ] || NS_IN_CMD="$NS_IN_RAW"
  for name in $NS_HOST_TRANSCRIPT_ENV; do
    [ -z "$NS_IN_TRANSCRIPT" ] || break
    NS_IN_TRANSCRIPT="${!name:-}"
  done
  export NS_IN_RAW NS_IN_SESSION_ID NS_IN_TRANSCRIPT NS_IN_TOOL NS_IN_CMD NS_IN_CWD \
    NS_IN_STOP_STATUS NS_IN_END_REASON NS_IN_FILEPATH NS_IN_PROMPT NS_IN_SOURCE NS_IN_COMMAND_NAME
}

# ns_hook_mentions_tool <name> — status 0 when the raw payload names the tool although field
# extraction failed. The belt under the parse: a mangled payload still trips rules keyed to a tool.
ns_hook_mentions_tool() {
  local key="${NS_HOST_IN_TOOL##*.}"
  printf '%s' "${NS_IN_RAW:-}" | grep -q '"'"$key"'"[[:space:]]*:[[:space:]]*"'"$1"'"'
}

# ns_hook_project_dir — where the shift lives: the host's own project variable, then the payload
# cwd, then the hook's working directory.
ns_hook_project_dir() {
  local name
  for name in $NS_HOST_PROJECT_ENV; do
    if [ -n "${!name:-}" ]; then
      printf '%s' "${!name}"
      return 0
    fi
  done
  printf '%s' "${NS_IN_CWD:-$PWD}"
}

# ns_json_string <text> — the text as one JSON string literal.
ns_json_string() {
  if command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -Rs .
    return
  fi
  printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/	/\\t/g' \
    | awk 'NR > 1 { printf "\\n" } { printf "%s", $0 }' | tr -d '\000-\037')"
}

# _ns_hook_fill <template> <text> [event] — the template with every @R@ replaced by the text as a
# JSON string and @EVENT@ by the event name. Plain splitting rather than ${//}: a replacement
# containing & must reach the host unchanged on every Bash.
_ns_hook_fill() {
  local template="$1" literal out=""
  literal="$(ns_json_string "$2")"
  while :; do
    case "$template" in
      *@EVENT@*) template="${template%%@EVENT@*}${3:-}${template#*@EVENT@}" ;;
      *) break ;;
    esac
  done
  while :; do
    case "$template" in
      *@R@*)
        out="$out${template%%@R@*}$literal"
        template="${template#*@R@}"
        ;;
      *) break ;;
    esac
  done
  printf '%s\n' "$out$template"
}

# ns_hook_emit_deny <reason> — refuse the tool call.
ns_hook_emit_deny() {
  _ns_hook_fill "$NS_HOST_DENY" "$1"
}

# ns_hook_emit_block <reason> — hold the stop; the host feeds the reason back as the next turn.
ns_hook_emit_block() {
  _ns_hook_fill "$NS_HOST_BLOCK" "$1"
}

# ns_hook_emit_release — let the stop through.
ns_hook_emit_release() {
  [ -z "$NS_HOST_RELEASE" ] || printf '%s\n' "$NS_HOST_RELEASE"
}

# ns_hook_emit_context <event> <text> — add context for the model, on the events where this host
# carries it. Elsewhere nothing is printed.
ns_hook_emit_context() {
  [ -n "$2" ] || return 0
  ns_list_has "$1" "$NS_HOST_CONTEXT_EVENTS" || return 0
  _ns_hook_fill "$NS_HOST_CONTEXT" "$2" "$1"
}

# ns_hook_emit_prompt_block <reason> — turn a prompt back before it is sent, where the host can.
ns_hook_emit_prompt_block() {
  [ -n "$NS_HOST_PROMPT_BLOCK" ] || return 0
  _ns_hook_fill "$NS_HOST_PROMPT_BLOCK" "$1"
}

# ns_host_has <function> — status 0 when this host's descriptor defines that optional function.
ns_host_has() {
  declare -F "$1" >/dev/null 2>&1
}
