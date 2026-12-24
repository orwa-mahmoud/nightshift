#!/usr/bin/env bash

# Merge authorization for main. A pull request merges once its author, or a reviewer who approved
# its latest commit, holds the role the change needs:
#
#   maintainer        every change but the two below           .github/MAINTAINERS
#   releaser          the Release Please pull request, and     .github/RELEASERS
#                     the files that decide a version
#   repository owner  workflows, this gate, the two rosters    the repository owner's login
#
# Each role includes the ones above it. The Release Please branch never counts its author: the
# release app opens it, and a releaser's approval is what releases. The plugin's release that carries
# a core just released is the core's release too, and .github/ship-plugin.sh merges it.

# The release app's own login: the pull requests it opens after a release, naming the published
# core or screens in the plugin, merge as a maintainer's do.
RELEASE_APP_LOGIN='nightshift-release-gate[bot]'

# The commit status main requires.
AUTHORIZATION='Release merge authorization'

# Role ranks, lowest first, shared by the jq program and the status text.
MERGE_ROLES='["contributor", "maintainer", "releaser", "owner"]'

# roster <path> — the GitHub logins a roster file lists, lowercased, as a JSON array. Blank lines
# and `#` comments are skipped and a leading `@` is optional. A missing file or a line that is not a
# GitHub login fails with the file and the line named.
roster() {
  if [ ! -f "$1" ]; then
    printf '::error::Roster %s is missing.\n' "$1" >&2
    return 1
  fi
  jq -Rnc --arg file "$1" '
    [inputs | sub("#.*"; "") | gsub("^\\s+|\\s+$"; "") | select(length > 0) | ltrimstr("@") |
      if test("^[A-Za-z0-9][A-Za-z0-9-]{0,38}$") then ascii_downcase
      else error("\($file): \(.) is not a GitHub login") end]' "$1"
}

# merge_authorization <pull-json> <files-json-path> <reviews-json-path> <owner> <maintainers-json>
#   <releasers-json> — the commit status state and description, tab-separated. Neither document
# travels as a jq argument: one argument is capped at 128 KiB, which a large pull request's file
# list passes.
merge_authorization() {
  jq -r --slurpfile files "$2" --slurpfile reviews "$3" \
    --arg owner "$4" --argjson maintainers "$5" --argjson releasers "$6" --argjson roles "$MERGE_ROLES" \
    --arg app "$RELEASE_APP_LOGIN" '
    . as $pull | $files[0] as $files | $reviews[0] as $reviews |
    ($owner | ascii_downcase) as $owner |
    def access_file:
      . == ".github/MAINTAINERS" or . == ".github/RELEASERS" or . == ".github/CODEOWNERS" or
      . == ".github/release-merge-gate.sh" or . == ".github/ship-plugin.sh" or
      startswith(".github/workflows/") or startswith(".github/actions/");
    # What decides the version people are offered, and the marketplaces that offer it.
    def version_file:
      . == ".release-please-manifest.json" or . == "release-please-config.json" or
      . == "release-please-plugin-config.json" or . == "core/version.txt" or
      test("^plugins/nightshift/\\.[a-z]+-plugin/plugin\\.json$") or
      . == ".claude-plugin/marketplace.json" or . == ".cursor-plugin/marketplace.json" or
      . == ".agents/plugins/marketplace.json";
    def touches(f): any($files[]; any(.filename, .previous_filename; strings | f));
    def rank:
      ascii_downcase as $login |
      if $login == $owner then 3
      elif any($releasers[]; . == $login) then 2
      elif any($maintainers[]; . == $login) or $login == ($app | ascii_downcase) then 1
      else 0 end;

    # GitHub lists at most 3,000 of a pull request'"'"'s files; one it cannot list in full may touch
    # the access files, so it needs what they need.
    (($files | length) != $pull.changed_files) as $unlisted |
    # One branch releases every component together, or one branch per component.
    ("release-please--branches--" + $pull.base.ref) as $release_ref |
    ($pull.head.ref == $release_ref or ($pull.head.ref | startswith($release_ref + "--components--"))) as $release_branch |
    (if $unlisted or touches(access_file) then 3
     elif $release_branch or touches(version_file) then 2
     else 1 end) as $needed |
    # Each reviewer counts once, by their latest decision; a comment decides nothing.
    (reduce ($reviews[] | select(.state == "APPROVED" or .state == "CHANGES_REQUESTED"
        or .state == "DISMISSED")) as $review ({}; .[$review.user.login | ascii_downcase] = $review)
      | [.[] | select(.state == "APPROVED" and .commit_id == $pull.head.sha
          and .user.login != $pull.user.login) | .user.login]) as $approvers |
    ([if $release_branch then empty else {login: $pull.user.login, how: "Opened"} end]
      + [$approvers[] | {login: ., how: "Approved"}]
      | map(select((.login | rank) >= $needed))) as $authorized |
    if ($authorized | length) > 0 then
      $authorized[0] | "success\t\(.how) by \(.login) (\($roles[.login | rank]))"
    else
      "pending\tNeeds approval from " + ({
        "1": "a maintainer",
        "2": "a releaser: a release, or the files that decide a version",
        "3": "the repository owner: workflow or access changes, or more files than GitHub lists"
      }[$needed | tostring])
    end' <<<"$1"
}

base64url() {
  openssl base64 -A | tr '/+' '_-' | tr -d '='
}

# require_gate_app — the release gate app's id, installation and key are all configured.
require_gate_app() {
  local name missing=""
  for name in RELEASE_GATE_APP_ID RELEASE_GATE_INSTALLATION_ID RELEASE_GATE_PRIVATE_KEY; do
    [ -n "${!name:-}" ] || missing="$missing $name"
  done
  [ -z "$missing" ] && return 0
  printf '::error::The job environment is missing:%s. The release gate app cannot issue a token.\n' \
    "$missing" >&2
  return 1
}

# app_jwt — the release gate app's signed JWT. Each segment encodes its JSON exactly, with no
# trailing newline: GitHub refuses a claims segment that carries one.
app_jwt() {
  local now header claims unsigned signature
  now=$(date +%s)
  header=$(printf '%s' '{"alg":"RS256","typ":"JWT"}' | base64url)
  claims=$(jq -cjn --arg iss "$RELEASE_GATE_APP_ID" --argjson now "$now" \
    '{iss:$iss, iat:($now-60), exp:($now+480)}' | base64url)
  unsigned="$header.$claims"
  signature=$(printf '%s' "$unsigned" | openssl dgst -sha256 \
    -sign <(printf '%s\n' "$RELEASE_GATE_PRIVATE_KEY") -binary | base64url)
  printf '%s\n' "$unsigned.$signature"
}

# installation_token <permissions-json> — an app token for this repository with exactly those
# permissions.
installation_token() {
  local gate_token
  gate_token=$(app_jwt)
  # An app JWT is accepted only as a Bearer credential; gh sends GH_TOKEN as "token".
  jq -nc --arg name "${GITHUB_REPOSITORY#*/}" --argjson permissions "$1" \
    '{repositories:[$name],permissions:$permissions}' |
    curl -sS --fail-with-body --max-time 15 -X POST \
      -H "Authorization: Bearer ${gate_token}" \
      -H 'Accept: application/vnd.github+json' \
      --data-binary @- \
      "$GITHUB_API_URL/app/installations/$RELEASE_GATE_INSTALLATION_ID/access_tokens" |
    jq -er .token
}

matching_pulls() {
  # The open pull requests into the base branch, matched on their head commit: a commit that
  # lives only in a fork is listed there, though the commit's own pulls list leaves it out.
  gh api --paginate --slurp "repos/$GITHUB_REPOSITORY/pulls?state=open&base=$GITHUB_REF_NAME&per_page=100" |
    jq -r --arg sha "$1" --arg ref "$GITHUB_REF_NAME" --arg repo "$GITHUB_REPOSITORY" '
      .[][] | select(.state == "open" and .head.sha == $sha
        and .base.ref == $ref and .base.repo.full_name == $repo) | .number'
}

pull_snapshot() {
  jq -c '[.state, .head.sha, .head.ref, .base.sha, .base.ref, .base.repo.full_name]'
}

# already_reported <commit> — the commit carries a verdict.
already_reported() {
  gh api "repos/$GITHUB_REPOSITORY/commits/$1/status" |
    jq -e --arg context "$AUTHORIZATION" 'any(.statuses[]; .context == $context)' >/dev/null
}

# report_merge_authorization — posts the authorization status on the commit the triggering run
# checked. The rosters are read from main, never from the pull request. The end of CI changes no
# verdict, so it reports only where there is none: a release authorizes its own pull request then
# (.github/ship-plugin.sh), and a second report would take that back.
report_merge_authorization() {
  set -euo pipefail
  local head numbers number repo pull files reviews verdict current token state description
  local maintainers releasers result=""
  require_gate_app
  head=$(jq -er '.workflow_run.head_sha' "$GITHUB_EVENT_PATH")
  if jq -e '.action == "completed" and .workflow_run.event == "pull_request"' "$GITHUB_EVENT_PATH" >/dev/null &&
    already_reported "$head"; then
    return 0
  fi
  maintainers=$(roster .github/MAINTAINERS)
  releasers=$(roster .github/RELEASERS)
  files=$(mktemp)
  reviews=$(mktemp)
  trap 'rm -f "$files" "$reviews"' RETURN
  numbers=$(matching_pulls "$head")
  [ -n "$numbers" ] || return 0
  repo="repos/$GITHUB_REPOSITORY"
  while IFS= read -r number; do
    pull=$(gh api "$repo/pulls/$number")
    if ! jq -e --arg sha "$head" --arg ref "$GITHUB_REF_NAME" --arg repo "$GITHUB_REPOSITORY" \
      '.state == "open" and .head.sha == $sha and .base.ref == $ref and .base.repo.full_name == $repo' \
      >/dev/null <<< "$pull"; then
      return 0
    fi
    gh api --paginate --slurp "$repo/pulls/$number/files?per_page=100" |
      jq -c 'add // [] | map({filename, previous_filename})' >"$files"
    gh api --paginate --slurp "$repo/pulls/$number/reviews?per_page=100" |
      jq -c 'add // [] | map({state, commit_id, user: {login: .user.login}})' >"$reviews"
    verdict=$(merge_authorization "$pull" "$files" "$reviews" "$GITHUB_REPOSITORY_OWNER" \
      "$maintainers" "$releasers")
    current=$(gh api "$repo/pulls/$number" | pull_snapshot)
    [ "$(pull_snapshot <<< "$pull")" = "$current" ] || return 0
    case $verdict in
      pending*) result=$verdict ;;
      *) [ -n "$result" ] || result=$verdict ;;
    esac
  done <<< "$numbers"
  IFS=$'\t' read -r state description <<< "$result"

  token=$(installation_token '{"statuses":"write"}')
  GH_TOKEN="$token" gh api --method POST "$repo/statuses/$head" \
    -f context="$AUTHORIZATION" -f state="$state" -f description="$description" \
    -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null
}

# require_releaser <login>… — every login is the repository owner or a releaser. A release run started
# by hand publishes the tag it is given, so only someone who may release starts or repeats one.
require_releaser() {
  local releasers login
  releasers=$(roster .github/RELEASERS) || return 1
  for login in "$@"; do
    jq -en --arg login "$login" --arg owner "$GITHUB_REPOSITORY_OWNER" --argjson releasers "$releasers" '
      ($login | ascii_downcase) as $login |
      $login == ($owner | ascii_downcase) or any($releasers[]; . == $login)' >/dev/null || {
      printf '::error::%s is not a releaser. Someone listed in .github/RELEASERS starts this run.\n' "$login" >&2
      return 1
    }
  done
}

# emit_release_token — the release app's token for Release Please, masked and written to the
# step's outputs as `token`.
emit_release_token() {
  set -euo pipefail
  local token
  require_gate_app
  token=$(installation_token '{"contents":"write","pull_requests":"write","issues":"write"}')
  printf '::add-mask::%s\n' "$token"
  printf 'token=%s\n' "$token" >>"$GITHUB_OUTPUT"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case "${1:-}" in
    report) report_merge_authorization ;;
    release-token) emit_release_token ;;
    manual-release) require_releaser "$GITHUB_ACTOR" "$GITHUB_TRIGGERING_ACTOR" ;;
    *)
      printf 'usage: %s report|release-token|manual-release\n' "$0" >&2
      exit 2
      ;;
  esac
fi
