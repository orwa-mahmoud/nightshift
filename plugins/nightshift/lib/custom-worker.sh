# shellcheck shell=bash
# custom-worker.sh — an agent CLI the owner named in workers.custom.
#
# The name is the only thing a plan, a contract or an item line may say. The command
# is the template in rules.json. Nothing here reads a command out of item text, and
# nothing runs the template through a shell.

_NS_CUSTOM_AWK="${BASH_SOURCE[0]%/*}/custom-worker.awk"

# ns_custom_worker_name_ok <name> — one worker name. A command, a path or a flag is not one.
ns_custom_worker_name_ok() {
  case "${1:-}" in
    '' | *[!a-z0-9-]*) return 1 ;;
  esac
  case "$1" in
    -*) return 1 ;;
  esac
  return 0
}

# ns_custom_name_from_line <text> — the worker name on a Worker: line, when that line is
# only a name. A second word is a command, and this prints nothing and runs nothing.
ns_custom_name_from_line() {
  local line="${1:-}" name
  case "$line" in
    *Worker:*) line="${line#*Worker:}" ;;
    *) return 1 ;;
  esac
  name="${line#"${line%%[![:space:]]*}"}"
  name="${name%"${name##*[![:space:]]}"}"
  case "$name" in
    '' | *[[:space:]]*) return 1 ;;
  esac
  ns_custom_worker_name_ok "$name" || return 1
  printf '%s' "$name"
}

# ns_custom_worker_argv <template> <prompt> <workdir> — NS_CUSTOM_ARGV, one word per placeholder
# replacement. Status 1 when the template has no words.
ns_custom_worker_argv() {
  local tmp word
  NS_CUSTOM_ARGV=()
  tmp="$(mktemp "${TMPDIR:-/tmp}/ns-custom.XXXXXX")" || return 1
  NS_CUSTOM_TEMPLATE="$1" NS_CUSTOM_PROMPT="$2" NS_CUSTOM_WORKDIR="$3" \
    "$(ns_rules_awk_bin)" -v mode=argv -f "$_NS_CUSTOM_AWK" </dev/null >"$tmp" || { rm -f "$tmp"; return 1; }
  while IFS= read -r -d '' word; do
    NS_CUSTOM_ARGV+=("$word")
  done <"$tmp"
  rm -f "$tmp"
  [ "${#NS_CUSTOM_ARGV[@]}" -gt 0 ]
}

# ns_custom_usage_text <log> <format> <input-path> <output-path> — input=N,output=N, or the
# word unavailable. A missing field is never zero and never guessed.
ns_custom_usage_text() {
  local fields=""
  if [ "${2:-}" != json-line ] || [ -z "${3:-}" ] || [ -z "${4:-}" ] || [ ! -f "${1:-}" ] || [ -L "$1" ]; then
    printf 'unavailable'
    return 0
  fi
  fields="$("$(ns_rules_awk_bin)" -v mode=usage -v inpath="$3" -v outpath="$4" -f "$_NS_CUSTOM_AWK" "$1" 2>/dev/null)" || fields=""
  case "$fields" in
    input=[0-9]*,output=[0-9]*) printf '%s' "$fields" ;;
    *) printf 'unavailable' ;;
  esac
}

# ns_custom_usage_record <ns> <worker> <log> <format> <input-path> <output-path>
# — write a reading when the definition names both fields and the log has them.
# Unavailable writes nothing.
ns_custom_usage_record() {
  local text
  text="$(ns_custom_usage_text "$3" "$4" "$5" "$6")"
  case "$text" in
    input=*) ns_usage_record "$1" "$2" "" stop-payload "custom:$2:${NIGHTSHIFT_RUN-}" 0 "$text" || true ;;
  esac
}

# ns_custom_worker_load <workspace> <name> — the template and the optional usage paths.
# NS_CUSTOM_ERR names a refusal. The program is the template's first word, looked up on PATH.
# shellcheck disable=SC2034 # read by start-helper.sh
ns_custom_worker_load() {
  local f cmd
  NS_CUSTOM_ERR=""
  NS_CUSTOM_COMMAND=""
  NS_CUSTOM_FORMAT=""
  NS_CUSTOM_INPUT=""
  NS_CUSTOM_OUTPUT=""
  NS_CUSTOM_BIN=""
  ns_custom_worker_name_ok "$2" || { NS_CUSTOM_ERR="custom worker $2 is not a worker name"; return 1; }
  ns_layout_set f "$1/.nightshift" rules || { NS_CUSTOM_ERR="no rules file"; return 1; }
  [ -f "$f" ] && [ ! -L "$f" ] || { NS_CUSTOM_ERR="no rules file"; return 1; }
  cmd="$(ns_rules_get_in "$f" workers "custom.$2.command")" || cmd=""
  [ -n "$cmd" ] || { NS_CUSTOM_ERR="custom worker $2 is not defined in rules.json"; return 1; }
  case "$cmd" in
    *'{prompt}'*) ;;
    *) NS_CUSTOM_ERR="custom worker $2 command has no {prompt} placeholder"; return 1 ;;
  esac
  case "$cmd" in
    *'{workdir}'*) ;;
    *) NS_CUSTOM_ERR="custom worker $2 command has no {workdir} placeholder"; return 1 ;;
  esac
  NS_CUSTOM_COMMAND="$cmd"
  NS_CUSTOM_FORMAT="$(ns_rules_get_in "$f" workers "custom.$2.usage.format" 2>/dev/null || true)"
  NS_CUSTOM_INPUT="$(ns_rules_get_in "$f" workers "custom.$2.usage.inputTokens" 2>/dev/null || true)"
  NS_CUSTOM_OUTPUT="$(ns_rules_get_in "$f" workers "custom.$2.usage.outputTokens" 2>/dev/null || true)"
  NS_CUSTOM_BIN="${cmd%%[[:space:]]*}"
  case "$NS_CUSTOM_BIN" in
    *'{'*) NS_CUSTOM_ERR="custom worker $2 command does not start with a program"; return 1 ;;
  esac
  command -v "$NS_CUSTOM_BIN" >/dev/null 2>&1 || {
    NS_CUSTOM_ERR="custom worker $NS_CUSTOM_BIN is not installed or not on PATH"
    return 1
  }
}

# ns_custom_worker_names <workspace> — one defined name per line, sorted.
ns_custom_worker_names() {
  local f
  ns_layout_set f "$1/.nightshift" rules 2>/dev/null || return 0
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  ns_rules_load "$f" || return 0
  printf '%s\n' "$NS_RULES_ROWS" | awk -F '\t' '
    $1 == "workers" && $4 == "s" && $2 ~ /^custom\.[a-z0-9-]+\.command$/ {
      split($2, p, ".")
      print p[2]
    }
  ' | LC_ALL=C sort -u
}

# ns_custom_hosts_report <workspace> — one block per custom worker, after the host blocks.
ns_custom_hosts_report() {
  local name cmd bin first=1 f
  [ -n "${1:-}" ] || return 0
  ns_layout_set f "$1/.nightshift" rules 2>/dev/null || return 0
  while IFS= read -r name; do
    [ -n "$name" ] || continue
    if [ "$first" -eq 1 ]; then
      printf '\n'
    fi
    first=0
    cmd="$(ns_rules_get_in "$f" workers "custom.$name.command" 2>/dev/null || true)"
    bin="${cmd%%[[:space:]]*}"
    printf 'custom %s\ncommand %s\n' "$name" "$bin"
    if command -v "$bin" >/dev/null 2>&1; then
      printf 'installed yes\n'
    else
      printf 'installed not installed\n'
    fi
  done <<EOF
$(ns_custom_worker_names "$1")
EOF
}

# ns_custom_worker_verdict <workspace> — edits when the helper worktree differs from the
# commit it started at, unusable when the worker changed nothing.
ns_custom_worker_verdict() {
  local wt="" base="" head=""
  wt="$(ns_shift_worktree_field "$1" path 2>/dev/null || true)"
  base="$(ns_shift_worktree_field "$1" base 2>/dev/null || true)"
  if [ -z "$wt" ] || [ ! -d "$wt" ]; then
    printf 'unusable'
    return 0
  fi
  if [ -n "$(git -C "$wt" status --porcelain 2>/dev/null)" ]; then
    printf 'edits'
    return 0
  fi
  head="$(git -C "$wt" rev-parse HEAD 2>/dev/null || true)"
  if [ -n "$base" ] && [ -n "$head" ] && [ "$head" != "$base" ]; then
    printf 'edits'
    return 0
  fi
  printf 'unusable'
}

# ns_custom_worker_launch <ns> <name> <workdir> <prompt> <parent> <helper>
# — the template, in the worktree, with no lease, no revival and no gate. Prints the pid.
# The wrapper records exit and ended, reads tokens when the definition says how, and on a
# zero exit closes the helper run. Status 1 when the process does not start.
ns_custom_worker_launch() {
  local ns="$1" name="$2" work="$3" prompt="$4" parent="$5" helper="$6"
  local out result ended armed lib pid script
  ns_custom_worker_argv "$NS_CUSTOM_COMMAND" "$prompt" "$work" || return 1
  out="$(ns_layout_path "$ns" worker-output)"
  result="$(ns_layout_path "$ns" worker-result)"
  ended="$(ns_layout_path "$ns" ended)"
  armed="$(ns_layout_path "$ns" armed)"
  lib="${BASH_SOURCE[0]%/*}/lib.sh"
  mkdir -p "${out%/*}" "${result%/*}" || return 1
  {
    printf 'host=%s\n' "$name"
    printf 'worker=%s\n' "$name"
    printf 'output=%s\n' "$out"
    printf 'started=%s\n' "$(ns_local_now second)"
  } >"$result" || return 1
  script=$(cat <<'WRAP'
set -u
result="$1"; ended="$2"; armed="$3"; nsdir="$4"; parent="$5"; helper="$6"
worker="$7"; lib="$8"; log="$9"; fmt="${10}"; inpath="${11}"; outpath="${12}"
shift 12
unset NIGHTSHIFT_REVIVAL NIGHTSHIFT_LEASE_GENERATION NIGHTSHIFT_LEASE_NONCE NIGHTSHIFT_WORKER_MARK || true
rc=127
if [ "$#" -gt 0 ]; then
  "$@"; rc=$?
fi
if [ -f "$lib" ]; then
  # shellcheck disable=SC1090
  . "$lib" >/dev/null 2>&1 || :
  NIGHTSHIFT_RUN="$helper"
  export NIGHTSHIFT_RUN
  if command -v ns_custom_usage_record >/dev/null 2>&1; then
    ns_custom_usage_record "$nsdir" "$worker" "$log" "$fmt" "$inpath" "$outpath" >/dev/null 2>&1 || true
  fi
  if [ "$rc" -eq 0 ]; then
    if command -v _ns_usage_ensure_gate >/dev/null 2>&1 && _ns_usage_ensure_gate >/dev/null 2>&1; then
      ns_gate_usage_handback "$nsdir" "${nsdir%/.nightshift}" >/dev/null 2>&1 ||
        NIGHTSHIFT_RUN="$parent" ns_shift_log "$nsdir" "helper $helper could not close its item's session" || true
    fi
    : >"$ended" 2>/dev/null || :
    rm -f "$armed" 2>/dev/null || :
    if command -v ns_shift_log >/dev/null 2>&1; then
      NIGHTSHIFT_RUN="$parent" ns_shift_log "$nsdir" "helper $helper clocked out: the worker finished" || true
    fi
  fi
fi
{ printf 'exit=%s\n' "$rc"
  [ "$rc" -le 128 ] || printf 'signal=%s\n' "$(kill -l "$((rc - 128))" 2>/dev/null)"
  printf 'ended=%s\n' "$(date '+%Y-%m-%d %H:%M:%S %z')"; } >>"$result" 2>/dev/null
exit "$rc"
WRAP
)
  pid="$(
    cd "$work" || exit 1
    # shellcheck disable=SC2086
    ns_detach "$out" bash -c "$script" ns-custom "$result" "$ended" "$armed" "$ns" "$parent" "$helper" \
      "$name" "$lib" "$out" "$NS_CUSTOM_FORMAT" "$NS_CUSTOM_INPUT" "$NS_CUSTOM_OUTPUT" \
      "${NS_CUSTOM_ARGV[@]}"
    printf '%s' "$NS_DETACHED_PID"
  )" || return 1
  case "$pid" in
    '' | *[!0-9]*) return 1 ;;
  esac
  printf 'pid=%s\n' "$pid" >>"$result" || return 1
  printf '%s' "$pid"
}
