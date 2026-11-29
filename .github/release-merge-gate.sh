#!/usr/bin/env bash

# release_merge_requirement <pull-json> <files-json-path> — why the release owner must merge, or
# nothing. Neither document travels as a jq argument: one argument is capped at 128 KiB, which a
# large pull request's file list passes.
release_merge_requirement() {
  jq -r --slurpfile files "$2" --slurpfile config release-please-config.json '
    . as $pull | $files[0] as $files |
    def release_file:
      . == ".release-please-manifest.json" or
      . == "release-please-config.json" or
      . == ".github/release-merge-gate.sh" or
      . == ($config[0]["changelog-path"] // "CHANGELOG.md") or
      startswith(".github/workflows/") or startswith(".github/actions/") or
      (. as $path | any($config[0].packages[];
        .["changelog-path"] == $path or
        any(.["extra-files"][]?; (if type == "string" then . else .path end) == $path)));

    if $pull.head.ref == ("release-please--branches--" + $pull.base.ref) then
      "Release Please PR requires the release owner to merge"
    elif ($files | length) != $pull.changed_files then
      error("Incomplete changed-file metadata for PR #\($pull.number)")
    elif any($files[]; any(.filename, .previous_filename; strings | release_file)) then
      "Release files or workflows require the release owner to merge"
    else
      ""
    end' <<<"$1"
}

# release_merge_status <requirement> — the commit status state and description, tab-separated, for
# the gate's verdict. A release change stays pending: the required check keeps it unmergeable until
# the release owner merges through the bypass, without marking the contributor's change as broken.
release_merge_status() {
  if [ -n "$1" ]; then
    printf 'pending\t%s\n' "$1"
  else
    printf 'success\tStandard pull request\n'
  fi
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
  printf '::error::The release-merge-check environment is missing:%s. No authorization status was reported.\n' \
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

status_token() {
  local gate_token
  gate_token=$(app_jwt)
  # An app JWT is accepted only as a Bearer credential; gh sends GH_TOKEN as "token".
  jq -nc --arg name "${GITHUB_REPOSITORY#*/}" \
    '{repositories:[$name],permissions:{statuses:"write"}}' |
    curl -sS --fail-with-body --max-time 15 -X POST \
      -H "Authorization: Bearer ${gate_token}" \
      -H 'Accept: application/vnd.github+json' \
      --data-binary @- \
      "$GITHUB_API_URL/app/installations/$RELEASE_GATE_INSTALLATION_ID/access_tokens" |
    jq -er .token
}

matching_pulls() {
  gh api --paginate --slurp "repos/$GITHUB_REPOSITORY/commits/$1/pulls?per_page=100" |
    jq -r --arg sha "$1" --arg ref "$GITHUB_REF_NAME" --arg repo "$GITHUB_REPOSITORY" '
      .[][] | select(.state == "open" and .head.sha == $sha
        and .base.ref == $ref and .base.repo.full_name == $repo) | .number'
}

pull_snapshot() {
  jq -c '[.state, .head.sha, .head.ref, .base.sha, .base.ref, .base.repo.full_name]'
}

report_release_merge_status() {
  set -euo pipefail
  local head numbers number repo pull files requirement current token state description
  local block=""
  require_gate_app
  head=$(jq -er '.workflow_run.head_sha' "$GITHUB_EVENT_PATH")
  files=$(mktemp)
  trap 'rm -f "$files"' RETURN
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
    requirement=$(release_merge_requirement "$pull" "$files")
    current=$(gh api "$repo/pulls/$number" | pull_snapshot)
    [ "$(pull_snapshot <<< "$pull")" = "$current" ] || return 0
    [ -n "$block" ] || block=$requirement
  done <<< "$numbers"
  IFS=$'\t' read -r state description < <(release_merge_status "$block")

  token=$(status_token)
  GH_TOKEN="$token" gh api --method POST "$repo/statuses/$head" \
    -f context='Release merge authorization' -f state="$state" -f description="$description" \
    -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  report_release_merge_status
fi
