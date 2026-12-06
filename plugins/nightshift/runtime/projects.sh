#!/usr/bin/env bash
# projects.sh — the person's Nightshift projects, one absolute path per line.
#
#   projects.sh [--project DIR] [list]
#   projects.sh [--project DIR] add [DIR]
#   projects.sh [--project DIR] remove DIR
#
# The list lives in the per-user folder: $XDG_CONFIG_HOME/nightshift/projects.md, or
# ~/.config/nightshift/projects.md when that is unset. On Windows it is
# %APPDATA%\nightshift\projects.md. Setup and a shift add their project once. A path that is
# no longer a folder is listed as missing and stays until it is removed. A folder under the
# system temporary directory is not added by setup or a shift; add records it.
#
# list prints one path per line, then a tab and the word missing when the folder is gone.
# add prints added or already, and the path. remove prints removed and the path.
# Exit: 0 done · 1 usage · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"
[ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"
# shellcheck source=plugins/nightshift/lib/projects.sh
. "$_here/../lib/projects.sh"

PROJECT=""
CMD=""
FOLDER=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || {
        printf 'projects: --project needs a value\n' >&2
        exit 1
      }
      PROJECT="$2"
      shift 2
      ;;
    list | add | remove)
      [ -z "$CMD" ] || {
        printf 'projects: unknown argument: %s\n' "$1" >&2
        exit 1
      }
      CMD="$1"
      shift
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    -*)
      printf 'projects: unknown argument: %s\n' "$1" >&2
      exit 1
      ;;
    *)
      [ -z "$FOLDER" ] || {
        printf 'projects: unknown argument: %s\n' "$1" >&2
        exit 1
      }
      FOLDER="$1"
      shift
      ;;
  esac
done
[ -n "$CMD" ] || CMD=list

if [ "$CMD" = list ] && [ -n "$FOLDER" ]; then
  printf 'projects: list takes no folder\n' >&2
  exit 1
fi
if [ "$CMD" = add ] && [ -z "$FOLDER" ]; then
  if [ -z "$PROJECT" ]; then
    PROJECT="$(pwd -P)" || {
      printf 'projects: add needs a folder\n' >&2
      exit 1
    }
  fi
  FOLDER="$PROJECT"
fi
if [ "$CMD" = remove ] && [ -z "$FOLDER" ]; then
  printf 'projects: remove needs a folder\n' >&2
  exit 1
fi

case "$CMD" in
  list) ns_projects_list ;;
  add) ns_projects_add "$FOLDER" ;;
  remove) ns_projects_remove "$FOLDER" ;;
esac
exit $?
