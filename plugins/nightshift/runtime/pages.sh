#!/usr/bin/env bash
# pages.sh — rebuild the pages built from the records.
#
#   pages.sh [--project DIR]
#
# A second run writes the same bytes.
#
# Exit: 0 written or nothing to write, 1 usage, 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}"
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'pages: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'pages: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || {
  printf 'pages: invalid .nightshift-link - Nightshift will not guess a workspace\n' >&2
  exit 1
}
if ! root="$(ns_archive_root "$WORKSPACE")"; then
  printf 'pages: archive.root must name a directory inside .nightshift/\n' >&2
  exit 2
fi
NS="$WORKSPACE/.nightshift"
rc=0
ns_history_table "$root" || rc=1
for run in "$NS"/runs/*/; do
  [ -d "$run" ] || continue
  run="${run%/}"
  ( export NIGHTSHIFT_RUN="${run##*/}"
    ns_receipts_write_index "$WORKSPACE" && ns_decision_page "$NS" ) || rc=1
done
ns_decisions_build "$NS" || rc=1
exit "$rc"
