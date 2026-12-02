#!/usr/bin/env bash
# Records of the trees CI tested green, kept as workflow artifacts named after the tree.
# A pull request run tests the pull request merged with main; when main lands that same merge,
# main's tree carries a record and needs no second full run.
#
#   tested-tree.sh name <commit>   print the record name for the commit's tree
#   tested-tree.sh seen <commit>   exit 0 when a live record exists, 1 when none does,
#                                  2 when the lookup itself failed
#
# seen reads GITHUB_REPOSITORY and calls gh, which reads GH_TOKEN.
set -euo pipefail

RECORD_PREFIX=tested-tree-

record_name() {
  local tree
  tree="$(git rev-parse --verify --quiet "$1^{tree}")" || {
    echo "tested-tree: commit $1 is not in this checkout" >&2
    return 2
  }
  printf '%s%s\n' "$RECORD_PREFIX" "$tree"
}

seen() {
  local name count
  name="$(record_name "$1")" || return 2
  : "${GITHUB_REPOSITORY:?tested-tree: GITHUB_REPOSITORY is not set}"
  count="$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=$name&per_page=100" \
    --jq '[.artifacts[] | select(.expired | not)] | length')" || {
    echo "tested-tree: looking up $name in $GITHUB_REPOSITORY failed" >&2
    return 2
  }
  case "$count" in
    '' | *[!0-9]*)
      echo "tested-tree: unexpected artifact count '$count' for $name" >&2
      return 2
      ;;
  esac
  [ "$count" -gt 0 ] || return 1
}

case "${1:-}" in
  name | seen)
    [ "$#" -eq 2 ] || { echo "usage: tested-tree.sh $1 <commit>" >&2; exit 2; }
    if [ "$1" = name ]; then record_name "$2"; else seen "$2"; fi
    ;;
  *)
    echo "usage: tested-tree.sh name|seen <commit>" >&2
    exit 2
    ;;
esac
