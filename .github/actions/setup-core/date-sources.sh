#!/usr/bin/env bash
# Date the checkout's files so Cargo keeps what the restored cache holds of the workspace's own
# crates. Cargo compiles a crate again when a file of it is newer than its last build, and a
# checkout makes every file new.
#
#   date-sources.sh <the key of the restored cache>
#
# The key ends in the commit the cache was built from. Every file that commit holds as it is now
# gets an old date; the ones Git says differ keep the date of the checkout, newer than the cache.
set -euo pipefail

built="${1##*-}"
case "$built" in
  *[!0-9a-f]* | "")
    echo "date-sources: '$1' does not end in a commit" >&2
    exit 1
    ;;
esac
# Without the commit nothing can be compared, so every crate is compiled, as after any checkout.
if ! git fetch --quiet --no-tags --depth 1 origin "$built"; then
  echo "date-sources: $built could not be fetched; the workspace's crates are compiled again"
  exit 0
fi
git ls-files -z | xargs -0 touch -h -t 200001010000
git diff --name-only --no-renames --diff-filter=d -z "$built" HEAD >"${RUNNER_TEMP:-/tmp}/changed-since-cache"
if [ -s "${RUNNER_TEMP:-/tmp}/changed-since-cache" ]; then
  xargs -0 touch -h <"${RUNNER_TEMP:-/tmp}/changed-since-cache"
fi
echo "$(tr '\0' '\n' <"${RUNNER_TEMP:-/tmp}/changed-since-cache" | wc -l | tr -d ' ') files changed since $built"
