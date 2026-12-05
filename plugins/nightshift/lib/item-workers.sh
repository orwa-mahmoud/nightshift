#!/usr/bin/env bash
# item-workers.sh — Worker, Review and Fallback lines on one item.
#
# A line names a host and, when the owner wrote them, model <name> and effort <level>.
# Review: none means no reviewer. Fallback entries are separated by ';' or the word then.
# The fallback order is the item's Fallback line, then the same line in the contract, then
# workers.helper.fallback. A launch that already tried an entry passes those triples in
# tried, separated by ';'.

_ns_item_workers_awk="${BASH_SOURCE[0]%/*}/item-workers.awk"

# ns_worker_hit_usage_limit <text> — status 0 when the CLI's message is a usage or rate limit.
ns_worker_hit_usage_limit() {
  printf '%s' "$1" | awk '{ s = tolower($0) } s ~ /usage limit/ || s ~ /rate limit/ { f = 1 } END { exit !f }'
}

# _ns_worker_phrase <host> <model> <effort> — how a receipt names one launch.
_ns_worker_phrase() {
  local s="$1"
  [ -z "${2:-}" ] || s="$s, model $2"
  [ -z "${3:-}" ] || s="$s, effort $3"
  printf '%s' "$s"
}

# ns_item_worker_lines <workspace> <id> — the item's own Worker, Review and Fallback
# entries, one role, host, model, effort record per line.
ns_item_worker_lines() {
  local punch
  punch="$(ns_layout_path "$1/.nightshift" punch-list)" || return 0
  [ -f "$punch" ] && [ ! -L "$punch" ] || return 0
  ns_punch_item "$punch" "$2" | awk -f "$_ns_item_workers_awk"
}

# ns_item_fallback_next <workspace> <id> <tried> — the next fallback entry as
# host, model, effort separated by tabs, or nothing when the order is exhausted.
ns_item_fallback_next() {
  local punch item contract rules
  punch="$(ns_layout_path "$1/.nightshift" punch-list)" || return 0
  [ -f "$punch" ] && [ ! -L "$punch" ] || return 0
  item="$(ns_punch_item "$punch" "$2" | awk -f "$_ns_item_workers_awk")"
  contract="$(ns_punch_contract "$punch" | awk -f "$_ns_item_workers_awk")"
  rules="$(ns_policy_pref "$1" workers helper.fallback || true)"
  case "$rules" in
    '' | null | '[]') rules="" ;;
  esac
  printf '%s\n' --item "$item" --contract "$contract" --rules "$rules" |
    awk -v mode=next -v tried="${3:-}" -f "$_ns_item_workers_awk"
}

# ns_item_fallback_note <workspace> <id> <from-host> <from-model> <from-effort>
#   <to-host> <to-model> <to-effort> — one receipt sentence naming both launches.
# A receipt that already exists keeps its modification time.
ns_item_fallback_note() {
  local punch label path note ref
  ns_receipts_enabled "$1" || return 0
  punch="$(ns_layout_path "$1/.nightshift" punch-list)" || return 0
  [ -f "$punch" ] && [ ! -L "$punch" ] || return 0
  label="$(ns_item_rows "$punch" all | awk -F '\t' -v id="$2" '$2 == id { print $1; exit }')"
  [ -n "$label" ] || return 0
  note="$(_ns_worker_phrase "$3" "$4" "$5") exited on a usage limit; $(_ns_worker_phrase "$6" "$7" "$8") took over."
  path="$(ns_receipt_path "$1" "$label" "$2")"
  [ ! -L "$path" ] || return 0
  mkdir -p "${path%/*}" 2>/dev/null || return 0
  if [ -f "$path" ]; then
    ref="$path.mtime.$$"
    touch -r "$path" "$ref" 2>/dev/null || ref=""
    printf '\n%s\n' "$note" >>"$path" || return 0
    if [ -n "$ref" ]; then
      touch -r "$ref" "$path" 2>/dev/null || :
      rm -f "$ref"
    fi
    return 0
  fi
  printf '%s\n' "$note" >"$path"
}
