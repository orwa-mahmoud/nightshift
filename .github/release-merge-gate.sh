#!/usr/bin/env bash

# Merge authorization for main. A pull request merges once its author, or a reviewer who approved
# its latest commit, holds the role the change needs:
#
#   maintainer        ordinary changes                       .github/MAINTAINERS
#   releaser          the release pull request, release files .github/RELEASERS
#   repository owner  workflows, this gate, the two rosters   the repository owner's login
#
# Each role includes the ones above it. The Release Please branch never counts its author: the
# release app opens it, and a releaser's approval is what releases.

# The plugin's pins of the core it runs and the screens it ships with, which a core release and an
# app release propose to move.
CORE_PIN=plugins/nightshift/runtime/core-release.tsv
SCREENS_PIN=plugins/nightshift/runtime/ui-release.tsv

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
  jq -r --slurpfile files "$2" --slurpfile reviews "$3" --slurpfile config release-please-config.json \
    --arg owner "$4" --argjson maintainers "$5" --argjson releasers "$6" --argjson roles "$MERGE_ROLES" \
    --arg core_pin "$CORE_PIN" --arg screens_pin "$SCREENS_PIN" '
    . as $pull | $files[0] as $files | $reviews[0] as $reviews | $config[0] as $config |
    ($owner | ascii_downcase) as $owner |
    def access_file:
      . == ".github/MAINTAINERS" or . == ".github/RELEASERS" or . == ".github/CODEOWNERS" or
      . == ".github/release-merge-gate.sh" or
      startswith(".github/workflows/") or startswith(".github/actions/");
    # What a release writes: the manifest and its configuration, the pins a release moves
    # once a core or the screens are published, and the changelog, version file and extra files of each component,
    # which sit in the folder of that component.
    def release_file:
      . == ".release-please-manifest.json" or
      . == "release-please-config.json" or
      . == $core_pin or . == $screens_pin or
      (. as $path | any($config.packages | to_entries[];
        (if .key == "." then "" else .key + "/" end) as $folder | .value as $package |
        $path == $folder + ($package["changelog-path"] // $config["changelog-path"] // "CHANGELOG.md") or
        (($package["release-type"] // $config["release-type"]) as $type |
          ($type == "simple" and $path == $folder + ($package["version-file"] // "version.txt")) or
          ($type == "node" and ($path == $folder + "package.json" or $path == $folder + "package-lock.json"))) or
        any($package["extra-files"][]?; $folder + (if type == "string" then . else .path end) == $path)));
    def touches(f): any($files[]; any(.filename, .previous_filename; strings | f));
    def rank:
      ascii_downcase as $login |
      if $login == $owner then 3
      elif any($releasers[]; . == $login) then 2
      elif any($maintainers[]; . == $login) then 1
      else 0 end;

    if ($files | length) != $pull.changed_files then
      error("Incomplete changed-file metadata for PR #\($pull.number)")
    else . end |
    # One branch releases every component together, or one branch per component.
    ("release-please--branches--" + $pull.base.ref) as $release_ref |
    ($pull.head.ref == $release_ref or ($pull.head.ref | startswith($release_ref + "--components--"))) as $release_branch |
    (if touches(access_file) then 3
     elif $release_branch or touches(release_file) then 2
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
        "2": "a releaser: release changes",
        "3": "the repository owner: workflow or access changes"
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

# report_merge_authorization — posts the authorization status on the commit the triggering run
# checked, or the pull request's head commit when it was opened or pushed. The rosters are read from main, never from the pull request.
report_merge_authorization() {
  set -euo pipefail
  local head numbers number repo pull files reviews verdict current token state description
  local maintainers releasers result=""
  require_gate_app
  head=$(jq -er '.workflow_run.head_sha // .pull_request.head.sha' "$GITHUB_EVENT_PATH")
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
    -f context='Release merge authorization' -f state="$state" -f description="$description" \
    -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null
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
    *)
      printf 'usage: %s report|release-token\n' "$0" >&2
      exit 2
      ;;
  esac
fi
