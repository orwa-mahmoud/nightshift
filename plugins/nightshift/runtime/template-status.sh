#!/usr/bin/env bash
# template-status.sh — whether the owner's own templates still match the plugin files they began as.
#
#   template-status.sh stamp <plugin-file>      print the marker line for a copy of that file
#   template-status.sh [--project DIR] [check]  one line per owner template a setting names
#
# A copy of a plugin file opens with the marker `stamp` prints:
#
#   <!-- nightshift-template: <path under the plugin root> <plugin version> <sha256> -->
#
# The digest is of the plugin's file when it was copied, line endings normalised, so `check` can tell
# whether the plugin's file has changed since. The owner's copy is never compared with the plugin's,
# and nothing is ever rewritten: the copy differs on purpose, and what to take from a newer plugin
# file is the owner's call.
#
# check reads the files the resolved settings name — every `*templatePath` and each
# `catalogs.<catalog>.template` — and prints one line each:
#
#   current   <file> (from <path> <version>)
#   behind    <file> (from <path> <version>; the plugin's file has changed since; plugin <version>)
#   gone      <file> (from <path> <version>; the plugin no longer ships it)
#   unmarked  <file> (no marker: not copied from a plugin file, or copied before markers)
#   missing   <file> (named by <setting> but not there)
#
# Catalog entries are the owner's own content, shaped by a template, and are not read.
#
# Exit: 0 reported (any state) · 1 usage or an unresolvable workspace
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PLUGIN_ROOT="$(cd -P "$_here/.." && pwd)"
MARKER_PREFIX='<!-- nightshift-template: '

usage() {
  awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0" >&2
  exit 1
}

# digest <file> — sha256 of the file with CR stripped, so a checkout that converts line endings does
# not read as a change.
digest() { tr -d '\r' <"$1" | ns_punch_digest; }

stamp() {
  local rel="$1" file
  case "$rel" in /* | *..*) printf 'template-status: %s is not a path under the plugin root\n' "$rel" >&2; exit 1 ;; esac
  file="$PLUGIN_ROOT/$rel"
  [ -f "$file" ] || { printf 'template-status: the plugin has no %s\n' "$rel" >&2; exit 1; }
  printf '%s%s %s %s -->\n' "$MARKER_PREFIX" "$rel" "$(ns_plugin_version "$PLUGIN_ROOT")" "$(digest "$file")"
}

# report <file> <setting> — the line for one owner file.
report() {
  local file="$1" setting="$2" shown="${1#"$WORKSPACE"/}" first rel ver sum rest now
  [ -f "$file" ] || { printf 'missing   %s (named by %s but not there)\n' "$shown" "$setting"; return 0; }
  IFS= read -r first <"$file" || first=""
  first="${first%$'\r'}"
  case "$first" in
    "$MARKER_PREFIX"*' -->') ;;
    *) printf 'unmarked  %s (no marker: not copied from a plugin file, or copied before markers)\n' "$shown"; return 0 ;;
  esac
  rest="${first#"$MARKER_PREFIX"}"
  rest="${rest% -->}"
  rel="${rest%% *}"
  rest="${rest#* }"
  ver="${rest%% *}"
  sum="${rest#* }"
  if [ ! -f "$PLUGIN_ROOT/$rel" ]; then
    printf 'gone      %s (from %s %s; the plugin no longer ships it)\n' "$shown" "$rel" "$ver"
  elif [ "$(digest "$PLUGIN_ROOT/$rel")" = "$sum" ]; then
    printf 'current   %s (from %s %s)\n' "$shown" "$rel" "$ver"
  else
    now="$(ns_plugin_version "$PLUGIN_ROOT")"
    printf "behind    %s (from %s %s; the plugin's file has changed since; plugin %s)\n" "$shown" "$rel" "$ver" "$now"
  fi
}

check() {
  local ws="$1" table line key value
  table="$(bash "$_here/shift-policy.sh" resolve --table --project "$ws")" || {
    printf 'template-status: cannot resolve the settings of %s\n' "$ws" >&2
    exit 1
  }
  while IFS= read -r line; do
    key="${line%%=*}"
    value="${line#*=}"
    value="${value% (*}"
    case "$key" in
      *templatePath | *TemplatePath | catalogs.*.template)
        [ -n "$value" ] && report "$ws/$value" "$key"
        ;;
    esac
  done <<TABLE
$table
TABLE
}

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-$PWD}}"
MODE=check
REL=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project) [ $# -ge 2 ] || usage; PROJECT="$2"; shift 2 ;;
    stamp) [ $# -ge 2 ] || usage; MODE=stamp; REL="$2"; shift 2 ;;
    check) shift ;;
    -h | --help) usage ;;
    *) printf 'template-status: unknown argument: %s\n' "$1" >&2; usage ;;
  esac
done
if [ "$MODE" = stamp ]; then
  stamp "$REL"
  exit 0
fi
WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || {
  printf 'template-status: no Nightshift workspace at %s\n' "$PROJECT" >&2
  exit 1
}
check "$WORKSPACE"
