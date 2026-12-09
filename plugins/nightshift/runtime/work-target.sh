#!/usr/bin/env bash
# work-target.sh — records the folder a project's shifts work in, and its work mode.
#
#   work-target.sh --project DIR --path TARGET [--mode repository|artifact]
#
# Writes TARGET's absolute canonical path to the project's work-target record and the mode
# (default repository) to its work-mode record, then prints `work-target <path> mode <mode>`. In
# repository mode TARGET is the top of the Git repository that holds it; in artifact mode it is
# TARGET itself, which must be a folder.
#
# Exit: 0 recorded · 1 usage, or TARGET is not a repository (or, in artifact mode, not a folder),
#       or the records could not be written · 2 TARGET is a disposable scratch path
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT=""
TARGET=""
MODE=repository
while [ $# -gt 0 ]; do
  case "$1" in
    --project | --path | --mode)
      [ $# -ge 2 ] || { printf 'work-target: %s needs a value\n' "$1" >&2; exit 1; }
      case "$1" in
        --project) PROJECT="$2" ;;
        --path) TARGET="$2" ;;
        --mode) MODE="$2" ;;
      esac
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'work-target: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done
[ -n "$PROJECT" ] || { printf 'work-target: --project is required\n' >&2; exit 1; }
[ -n "$TARGET" ] || { printf 'work-target: --path is required\n' >&2; exit 1; }
case "$MODE" in
  repository | artifact) ;;
  *) printf 'work-target: --mode is repository or artifact, not %s\n' "$MODE" >&2; exit 1 ;;
esac

ns_record_work_target "$PROJECT" "$TARGET" "$MODE"
case "$?" in
  0) ;;
  3)
    printf 'work-target: %s is a disposable scratch path - record a persistent folder\n' "$TARGET" >&2
    exit 2
    ;;
  *)
    if [ "$MODE" = artifact ]; then
      printf 'work-target: could not record %s as an artifact work target - it must be an existing folder\n' "$TARGET" >&2
    else
      printf 'work-target: could not record %s as a repository work target - it must be inside a Git repository\n' "$TARGET" >&2
    fi
    exit 1
    ;;
esac

declare RECORD
ns_layout_set RECORD "$PROJECT/.nightshift" work-target
printf 'work-target %s mode %s\n' "$(cat "$RECORD")" "$MODE"
