#!/usr/bin/env bash
# work-mode.sh — the work mode Setup offers for a project folder. Writes nothing.
#
#   work-mode.sh --project DIR
#
# Prints `repository` when DIR is a Git repository or holds one in an immediate non-hidden child,
# otherwise `artifact`. A disposable scratch path gets no mode.
#
# Exit: 0 printed · 1 usage, or DIR cannot be read · 2 DIR is a disposable scratch path
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'work-mode: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'work-mode: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done
[ -n "$PROJECT" ] || { printf 'work-mode: --project is required\n' >&2; exit 1; }

MODE="$(ns_propose_work_mode "$PROJECT")"
case "$?" in
  0) printf '%s\n' "$MODE" ;;
  2)
    printf 'work-mode: %s is a disposable scratch path - create nothing there\n' "$PROJECT" >&2
    exit 2
    ;;
  *)
    printf 'work-mode: cannot read %s\n' "$PROJECT" >&2
    exit 1
    ;;
esac
