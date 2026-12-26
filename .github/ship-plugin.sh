#!/usr/bin/env bash

# Carries a release to the plugin's users. The release run calls it once what a releaser merged is
# published and read back, so that one merge has released what follows from it:
#
#   ship-plugin.sh hold                            while a release of the core or the app waits to be
#                                                  merged, close the plugin's own release pull
#                                                  request, list the plugin's waiting changes in a
#                                                  comment on the one that waits, and print `held`;
#                                                  print `free` otherwise
#   ship-plugin.sh screens <app version> <commit>  merge the pull request that names the screens, at
#                                                  the commit the release made, once its checks pass
#   ship-plugin.sh pin <core version> <commit>     the same for the pull request that pins the core
#   ship-plugin.sh release <core version>          merge the plugin's release pull request, once it
#                                                  holds that core, only release files changed, and
#                                                  its checks pass
#   ship-plugin.sh release screens <app version>   the same after an app release without a core: the
#                                                  release holds no core, and a plugin with nothing
#                                                  waiting has none to merge
#
# A step already done is said and skipped, so a run that stopped part way is run again as it is. A
# step that cannot be done leaves its pull request open, and says why.
#
# GH_TOKEN reads the pull requests and their checks; APP_TOKEN, the release app's, merges them.

# shellcheck source=.github/release-merge-gate.sh
. "$(dirname "${BASH_SOURCE[0]}")/release-merge-gate.sh"

# The checks main requires; .github/workflows/skill-scanners.yml reports the last two.
REQUIRED_CHECKS=('all-checks' 'Cisco skill-scanner' 'NVIDIA SkillSpector')
# The core and the app are released from one pull request, the plugin from its own.
RELEASE_BRANCH='release-please--branches--main'
PLUGIN_BRANCH="$RELEASE_BRANCH--components--plugin"
PLUGIN_CONFIG='release-please-plugin-config.json'
VERSIONS='.release-please-manifest.json'
# Opens the comment that lists the plugin's changes, so the next run finds it.
CHANGES_MARK='<!-- plugin-changes -->'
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

# checked <commit> — `success` once every required check passed; empty while one has not ended.
checked() {
  local check name conclusion waits=""
  for check in "${REQUIRED_CHECKS[@]}"; do
    name=$(jq -rn --arg name "$check" '$name | @uri') || return 1
    conclusion=$(gh api "repos/$GITHUB_REPOSITORY/commits/$1/check-runs?check_name=$name&filter=latest" |
      jq -r '.check_runs[0] // empty | select(.status == "completed") | .conclusion') || return 1
    case "$conclusion" in
      success) ;;
      '') waits=yes ;;
      *)
        stop "$check of $1 ended in $conclusion; its pull request stays open"
        return 1
        ;;
    esac
  done
  [ -n "$waits" ] || printf success
}

# authorized <commit> — the gate's state for the commit; empty until it reports.
authorized() {
  gh api "repos/$GITHUB_REPOSITORY/commits/$1/status" |
    jq -r --arg context "$AUTHORIZATION" '[.statuses[] | select(.context == $context) | .state][0] // empty'
}

# merge <number> <commit> <title> — squash the pull request, at that commit and no later one.
merge() {
  local tries=0 said
  # GitHub takes a moment to see a new status when it decides whether a pull request can merge.
  while ! said=$(GH_TOKEN=$APP_TOKEN gh api --method PUT "repos/$GITHUB_REPOSITORY/pulls/$1/merge" \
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

# plugin_changes — the changes on main that the plugin's next release carries, one list line each,
# newest first; empty when none wait. They are the commits since its last release that Release
# Please puts in a changelog, and that touch a file outside the folders the plugin's config excludes.
plugin_changes() {
  local tag folder excluded
  local paths=(.)
  tag="v$(jq -er '.["."]' "$VERSIONS")" || return 1
  excluded=$(jq -r '.packages["."]["exclude-paths"][]' "$PLUGIN_CONFIG") || return 1
  while IFS= read -r folder; do
    [ -z "$folder" ] || paths+=(":(exclude)$folder")
  done <<<"$excluded"
  # The run may have tagged that release after it checked out the repository.
  git fetch --quiet origin "refs/tags/$tag:refs/tags/$tag" || return 1
  git log --no-merges --full-history --format='%x1e%h%x1f%s%x1f%b' "$tag..HEAD" -- "${paths[@]}" |
    jq -Rrs '
      split("\u001e")[1:][] | split("\u001f") | {commit: .[0], subject: .[1], body: .[2]} |
      select(
        (.subject | test("^(feat|fix|perf|deps|revert)(\\([^)]*\\))?: ")) or
        (.subject | test("^[a-z]+(\\([^)]*\\))?!: ")) or
        ((.subject | test("^[a-z]+(\\([^)]*\\))?: ")) and (.body | test("(^|\n)BREAKING[ -]CHANGE: ")))
      ) | "* \(.subject) (\(.commit))"'
}

# changes_comment <number> — the release app's comment on the pull request that lists the plugin's
# changes, as JSON with its id and body; empty when there is none.
changes_comment() {
  gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$1/comments?per_page=100" |
    jq -cs --arg app "$RELEASE_APP_LOGIN" --arg mark "$CHANGES_MARK" '
      [.[][] | select(.user.login == $app and (.body | startswith($mark))) | {id, body}][0] // empty'
}

# show_plugin_changes <number> — keep one comment on the pull request that lists the plugin's
# waiting changes: written once, brought up to date after that, and removed when none wait. It is a
# comment because Release Please writes the pull request's own text again on every run.
show_plugin_changes() {
  local issues="repos/$GITHUB_REPOSITORY/issues" changes comment id="" body
  changes=$(plugin_changes) || return 1
  comment=$(changes_comment "$1") || return 1
  [ -z "$comment" ] || id=$(jq -r .id <<<"$comment")
  if [ -z "$changes" ]; then
    [ -z "$id" ] || GH_TOKEN=$APP_TOKEN gh api --method DELETE "$issues/comments/$id" >/dev/null
    return
  fi
  body="$CHANGES_MARK
### The plugin's changes

Merging this pull request also releases the plugin, with these changes:

$changes"
  if [ -z "$id" ]; then
    GH_TOKEN=$APP_TOKEN gh api --method POST "$issues/$1/comments" -f body="$body" >/dev/null
  elif [ "$(jq -r .body <<<"$comment")" != "$body" ]; then
    GH_TOKEN=$APP_TOKEN gh api --method PATCH "$issues/comments/$id" -f body="$body" >/dev/null
  fi
}

# hold — the plugin has no release pull request of its own while a release of the core or the app
# waits to be merged: what the plugin holds goes out with that release. Closes the open one,
# lists the plugin's changes on the release that waits, and prints `held`; prints `free` when no
# such release waits.
hold() {
  local pull number state head author waits
  pull=$(pull_of "$RELEASE_BRANCH") || return 1
  IFS=$'\t' read -r number state head author <<<"$pull"
  if [ "${state:-}" != OPEN ] || [ "$author" != "$RELEASE_APP_LOGIN" ]; then
    echo free
    return 0
  fi
  waits="$number"
  pull=$(pull_of "$PLUGIN_BRANCH") || return 1
  IFS=$'\t' read -r number state head author <<<"$pull"
  if [ "${state:-}" = OPEN ] && [ "$author" = "$RELEASE_APP_LOGIN" ]; then
    GH_TOKEN=$APP_TOKEN gh api --method POST "repos/$GITHUB_REPOSITORY/issues/$number/comments" \
      -f body="The plugin is released with #$waits: once that is merged, the release run opens the plugin's release again and merges it." >/dev/null || return 1
    GH_TOKEN=$APP_TOKEN gh api --method PATCH "repos/$GITHUB_REPOSITORY/pulls/$number" -f state=closed >/dev/null || return 1
    printf 'closed #%s: the plugin is released with #%s\n' "$number" "$waits" >&2
  fi
  show_plugin_changes "$waits" || return 1
  echo held
}

# ship_proposed <branch> <commit> <what> <does> <already> — merge the pull request the release
# opened from the branch, which <does> <what>, at the commit the release made, once its checks pass.
ship_proposed() {
  local branch="$1" commit="$2" what="$3" does="$4" already="$5" pull number state head author title
  pull=$(pull_of "$branch")
  [ -n "$pull" ] || { stop "no pull request $does $what"; return 1; }
  IFS=$'\t' read -r number state head author <<<"$pull"
  case "$state" in
    MERGED)
      printf '%s already, by #%s\n' "$already" "$number"
      return 0
      ;;
    CLOSED)
      stop "#$number, which $does $what, was closed without merging; the plugin keeps what it has"
      return 1
      ;;
  esac
  if [ "$head" != "$commit" ] || [ "$author" != "$RELEASE_APP_LOGIN" ]; then
    stop "#$number is at $head by $author, not at $commit as this release made it; merge it by hand once it is read"
    return 1
  fi
  wait_until "a pass of every required check of #$number" checked "$head" >/dev/null || return 1
  wait_until "$AUTHORIZATION of #$number" authorized "$head" >/dev/null || return 1
  title=$(title_of "$number") || return 1
  merge "$number" "$head" "$title"
}

# only_release_files <base> <head> [<core version>] — the head changes nothing but the plugin's
# changelog, the recorded versions and the version of each host manifest, and its changelog holds
# the core, when one is given.
only_release_files() {
  local base="$1" head="$2" file changed
  changed=$(git diff --name-only --no-renames "$base...$head") || return 1
  base=$(git merge-base "$base" "$head") || return 1
  while IFS= read -r file; do
    case "$file" in
      CHANGELOG.md) ;;
      "$VERSIONS")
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
  # grep reads to the end: one that stops at the line it finds breaks the pipe, which fails the check.
  [ -z "${3:-}" ] || git diff "$base" "$head" -- CHANGELOG.md | grep -F "+* run core $3 " >/dev/null || {
    stop "the plugin's changelog does not name core $3"
    return 1
  }
}

# ship_release core|screens <version> — merge the plugin's release pull request for what was just
# released. With a core it holds that core; with screens alone it holds none, and a plugin with
# nothing waiting has no release to merge.
ship_release() {
  local with="$1 $2" version="" pull number state head author title token
  [ "$1" != core ] || version="$2"
  pull=$(pull_of "$PLUGIN_BRANCH")
  IFS=$'\t' read -r number state head author <<<"$pull"
  if [ -z "$version" ] && [ "${state:-}" != OPEN ]; then
    printf 'the plugin has no release waiting; %s go out with its next one\n' "$with"
    return 0
  fi
  [ -n "$pull" ] || { stop "the plugin has no release pull request"; return 1; }
  git fetch --quiet origin main "$head" || return 1
  if [ "$state" = MERGED ]; then
    if git show origin/main:CHANGELOG.md | grep -F "* run core $version " >/dev/null; then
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
  wait_until "a pass of every required check of #$number" checked "$head" >/dev/null || return 1
  # The gate reports that a releaser is needed; the one who merged this release is that releaser.
  wait_until "$AUTHORIZATION of #$number" authorized "$head" >/dev/null || return 1
  title=$(title_of "$number") || return 1
  token=$(installation_token '{"statuses":"write"}') || return 1
  GH_TOKEN="$token" gh api --method POST "repos/$GITHUB_REPOSITORY/statuses/$head" \
    -f context="$AUTHORIZATION" -f state=success -f description="Released with $with" \
    -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null || return 1
  merge "$number" "$head" "$title"
}

usage() {
  printf 'usage: %s hold | screens <app version> <commit> | pin <core version> <commit> | release <core version> | release screens <app version>\n' "$0" >&2
  exit 2
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -euo pipefail
  case "${1:-} $#" in
    'hold 1') hold ;;
    'screens 3') ship_proposed "release/screens-$2" "$3" "screens $2" names "screens $2 are named" ;;
    'pin 3') ship_proposed "release/pin-core-$2" "$3" "core $2" pins "core $2 is pinned" ;;
    'release 2') ship_release core "$2" ;;
    'release 3')
      [ "$2" = screens ] || usage
      ship_release screens "$3"
      ;;
    *) usage ;;
  esac
fi
