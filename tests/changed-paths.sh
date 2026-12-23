#!/usr/bin/env bash
# The paths a pull request changes, one per line, for tests/ci-paths.sh to classify.
#
#   changed-paths.sh <base commit> <head commit>
#
# The app's package file and lock change by their version alone in a release of the app. Then they
# are named app/version, a class of its own: nothing else in them is new, so there is no code to test.
set -euo pipefail
[ "$#" -eq 2 ] || { echo "usage: changed-paths.sh <base commit> <head commit>" >&2; exit 2; }

base="$(git merge-base "$1" "$2")"

# without_version <commit> <path> — the package file without the version of the app itself.
without_version() {
  git show "$1:$2" | jq -S 'del(.version) | if .packages[""]? then del(.packages[""].version) else . end'
}

# Git lists every path, old and new names alike; GitHub's own list stops at 3000.
git -c core.quotePath=false diff --name-only --no-renames "$base" "$2" | while IFS= read -r path; do
  case "$path" in
    app/package.json | app/package-lock.json)
      if before="$(without_version "$base" "$path" 2>/dev/null)" && after="$(without_version "$2" "$path" 2>/dev/null)" &&
        [ "$before" = "$after" ]; then
        path=app/version
      fi
      ;;
  esac
  printf '%s\n' "$path"
done
