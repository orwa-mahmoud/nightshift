#!/usr/bin/env bash
# workers.sh — who does the work, on a project and on one item.
#
#   workers.sh [--project DIR]
#   workers.sh [--project DIR] --role coordinator|helper|reviewer
#              [--host HOST] [--model NAME] [--effort LEVEL]
#   workers.sh [--project DIR] (--plan NAME | --run NAME) --item ID
#   workers.sh [--project DIR] (--plan NAME | --run NAME) --item ID
#              [--worker SPEC] [--review SPEC] [--fallback SPEC]
#
# With no role and no item, prints the three project defaults, one line each:
#   role <name> host <host> model <model> effort <effort>
# A flag that is present replaces that field. A flag that is absent leaves the
# field, and a role's fallback list and wait are left as they are. An empty
# --host, --model or --effort clears that field. A host must be one this plugin
# knows. An effort with no model is refused. Changing a default is refused
# while any shift is armed: stop it, then set the default again.
#
# With --item, prints that item's Worker, Review and Fallback lines:
#   worker <text>
#   review <text>
#   fallback <text>
# A spec is what follows the colon. Review may be `none`. Anything else is
# `<host>`, `<host> model <name>`, or `<host> model <name> effort <level>`.
# A fallback spec joins entries with `;` (or the word `then`). An empty spec
# removes the line. The lines are what a shift reads back.
#
# Exit: 0 done · 1 usage or the file could not be written · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

die() { # <status> <message> [what to do]
  printf 'workers: %s\n' "$2" >&2
  [ -z "${3:-}" ] || printf 'workers: %s\n' "$3" >&2
  exit "$1"
}

json_string() { printf '"%s"' "$1"; }

# awk -v reads backslash escapes, so a document passed that way is escaped once more.
awk_value() {
  printf '%s' "$1" | sed 's/\\/\\\\/g'
}

canon_file() { # <file> <dotted-key>
  local bin
  bin="$(ns_rules_awk_bin)" || return 1
  LC_ALL=C "$bin" -v mode=canonat -v key="$2" -f "$_NS_RULES_AWK_FILE" <"$1"
}

canon_text() { # <json> <key>
  local bin
  bin="$(ns_rules_awk_bin)" || return 1
  printf '%s\n' "$1" | LC_ALL=C "$bin" -v mode=canonat -v key="$2" -f "$_NS_RULES_AWK_FILE"
}

# The text of a JSON string, or empty for null and for an absent key.
unquote() {
  local v="$1"
  case "$v" in
    '' | null) return 0 ;;
    \"*\")
      v="${v#\"}"
      printf '%s' "${v%\"}"
      ;;
    *) printf '%s' "$v" ;;
  esac
}

rules_string() { # <file> <dotted-key>
  local got
  got="$(canon_file "$1" "$2")" || return 1
  unquote "$got"
}

json_field() { # <json> <key>
  local got
  got="$(canon_text "$1" "$2")" || return 1
  case "$got" in ERR*) return 1 ;; esac
  unquote "$got"
}

# One string field of a role object, rewritten and returned compact.
patch_field() { # <json> <key> <raw>
  local bin pretty compact
  bin="$(ns_rules_awk_bin)" || return 1
  pretty="$(printf '%s\n' "$1" | LC_ALL=C "$bin" -v mode=setblock -v key="$2" -v value="$(json_string "$3")" -f "$_NS_RULES_AWK_FILE")" || return 1
  case "$pretty" in ERR*) return 1 ;; esac
  compact="$(printf '%s\n' "$pretty" | LC_ALL=C "$bin" -v mode=canon -f "$_NS_RULES_AWK_FILE")" || return 1
  case "$compact" in ERR*) return 1 ;; esac
  printf '%s' "$compact"
}

# parse_seat <spec> — SEAT_KIND is none or seat, and the host, model and effort.
parse_seat() {
  local spec="$1"
  SEAT_KIND=seat
  SEAT_HOST=""
  SEAT_MODEL=""
  SEAT_EFFORT=""
  spec="${spec#"${spec%%[![:space:]]*}"}"
  spec="${spec%"${spec##*[![:space:]]}"}"
  [ -n "$spec" ] || return 1
  case "$spec" in
    *$'\n'* | *$'\r'*) return 1 ;;
  esac
  if [ "$spec" = none ]; then
    SEAT_KIND=none
    return 0
  fi
  set -f
  # shellcheck disable=SC2086
  set -- $spec
  set +f
  SEAT_HOST="$1"
  shift
  ns_host_known "$SEAT_HOST" || return 1
  while [ $# -gt 0 ]; do
    case "$1" in
      model)
        [ $# -ge 2 ] || return 1
        ns_worker_name_ok "$2" || return 1
        SEAT_MODEL="$2"
        shift 2
        ;;
      effort)
        [ $# -ge 2 ] || return 1
        ns_worker_name_ok "$2" || return 1
        SEAT_EFFORT="$2"
        shift 2
        ;;
      *) return 1 ;;
    esac
  done
  if [ -n "$SEAT_EFFORT" ] && [ -z "$SEAT_MODEL" ]; then
    return 1
  fi
  return 0
}

render_seat() {
  local line
  if [ "$SEAT_KIND" = none ]; then
    printf 'none'
    return 0
  fi
  line="$SEAT_HOST"
  [ -z "$SEAT_MODEL" ] || line="$line model $SEAT_MODEL"
  [ -z "$SEAT_EFFORT" ] || line="$line effort $SEAT_EFFORT"
  printf '%s' "$line"
}

# A worker or fallback entry. `none` is not a host.
canon_seat() {
  parse_seat "$1" || return 1
  [ "$SEAT_KIND" != none ] || return 1
  render_seat
}

canon_review() {
  parse_seat "$1" || return 1
  render_seat
}

# Entries separated by `;` or the word `then`, written back separated by `; `.
canon_fallback() {
  local spec="$1" rest part piece canon="" first=1
  spec="${spec// then /;}"
  rest="$spec"
  while [ -n "$rest" ]; do
    case "$rest" in
      *\;*) part="${rest%%;*}"; rest="${rest#*;}" ;;
      *) part="$rest"; rest="" ;;
    esac
    part="${part#"${part%%[![:space:]]*}"}"
    part="${part%"${part##*[![:space:]]}"}"
    [ -n "$part" ] || continue
    piece="$(canon_seat "$part")" || return 1
    if [ "$first" = 1 ]; then
      canon="$piece"
      first=0
    else
      canon="$canon; $piece"
    fi
  done
  [ -n "$canon" ] || return 1
  printf '%s' "$canon"
}

# Any armed run, including one the caller did not name.
shift_is_live() {
  local saved="${NIGHTSHIFT_RUN-}" live=1
  unset NIGHTSHIFT_RUN
  ns_layout_live "$NS" && live=0
  if [ -n "$saved" ]; then
    NIGHTSHIFT_RUN="$saved"
    export NIGHTSHIFT_RUN
  fi
  return "$live"
}

print_roles() {
  local rules name host model effort
  ns_layout_set rules "$NS" rules || die 1 "this layout names no rules file"
  [ -f "$rules" ] && [ ! -L "$rules" ] || die 1 "no rules.json — run Setup first"
  for name in coordinator helper reviewer; do
    host="$(rules_string "$rules" "workers.$name.host")" || die 1 "could not read rules.json"
    model="$(rules_string "$rules" "workers.$name.model")" || die 1 "could not read rules.json"
    effort="$(rules_string "$rules" "workers.$name.effort")" || die 1 "could not read rules.json"
    printf 'role %s host %s model %s effort %s\n' "$name" "$host" "$model" "$effort"
  done
}

set_role() {
  local rules role_json merged tmp escaped host model effort
  case "$ROLE" in
    coordinator | helper | reviewer) ;;
    *) die 1 "--role is coordinator, helper or reviewer" ;;
  esac
  if [ "$HOST_SET" != yes ] && [ "$MODEL_SET" != yes ] && [ "$EFFORT_SET" != yes ]; then
    die 1 "name a host, model or effort"
  fi
  ns_layout_set rules "$NS" rules || die 1 "this layout names no rules file"
  [ -f "$rules" ] && [ ! -L "$rules" ] || die 1 "no rules.json — run Setup first"
  ns_lock "$NS" || die 1 "the lock is busy" "wait, then run ns workers again"
  trap 'ns_unlock "$NS"' EXIT
  if shift_is_live; then
    die 2 "a shift is on; who does the work stays as it is until the shift stops" \
      "stop the shift with ns stop-shift, then set the default again"
  fi
  role_json="$(canon_file "$rules" "workers.$ROLE")" || die 1 "could not read rules.json"
  case "$role_json" in ERR*) die 1 "could not read rules.json" ;; esac
  if [ -z "$role_json" ] || [ "$role_json" = null ]; then
    role_json='{"effort":"","fallback":[],"host":"","model":""}'
  fi
  if [ "$HOST_SET" = yes ]; then
    if [ -n "$HOST_VALUE" ] && ! ns_host_known "$HOST_VALUE"; then
      die 2 "unknown host $HOST_VALUE" "use a host ns hosts lists"
    fi
    role_json="$(patch_field "$role_json" host "$HOST_VALUE")" || die 1 "could not update rules.json"
  fi
  if [ "$MODEL_SET" = yes ]; then
    if [ -n "$MODEL_VALUE" ] && ! ns_worker_name_ok "$MODEL_VALUE"; then
      die 2 "model $MODEL_VALUE is not a name a host accepts"
    fi
    role_json="$(patch_field "$role_json" model "$MODEL_VALUE")" || die 1 "could not update rules.json"
  fi
  if [ "$EFFORT_SET" = yes ]; then
    if [ -n "$EFFORT_VALUE" ] && ! ns_worker_name_ok "$EFFORT_VALUE"; then
      die 2 "effort $EFFORT_VALUE is not a name a host accepts"
    fi
    role_json="$(patch_field "$role_json" effort "$EFFORT_VALUE")" || die 1 "could not update rules.json"
  fi
  model="$(json_field "$role_json" model)" || die 1 "could not update rules.json"
  effort="$(json_field "$role_json" effort)" || die 1 "could not update rules.json"
  if [ -n "$effort" ] && [ -z "$model" ]; then
    die 2 "an effort needs a model" "set a model, or clear the effort"
  fi
  escaped="$(awk_value "{\"${ROLE}\":${role_json}}")"
  merged="$(ns_rules_merge_block "$rules" workers "$escaped")" || die 1 "could not update rules.json"
  case "$merged" in ERR*) die 1 "could not update rules.json" ;; esac
  tmp="$rules.tmp.$$"
  printf '%s\n' "$merged" >"$tmp" || die 1 "could not write rules.json"
  if ! NS_RULES_STRICT=1 NS_RULES_NO_COPY=1 ns_rules_load "$tmp"; then
    rm -f "$tmp"
    die 1 "rules.json would not load${NS_RULES_ERR:+: $NS_RULES_ERR}"
  fi
  mv -f "$tmp" "$rules" || { rm -f "$tmp"; die 1 "could not write rules.json"; }
  host="$(json_field "$role_json" host)" || host=""
  printf 'ok role %s host %s model %s effort %s\n' "$ROLE" "$host" "$model" "$effort"
}

# The plan file, or the named run's punch list. Sets ITEM_FILE.
item_file() {
  local key dir
  if [ -n "$PLAN" ] && [ -n "$RUN" ]; then
    die 1 "pass --plan or --run, not both"
  fi
  if [ -n "$PLAN" ]; then
    key="$(ns_receipt_slug "$PLAN")"
    [ -n "$key" ] || die 2 "that plan name has nothing to name a file by"
    dir="$(ns_plans_dir "$NS")" || die 2 "this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files"
    ITEM_FILE="$dir/$key.md"
    [ -f "$ITEM_FILE" ] && [ ! -L "$ITEM_FILE" ] || die 2 "no plan named $PLAN"
    return 0
  fi
  if [ -n "$RUN" ]; then
    ns_layout_per_run "$NS" punch-list || die 2 "--run needs a workspace that keeps named runs"
    ns_run_choose "$NS" "$RUN" || die 2 "$NS_RUN_ERR"
    ns_layout_set ITEM_FILE "$NS" punch-list || die 2 "no punch list for $RUN"
    [ -f "$ITEM_FILE" ] && [ ! -L "$ITEM_FILE" ] || die 2 "no punch list for $RUN"
    return 0
  fi
  die 1 "pass --plan or --run with --item"
}

# worker, review and fallback text for one item, one per line.
print_item_lines() {
  awk -v id="$ITEM" '
    function carries(s) { return s ~ ("<!--[[:space:]]*id:[[:space:]]*" id "[[:space:]]*-->") }
    function box(s) { return s ~ /^- \[[ xX-]\]/ }
    function heading(s) { return s ~ /^## / }
    function bare(s) { return s !~ /^[[:space:]]/ && s != "" }
    {
      line = $0
      sub(/\r$/, "", line)
      if (!in_item) {
        if (box(line) && carries(line)) in_item = 1
        next
      }
      if (box(line) || heading(line) || bare(line)) { in_item = 0; next }
      if (line ~ /^[[:space:]]*- Worker:[[:space:]]*/) { sub(/^[[:space:]]*- Worker:[[:space:]]*/, "", line); worker = line }
      else if (line ~ /^[[:space:]]*- Review:[[:space:]]*/) { sub(/^[[:space:]]*- Review:[[:space:]]*/, "", line); review = line }
      else if (line ~ /^[[:space:]]*- Fallback:[[:space:]]*/) { sub(/^[[:space:]]*- Fallback:[[:space:]]*/, "", line); fallback = line }
    }
    END { printf "worker %s\nreview %s\nfallback %s\n", worker, review, fallback }
  ' "$1"
}

rewrite_item() {
  awk -v id="$ITEM" \
    -v do_worker="$DO_WORKER" -v worker_line="$WORKER_LINE" \
    -v do_review="$DO_REVIEW" -v review_line="$REVIEW_LINE" \
    -v do_fallback="$DO_FALLBACK" -v fallback_line="$FALLBACK_LINE" '
    function carries(s) { return s ~ ("<!--[[:space:]]*id:[[:space:]]*" id "[[:space:]]*-->") }
    function box(s) { return s ~ /^- \[[ xX-]\]/ }
    function heading(s) { return s ~ /^## / }
    function bare(s) { return s !~ /^[[:space:]]/ && s != "" }
    function role_of(s) {
      if (s ~ /^[[:space:]]*- Worker:/) return "worker"
      if (s ~ /^[[:space:]]*- Review:/) return "review"
      if (s ~ /^[[:space:]]*- Fallback:/) return "fallback"
      return ""
    }
    { n++; raw[n] = $0; text[n] = $0; sub(/\r$/, "", text[n]) }
    END {
      start = 0
      for (i = 1; i <= n; i++) if (box(text[i]) && carries(text[i])) { start = i; break }
      if (start == 0) exit 2
      end = n
      for (i = start + 1; i <= n; i++) if (box(text[i]) || heading(text[i]) || bare(text[i])) { end = i - 1; break }
      has_w = 0; has_r = 0; has_f = 0
      for (i = start + 1; i <= end; i++) {
        role = role_of(text[i])
        if (role == "worker") has_w = 1
        if (role == "review") has_r = 1
        if (role == "fallback") has_f = 1
      }
      for (i = 1; i <= n; i++) {
        if (i == start) {
          print raw[i]
          if (do_worker && !has_w && worker_line != "") print worker_line
          if (do_review && !has_r && review_line != "") print review_line
          if (do_fallback && !has_f && fallback_line != "") print fallback_line
          continue
        }
        if (i > start && i <= end) {
          role = role_of(text[i])
          if (role == "worker" && do_worker) { if (worker_line != "") print worker_line; continue }
          if (role == "review" && do_review) { if (review_line != "") print review_line; continue }
          if (role == "fallback" && do_fallback) { if (fallback_line != "") print fallback_line; continue }
        }
        print raw[i]
      }
    }
  ' "$1"
}

set_item() {
  local canon tmp
  item_file
  case "$ITEM" in
    "" | *[!a-z0-9]*) die 1 "the id is letters and digits" ;;
  esac
  DO_WORKER=0; WORKER_LINE=""
  DO_REVIEW=0; REVIEW_LINE=""
  DO_FALLBACK=0; FALLBACK_LINE=""
  if [ "$WORKER_SET" = yes ]; then
    DO_WORKER=1
    if [ -n "$WORKER_VALUE" ]; then
      canon="$(canon_seat "$WORKER_VALUE")" || die 2 "worker is a host, with an optional model and effort" "for example: cursor model grok effort xhigh"
      WORKER_LINE="  - Worker: $canon"
    fi
  fi
  if [ "$REVIEW_SET" = yes ]; then
    DO_REVIEW=1
    if [ -n "$REVIEW_VALUE" ]; then
      canon="$(canon_review "$REVIEW_VALUE")" || die 2 "review is none, or a host with an optional model and effort"
      REVIEW_LINE="  - Review: $canon"
    fi
  fi
  if [ "$FALLBACK_SET" = yes ]; then
    DO_FALLBACK=1
    if [ -n "$FALLBACK_VALUE" ]; then
      canon="$(canon_fallback "$FALLBACK_VALUE")" || die 2 "fallback is one or more hosts, separated by ';'" "for example: cursor model a; claude"
      FALLBACK_LINE="  - Fallback: $canon"
    fi
  fi
  ns_lock "$NS" || die 1 "the lock is busy" "wait, then run ns workers again"
  trap 'ns_unlock "$NS"' EXIT
  [ -f "$ITEM_FILE" ] && [ ! -L "$ITEM_FILE" ] || die 2 "no item $ITEM"
  tmp="$ITEM_FILE.tmp.$$"
  if ! rewrite_item "$ITEM_FILE" >"$tmp"; then
    rm -f "$tmp"
    die 2 "no item $ITEM"
  fi
  mv -f "$tmp" "$ITEM_FILE" || { rm -f "$tmp"; die 1 "could not write the item"; }
  printf 'ok item %s\n' "$ITEM"
  print_item_lines "$ITEM_FILE"
}

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}"
ROLE=""
HOST_SET=no; HOST_VALUE=""
MODEL_SET=no; MODEL_VALUE=""
EFFORT_SET=no; EFFORT_VALUE=""
PLAN=""; RUN=""; ITEM=""
WORKER_SET=no; WORKER_VALUE=""
REVIEW_SET=no; REVIEW_VALUE=""
FALLBACK_SET=no; FALLBACK_VALUE=""

while [ $# -gt 0 ]; do
  case "$1" in
    --project | --role | --host | --model | --effort | --plan | --run | --item | --worker | --review | --fallback)
      [ $# -ge 2 ] || die 1 "$1 needs a value"
      case "$1" in
        --project) PROJECT="$2" ;;
        --role) ROLE="$2" ;;
        --host) HOST_SET=yes; HOST_VALUE="$2" ;;
        --model) MODEL_SET=yes; MODEL_VALUE="$2" ;;
        --effort) EFFORT_SET=yes; EFFORT_VALUE="$2" ;;
        --plan) PLAN="$2" ;;
        --run) RUN="$2" ;;
        --item) ITEM="$2" ;;
        --worker) WORKER_SET=yes; WORKER_VALUE="$2" ;;
        --review) REVIEW_SET=yes; REVIEW_VALUE="$2" ;;
        --fallback) FALLBACK_SET=yes; FALLBACK_VALUE="$2" ;;
      esac
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) die 1 "unknown argument: $1" ;;
  esac
done

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || die 1 "no workspace at $PROJECT"
NS="$WORKSPACE/.nightshift"
if [ ! -d "$NS" ] || [ -L "$NS" ]; then
  die 1 "no .nightshift/ at $WORKSPACE — run Setup first"
fi

if [ -n "$ROLE" ] && [ -n "$ITEM" ]; then
  die 1 "pass a role or an item, not both"
fi
if [ -n "$ROLE" ] && { [ -n "$PLAN" ] || [ -n "$RUN" ] || [ "$WORKER_SET" = yes ] || [ "$REVIEW_SET" = yes ] || [ "$FALLBACK_SET" = yes ]; }; then
  die 1 "a role and an item take different flags"
fi
if [ -z "$ITEM" ] && { [ -n "$PLAN" ] || [ -n "$RUN" ] || [ "$WORKER_SET" = yes ] || [ "$REVIEW_SET" = yes ] || [ "$FALLBACK_SET" = yes ]; }; then
  die 1 "pass --item with --plan or --run"
fi

if [ -n "$ROLE" ]; then
  set_role
elif [ -n "$ITEM" ]; then
  if [ "$WORKER_SET" = yes ] || [ "$REVIEW_SET" = yes ] || [ "$FALLBACK_SET" = yes ]; then
    set_item
  else
    item_file
    case "$ITEM" in
      "" | *[!a-z0-9]*) die 1 "the id is letters and digits" ;;
    esac
    if ! _ns_archive_items one "$ITEM_FILE" "$ITEM" | grep -q .; then
      die 2 "no item $ITEM"
    fi
    print_item_lines "$ITEM_FILE"
  fi
else
  print_roles
fi
