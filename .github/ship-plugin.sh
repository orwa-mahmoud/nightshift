#!/usr/bin/env bash

# Carries a released core to the plugin's users. The core's release run calls it, once the core is
# published and read back, so the releaser who merged the core's release pull request has released
# what follows from it:
#
#   ship-plugin.sh pin <core version> <commit>   merge the pull request that pins the core, at the
#                                                commit the release made, once its checks pass
#   ship-plugin.sh release <core version>        merge the plugin's release pull request, once it
#                                                holds that core, only release files changed, and
#                                                its checks pass
#
# A step already done is said and skipped, so a run that stopped part way is run again as it is. A
# step that cannot be done leaves its pull request open, and says why.
#
# GH_TOKEN reads the pull requests and their checks; APP_TOKEN, the release app's, merges them.

# shellcheck source=.github/release-merge-gate.sh
. "$(dirname "${BASH_SOURCE[0]}")/release-merge-gate.sh"

REQUIRED_CHECK='all-checks'
AUTHORIZATION='Release merge authorization'
PLUGIN_BRANCH='release-please--branches--main--components--plugin'
WAIT_SECONDS="${SHIP_WAIT_SECONDS:-15}"
# The checks take about six minutes with nothing cached; the authorization follows within one.
WAIT_TRIES="${SHIP_WAIT_TRIES:-160}"

stop() {
  printf '::error::%s\n' "$1" >&2
  return 1
}

# wait_until <what> <command…> — run the command until it prints an answer, and print it. The
# command fails when there is no use in waiting longer.
wait_until() {
  local what="$1" tries=0 answer
  shift
  while [ "$tries" -lt "$WAIT_TRIES" ]; do
    answer=$("$@") || return 1
    if [ -n "$answer" ]; then
      printf '%s\n' "$answer"
      return 0
    fi
    tries=$((tries + 1))
    sleep "$WAIT_SECONDS"
  done
  stop "$what did not come in $((WAIT_TRIES * WAIT_SECONDS)) seconds"
}

# pull_of <branch> — the newest pull request from a branch of this repository: its number, state
# (OPEN, MERGED or CLOSED), head commit and author, tab-separated; empty when there is none.
pull_of() {
  gh api "repos/$GITHUB_REPOSITORY/pulls?state=all&base=main&head=$GITHUB_REPOSITORY_OWNER:$1&sort=created&direction=desc&per_page=1" |
    jq -r '.[0] // empty | [.number, (if .merged_at then "MERGED" elif .state == "open" then "OPEN" else "CLOSED" end),
      .head.sha, .user.login] | @tsv'
}

# checked <commit> — `success` once the required check passed; empty while it has not ended.
checked() {
  local conclusion
  conclusion=$(gh api "repos/$GITHUB_REPOSITORY/commits/$1/check-runs?check_name=$REQUIRED_CHECK&filter=latest" |
    jq -r '.check_runs[0] // empty | select(.status == "completed") | .conclusion')
  case "$conclusion" in
    success | '') printf '%s' "$conclusion" ;;
    *) stop "$REQUIRED_CHECK of $1 ended in $conclusion; its pull request stays open" ;;
  esac
}

# authorized <commit> — the gate's state for the commit; empty until it reports.
authorized() {
  gh api "repos/$GITHUB_REPOSITORY/commits/$1/status" |
    jq -r --arg context "$AUTHORIZATION" '[.statuses[] | select(.context == $context) | .state][0] // empty'
}

# merge <number> <commit> <title> — squash the pull request, at that commit and no later one.
merge() {
  local tries=0 said token="$APP_TOKEN"
  # GitHub takes a moment to see a new status when it decides whether a pull request can merge.
  while ! said=$(GH_TOKEN="$token" gh api --method PUT "repos/$GITHUB_REPOSITORY/pulls/$1/merge" \
    -f sha="$2" -f merge_method=squash -f commit_title="$3 (#$1)" -f commit_message= 2>&1); do
    tries=$((tries + 1))
    [ "$tries" -lt 6 ] || {
      stop "pull request #$1 could not be merged at $2: $said"
      return 1
    }
    sleep "$WAIT_SECONDS"
  done
  printf 'merged #%s: %s\n' "$1" "$3"
}

title_of() {
  gh api "repos/$GITHUB_REPOSITORY/pulls/$1" | jq -er .title
}

ship_pin() {
  local version="$1" commit="$2" pull number state head author title
  pull=$(pull_of "release/pin-core-$version")
  [ -n "$pull" ] || { stop "no pull request pins core $version"; return 1; }
  IFS=$'\t' read -r number state head author <<<"$pull"
  case "$state" in
    MERGED)
      printf 'core %s is pinned already, by #%s\n' "$version" "$number"
      return 0
      ;;
    CLOSED)
      stop "#$number, which pins core $version, was closed without merging; the plugin keeps the core it has"
      return 1
      ;;
  esac
  if [ "$head" != "$commit" ] || [ "$author" != "$RELEASE_APP_LOGIN" ]; then
    stop "#$number is at $head by $author, not at $commit as this release made it; merge it by hand once it is read"
    return 1
  fi
  wait_until "$REQUIRED_CHECK of #$number" checked "$head" >/dev/null || return 1
  wait_until "$AUTHORIZATION of #$number" authorized "$head" >/dev/null || return 1
  title=$(title_of "$number") || return 1
  merge "$number" "$head" "$title"
}

# only_release_files <base> <head> <core version> — the head changes nothing but the plugin's
# changelog, the recorded versions and the version of each host manifest, and its changelog holds
# the core.
only_release_files() {
  local base="$1" head="$2" file changed
  changed=$(git diff --name-only --no-renames "$base...$head") || return 1
  base=$(git merge-base "$base" "$head") || return 1
  while IFS= read -r file; do
    case "$file" in
      CHANGELOG.md) ;;
      .release-please-manifest.json)
        [ "$(git show "$base:$file" | jq -S 'del(.["."])')" = "$(git show "$head:$file" | jq -S 'del(.["."])')" ] || {
          stop "$file changes more than the plugin's version"
          return 1
        }
        ;;
      plugins/nightshift/.*-plugin/plugin.json)
        [ "$(git show "$base:$file" | jq -S 'del(.version)')" = "$(git show "$head:$file" | jq -S 'del(.version)')" ] || {
          stop "$file changes more than its version"
          return 1
        }
        ;;
      *)
        stop "${file:-nothing} is no release file of the plugin"
        return 1
        ;;
    esac
  done <<<"$changed"
  git diff "$base" "$head" -- CHANGELOG.md | grep -qF "+* run core $3 " || {
    stop "the plugin's changelog does not name core $3"
    return 1
  }
}

ship_release() {
  local version="$1" pull number state head author title token
  pull=$(pull_of "$PLUGIN_BRANCH")
  [ -n "$pull" ] || { stop "the plugin has no release pull request"; return 1; }
  IFS=$'\t' read -r number state head author <<<"$pull"
  git fetch --quiet origin main "$head" || return 1
  if [ "$state" = MERGED ]; then
    if git show origin/main:CHANGELOG.md | grep -qF "* run core $version "; then
      printf 'the plugin is released with core %s already, by #%s\n' "$version" "$number"
      return 0
    fi
    stop "the plugin has no open release pull request for core $version"
    return 1
  fi
  if [ "$state" != OPEN ] || [ "$author" != "$RELEASE_APP_LOGIN" ]; then
    stop "#$number is $state and by $author; a releaser releases the plugin by hand"
    return 1
  fi
  only_release_files origin/main "$head" "$version" || return 1
  wait_until "$REQUIRED_CHECK of #$number" checked "$head" >/dev/null || return 1
  # The gate reports that a releaser is needed; the one who released the core is that releaser.
  wait_until "$AUTHORIZATION of #$number" authorized "$head" >/dev/null || return 1
  title=$(title_of "$number") || return 1
  token=$(installation_token '{"statuses":"write"}') || return 1
  GH_TOKEN="$token" gh api --method POST "repos/$GITHUB_REPOSITORY/statuses/$head" \
    -f context="$AUTHORIZATION" -f state=success -f description="Released with core $version" \
    -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null || return 1
  merge "$number" "$head" "$title"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -euo pipefail
  case "${1:-} $#" in
    'pin 3') ship_pin "$2" "$3" ;;
    'release 2') ship_release "$2" ;;
    *)
      printf 'usage: %s pin <core version> <commit> | release <core version>\n' "$0" >&2
      exit 2
      ;;
  esac
fi
