# shellcheck shell=bash
# hosts.sh — what the library reads from hosts/<host>.sh, the one place a host is described. Each
# descriptor is read once, when this file loads, and every lookup uses that copy: a watchman whose
# install was removed under it still knows its hosts and can find the install that replaced it.
# Data fields are read as text, never by sourcing the descriptor, so a caller gets a host's data
# without its hook functions. Loads on its own: the dispatch shims source ownership.sh, which needs it.

_ns_hosts_dir="${BASH_SOURCE[0]%/*}/../hosts"
_ns_host_list=""
for _ns_host_file in "$_ns_hosts_dir"/*.sh; do
  [ -f "$_ns_host_file" ] || continue
  _ns_host_name="${_ns_host_file##*/}"
  _ns_host_name="${_ns_host_name%.sh}"
  case "$_ns_host_name" in '' | *[!a-z0-9-]*) continue ;; esac
  IFS= read -r -d '' "_ns_host_src_${_ns_host_name//-/_}" <"$_ns_host_file" || :
  _ns_host_list="${_ns_host_list:+$_ns_host_list }$_ns_host_name"
done
unset _ns_host_file _ns_host_name

# ns_host_known <host> — status 0 when the plugin ships a descriptor for that host name.
ns_host_known() {
  case "${1:-}" in '' | *[!a-z0-9-]*) return 1 ;; esac
  ns_list_has "$1" "$_ns_host_list"
}

# ns_host_names — every host with a descriptor, one name per line.
ns_host_names() {
  local h
  for h in $_ns_host_list; do printf '%s\n' "$h"; done
}

# ns_host_source <host> — the descriptor's text, as read when the library loaded.
ns_host_source() {
  local v
  ns_host_known "$1" || return 1
  v="_ns_host_src_${1//-/_}"
  printf '%s' "${!v}"
}

# ns_host_field <host> <FIELD> — the descriptor's NS_HOST_<FIELD> value, empty when the descriptor
# does not set it. Status 1 for a host with no descriptor. The first assignment only.
ns_host_field() {
  local line value
  ns_host_known "$1" || return 1
  case "$2" in '' | *[!A-Z_]*) return 1 ;; esac
  while IFS= read -r line; do
    # A checkout with Windows line endings leaves a carriage return on every line.
    line="${line%$'\r'}"
    case "$line" in
      "NS_HOST_$2="*) value="${line#"NS_HOST_$2="}" ;;
      *) continue ;;
    esac
    case "$value" in
      \'*\') value="${value#\'}"; printf '%s\n' "${value%\'}" ;;
      *[\'[:space:]]*) ;;
      *) printf '%s\n' "$value" ;;
    esac
    return 0
  done <<EOF
$(ns_host_source "$1")
EOF
}

# ns_list_has <word> <space-separated list> — status 0 when the list names the word.
ns_list_has() {
  case " $2 " in *" $1 "*) return 0 ;; esac
  return 1
}

# ns_host_call <host> <function> [args...] — run that host's descriptor function in this shell, so
# it can use and set the caller's state (the runtime's ok/warn/refuse, REFUSED). Status 3 when the
# host defines no such function, otherwise the function's own. Loading the descriptor sets its
# NS_HOST_* data, so this is for the runtime scripts, never for a hook that runs as another host.
# A descriptor whose file was removed under a running process answers only for the host that
# process already loaded (a watchman's own).
ns_host_call() {
  local host="$1" fn="$2" file
  shift 2
  ns_host_known "$host" || return 3
  file="$_ns_hosts_dir/$host.sh"
  if [ -f "$file" ]; then
    unset -f "$fn" 2>/dev/null || :
    # shellcheck source=plugins/nightshift/hosts/claude.sh
    . "$file"
  elif [ "${NS_HOST:-}" != "$host" ]; then
    return 3
  fi
  declare -F "$fn" >/dev/null || return 3
  "$fn" "$@"
}

# ns_host_project_env <host> — the variable that names the project for that host's processes.
ns_host_project_env() {
  local list
  list="$(ns_host_field "$1" PROJECT_ENV)" || return 1
  printf '%s' "${list%% *}"
}

# ns_env_names_host <host> — status 0 when a variable the host's descriptor lists in DETECT_ENV is
# set, and no host its DETECT_MASKED_BY names is set too.
ns_env_names_host() {
  local masked
  for masked in $(ns_host_field "$1" DETECT_MASKED_BY); do
    _ns_env_lists_set "$masked" && return 1
  done
  _ns_env_lists_set "$1"
}
_ns_env_lists_set() { # <host>
  local name
  for name in $(ns_host_field "$1" DETECT_ENV); do
    [ -z "${!name:-}" ] || return 0
  done
  return 1
}

# ns_env_host <plugin-root> — the host this process runs under, from the environment the hooks
# already read: NIGHTSHIFT_HOST when set, else the one host the environment names. Never from
# searching, and never from a model-authored file: a wrong answer here picks the wrong watchman.
# When the environment names more than one host, the copy's installing host breaks the tie, then a
# host whose descriptor sets DETECT_WINS. `unknown` when none is named.
ns_env_host() {
  local owner h
  local -a named=()
  if [ -n "${NIGHTSHIFT_HOST:-}" ]; then
    printf '%s' "$NIGHTSHIFT_HOST"
    return 0
  fi
  for h in $(ns_host_names); do
    ns_env_names_host "$h" && named+=("$h")
  done
  case "${#named[@]}" in
    0) printf 'unknown'; return 0 ;;
    1) printf '%s' "${named[0]}"; return 0 ;;
  esac
  owner="$(ns_installing_host "$1")"
  for h in "${named[@]}"; do
    [ "$h" != "$owner" ] || { printf '%s' "$h"; return 0; }
  done
  for h in "${named[@]}"; do
    [ "$(ns_host_field "$h" DETECT_WINS)" != 1 ] || { printf '%s' "$h"; return 0; }
  done
  printf '%s' "${named[0]}"
}

# ns_hosts_report — one block per supported host, in name order, for `ns hosts`.
# The probes are that host's BIN, VERSION_ARGS, AUTH_ARGS and MODELS_ARGS. stdin is closed and no
# prompt is passed, so a probe never spends tokens. A missing CLI reads "not installed". A CLI with
# no model list, or an empty one, is one line: model default. Sign-in is unknown where the CLI
# cannot say.
ns_hosts_split() { # <words> — sets NS_HOSTS_ARGV
  NS_HOSTS_ARGV=()
  local rest="${1:-}" word
  rest="${rest#"${rest%%[![:space:]]*}"}"
  while [ -n "$rest" ]; do
    word="${rest%%[[:space:]]*}"
    NS_HOSTS_ARGV+=("$word")
    if [ "$rest" = "$word" ]; then
      rest=""
    else
      rest="${rest#"$word"}"
      rest="${rest#"${rest%%[![:space:]]*}"}"
    fi
  done
}

# ns_hosts_capture <merge-stderr:0|1> <bin> [arg...] — the probe's text. A failing probe still
# returns what it printed.
# ns_hosts_capture <merge> <bin> [args...] — what the probe prints. A probe that has not finished
# after NS_HOSTS_PROBE_SECONDS (10) is ended, so a CLI waiting on the network cannot hold the list.
ns_hosts_capture() {
  local merge="$1" bin="$2" out pid ticks=0 limit
  shift 2
  limit=$(( ${NS_HOSTS_PROBE_SECONDS:-10} * 10 ))
  out="$(mktemp "${TMPDIR:-/tmp}/ns-hosts.XXXXXX")" || return 0
  if [ "$merge" = 1 ]; then
    "$bin" "$@" </dev/null >"$out" 2>&1 &
  else
    "$bin" "$@" </dev/null >"$out" 2>/dev/null &
  fi
  pid=$!
  while kill -0 "$pid" 2>/dev/null && [ "$ticks" -lt "$limit" ]; do
    sleep 0.1
    ticks=$((ticks + 1))
  done
  kill "$pid" 2>/dev/null || :
  wait "$pid" 2>/dev/null || :
  cat "$out"
  rm -f "$out"
}

ns_hosts_probe_text() { # <merge> <bin> <args>
  ns_hosts_split "${3:-}"
  if [ ${#NS_HOSTS_ARGV[@]} -eq 0 ]; then
    ns_hosts_capture "$1" "$2"
  else
    ns_hosts_capture "$1" "$2" "${NS_HOSTS_ARGV[@]}"
  fi
}

ns_hosts_line_trim() {
  local line="${1:-}"
  line="${line%$'\r'}"
  line="${line#"${line%%[![:space:]]*}"}"
  line="${line%"${line##*[![:space:]]}"}"
  printf '%s' "$line"
}

ns_hosts_version_token() {
  local line="" tok rest="${1:-}"
  while IFS= read -r line || [ -n "${line:-}" ]; do
    line="$(ns_hosts_line_trim "$line")"
    [ -n "$line" ] || continue
    break
  done <<< "$rest"
  line="$(ns_hosts_line_trim "$line")"
  for tok in $line; do
    case "$tok" in
      [0-9]*) printf '%s' "$tok"; return 0 ;;
    esac
  done
  printf '%s' "$line"
}

# ns_hosts_signed_in <text> <probed 0|1>
ns_hosts_signed_in() {
  local text="$1"
  if [ "${2:-0}" != 1 ]; then
    printf 'unknown'
    return 0
  fi
  if printf '%s' "$text" | tr -d '\r' | grep -q -i -E 'not logged in|not signed in'; then
    printf 'no'
    return 0
  fi
  if printf '%s' "$text" | tr -d '\r' | grep -q -E '"loggedIn"[[:space:]]*:[[:space:]]*false'; then
    printf 'no'
    return 0
  fi
  if printf '%s' "$text" | tr -d '\r' | grep -q -i 'logged in'; then
    printf 'yes'
    return 0
  fi
  if printf '%s' "$text" | tr -d '\r' | grep -q -E '"loggedIn"[[:space:]]*:[[:space:]]*true'; then
    printf 'yes'
    return 0
  fi
  printf 'unknown'
}

ns_hosts_seen() {
  local id="$1" one
  # The seen list is space-separated ids. An id cannot contain a space.
  # shellcheck disable=SC2086
  for one in ${NS_HOSTS_SEEN:-}; do
    [ "$one" = "$id" ] && return 0
  done
  return 1
}

ns_hosts_models() { # <bin> <args>
  local bin="$1" args="${2:-}" text="" line id label count=0
  NS_HOSTS_SEEN=""
  if [ -z "$args" ]; then
    printf 'model default\n'
    return 0
  fi
  text="$(ns_hosts_probe_text 0 "$bin" "$args")"
  while IFS= read -r line || [ -n "${line:-}" ]; do
    line="$(ns_hosts_line_trim "$line")"
    [ -n "$line" ] || continue
    id=""
    label=""
    case "$line" in
      *$'\t'*)
        id="${line%%$'\t'*}"
        label="${line#*$'\t'}"
        ;;
      *" - "*)
        id="${line%%" - "*}"
        label="${line#*" - "}"
        ;;
      *) continue ;;
    esac
    ns_worker_name_ok "$id" || continue
    ns_hosts_seen "$id" && continue
    NS_HOSTS_SEEN="${NS_HOSTS_SEEN:+$NS_HOSTS_SEEN }$id"
    count=$((count + 1))
    case "$label" in
      *'(default)'*) printf 'model %s default\n' "$id" ;;
      *) printf 'model %s\n' "$id" ;;
    esac
  done <<< "$text"
  if [ "$count" -eq 0 ]; then
    printf 'model default\n'
  fi
}

ns_hosts_one() {
  local host="$1" bin ver_args auth_args model_args text ver probed=0
  bin="$(ns_host_field "$host" BIN 2>/dev/null || true)"
  ver_args="$(ns_host_field "$host" VERSION_ARGS 2>/dev/null || true)"
  auth_args="$(ns_host_field "$host" AUTH_ARGS 2>/dev/null || true)"
  model_args="$(ns_host_field "$host" MODELS_ARGS 2>/dev/null || true)"
  printf 'host %s\n' "$host"
  printf 'cli %s\n' "$bin"
  if [ -z "$bin" ] || ! command -v "$bin" >/dev/null 2>&1; then
    printf 'installed not installed\nversion\nsigned-in\nmodel\n'
    return 0
  fi
  printf 'installed yes\n'
  text="$(ns_hosts_probe_text 1 "$bin" "$ver_args")"
  ver="$(ns_hosts_version_token "$text")"
  if [ -n "$ver" ]; then printf 'version %s\n' "$ver"; else printf 'version\n'; fi
  if [ -n "$auth_args" ]; then probed=1; fi
  if [ "$probed" -eq 1 ]; then
    text="$(ns_hosts_probe_text 1 "$bin" "$auth_args")"
  else
    text=""
  fi
  printf 'signed-in %s\n' "$(ns_hosts_signed_in "$text" "$probed")"
  ns_hosts_models "$bin" "$model_args"
}

ns_hosts_report() {
  local host first=1 ws=""
  while IFS= read -r host; do
    [ -n "$host" ] || continue
    if [ "$first" -eq 0 ]; then printf '\n'; fi
    first=0
    ns_hosts_one "$host"
  done <<EOF
$(ns_host_names | LC_ALL=C sort)
EOF
  ws="$(ns_workspace_root "${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}" 2>/dev/null || true)"
  [ -n "$ws" ] || return 0
  ns_custom_hosts_report "$ws"
}
