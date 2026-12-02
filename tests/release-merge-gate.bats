#!/usr/bin/env bats

setup() {
  cd "$BATS_TEST_DIRNAME/.."
  source .github/release-merge-gate.sh
  FILES="$BATS_TEST_TMPDIR/files.json"
  REVIEWS="$BATS_TEST_TMPDIR/reviews.json"
}

# pull <author> [head-ref] [changed-files] — a pull request into main at commit `head`.
pull() {
  printf '{"number":1,"user":{"login":"%s"},"head":{"ref":"%s","sha":"head"},"base":{"ref":"main"},"changed_files":%s}' \
    "$1" "${2:-feature}" "${3:-1}"
}

# review <login> <state> [commit] — one review, as the workflow records it.
review() {
  printf '{"state":"%s","commit_id":"%s","user":{"login":"%s"}}' "$2" "${3:-head}" "$1"
}

# verdict <pull-json> <files-json> [reviews-json] — the gate's status line, with the owner `Owner`,
# maintainer `maint` and releaser `rel`.
verdict() {
  printf '%s\n' "$2" >"$FILES"
  printf '%s\n' "${3:-[]}" >"$REVIEWS"
  merge_authorization "$1" "$FILES" "$REVIEWS" Owner '["maint"]' '["rel"]'
}

PLUGIN_FILE='[{"filename":"plugins/nightshift/runtime/start-preflight.sh"}]'

@test "a maintainer's own ordinary change is authorized by its author" {
  run verdict "$(pull Maint)" "$PLUGIN_FILE"
  [ "$status" -eq 0 ]
  [ "$output" = $'success\tOpened by Maint (maintainer)' ]
}

@test "a contributor's change waits for a maintainer's approval of the latest commit" {
  run verdict "$(pull dev)" "$PLUGIN_FILE"
  [ "$output" = $'pending\tNeeds approval from a maintainer' ]
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review dev2 APPROVED)]"
  [ "$output" = $'pending\tNeeds approval from a maintainer' ]
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review maint APPROVED older)]"
  [ "$output" = $'pending\tNeeds approval from a maintainer' ]
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review maint APPROVED)]"
  [ "$output" = $'success\tApproved by maint (maintainer)' ]
}

@test "a reviewer's latest decision replaces their approval" {
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review maint APPROVED),$(review maint CHANGES_REQUESTED)]"
  [ "$output" = $'pending\tNeeds approval from a maintainer' ]
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review maint APPROVED),$(review maint DISMISSED)]"
  [ "$output" = $'pending\tNeeds approval from a maintainer' ]
  run verdict "$(pull dev)" "$PLUGIN_FILE" "[$(review maint APPROVED),$(review maint COMMENTED)]"
  [ "$output" = $'success\tApproved by maint (maintainer)' ]
}

@test "the Release Please branch ignores its author and needs a releaser's approval" {
  run verdict "$(pull Owner release-please--branches--main)" '[{"filename":"README.md"}]'
  [ "$output" = $'pending\tNeeds approval from a releaser: release changes' ]
  run verdict "$(pull release-app release-please--branches--main)" '[{"filename":"README.md"}]' \
    "[$(review maint APPROVED)]"
  [ "$output" = $'pending\tNeeds approval from a releaser: release changes' ]
  run verdict "$(pull release-app release-please--branches--main)" '[{"filename":"README.md"}]' \
    "[$(review rel APPROVED)]"
  [ "$output" = $'success\tApproved by rel (releaser)' ]
}

@test "release metadata needs a releaser across renames" {
  for protected_file in CHANGELOG.md .release-please-manifest.json release-please-config.json \
    plugins/nightshift/.codex-plugin/plugin.json; do
    run verdict "$(pull maint)" "[{\"filename\":\"moved\",\"previous_filename\":\"$protected_file\"}]"
    [ "$output" = $'pending\tNeeds approval from a releaser: release changes' ] || return 1
    run verdict "$(pull rel)" "[{\"filename\":\"moved\",\"previous_filename\":\"$protected_file\"}]"
    [ "$output" = $'success\tOpened by rel (releaser)' ] || return 1
  done
}

@test "workflows, the gate and the rosters need the repository owner across renames" {
  for protected_file in .github/workflows/release-please.yaml .github/actions/x/action.yml \
    .github/release-merge-gate.sh .github/MAINTAINERS .github/RELEASERS .github/CODEOWNERS; do
    run verdict "$(pull rel)" "[{\"filename\":\"moved\",\"previous_filename\":\"$protected_file\"}]"
    [ "$output" = $'pending\tNeeds approval from the repository owner: workflow or access changes' ] ||
      return 1
    run verdict "$(pull rel)" "[{\"filename\":\"$protected_file\"}]" "[$(review owner APPROVED)]"
    [ "$output" = $'success\tApproved by owner (owner)' ] || return 1
    run verdict "$(pull OWNER)" "[{\"filename\":\"$protected_file\"}]"
    [ "$output" = $'success\tOpened by OWNER (owner)' ] || return 1
  done
}

@test "incomplete pull request metadata cannot produce an authorization" {
  run verdict "$(pull maint feature 2)" '[{"filename":"README.md"}]'
  [ "$status" -ne 0 ]
  [[ $output == *'Incomplete changed-file metadata for PR #1'* ]] || false
}

@test "a pull request whose file list passes the argument limit still gets a verdict" {
  python3 -c 'import json; print(json.dumps([{"filename": "plugins/nightshift/lib/f%d.sh" % i, "patch": "x" * 4000} for i in range(100)]))' >"$FILES"
  [ "$(wc -c <"$FILES")" -gt 131072 ] || false
  printf '[]\n' >"$REVIEWS"
  run merge_authorization "$(pull maint feature 100)" "$FILES" "$REVIEWS" owner '[]' '["maint"]'
  [ "$status" -eq 0 ]
  [ "$output" = $'success\tOpened by maint (releaser)' ]
}

@test "a roster lists its logins lowercased, skipping comments and an optional @" {
  printf '# maintainers\n\n  @Ali-Mhd-Molhem  # since 2026\nzach\n' >"$BATS_TEST_TMPDIR/roster"
  run roster "$BATS_TEST_TMPDIR/roster"
  [ "$status" -eq 0 ]
  [ "$output" = '["ali-mhd-molhem","zach"]' ]
}

@test "a roster that is missing or names something other than a login fails with the cause" {
  run roster "$BATS_TEST_TMPDIR/none"
  [ "$status" -ne 0 ]
  [[ $output == *"Roster $BATS_TEST_TMPDIR/none is missing."* ]] || false
  printf 'zach shallbetter\n' >"$BATS_TEST_TMPDIR/roster"
  run roster "$BATS_TEST_TMPDIR/roster"
  [ "$status" -ne 0 ]
  [[ $output == *'zach shallbetter is not a GitHub login'* ]] || false
}

@test "the shipped rosters parse" {
  roster .github/MAINTAINERS
  roster .github/RELEASERS
}

@test "a missing release gate app setting is named" {
  run env -u RELEASE_GATE_APP_ID RELEASE_GATE_INSTALLATION_ID=1 RELEASE_GATE_PRIVATE_KEY= \
    bash -c 'source .github/release-merge-gate.sh && require_gate_app'
  [ "$status" -eq 1 ]
  [[ $output == *'missing: RELEASE_GATE_APP_ID RELEASE_GATE_PRIVATE_KEY.'* ]] || false
}

@test "the gate app's JWT segments decode to their exact JSON and the signature verifies" {
  openssl genrsa -out "$BATS_TEST_TMPDIR/key.pem" 2048 2>/dev/null
  openssl rsa -in "$BATS_TEST_TMPDIR/key.pem" -pubout -out "$BATS_TEST_TMPDIR/pub.pem" 2>/dev/null
  RELEASE_GATE_APP_ID=5978486 RELEASE_GATE_PRIVATE_KEY="$(cat "$BATS_TEST_TMPDIR/key.pem")" \
    run app_jwt
  [ "$status" -eq 0 ]
  IFS=. read -r header claims signature <<<"$output"
  decode() {
    local s
    s=$(printf '%s' "$1" | tr '_-' '/+')
    while [ $((${#s} % 4)) -ne 0 ]; do s="$s="; done
    printf '%s' "$s" | openssl base64 -d -A
  }
  [ "$(decode "$header")" = '{"alg":"RS256","typ":"JWT"}' ]
  decode "$claims" >"$BATS_TEST_TMPDIR/claims"
  [ "$(tail -c 1 "$BATS_TEST_TMPDIR/claims")" = '}' ]
  jq -e '.iss == "5978486" and .exp - .iat == 540' "$BATS_TEST_TMPDIR/claims"
  decode "$signature" >"$BATS_TEST_TMPDIR/signature"
  printf '%s' "$header.$claims" | openssl dgst -sha256 -verify "$BATS_TEST_TMPDIR/pub.pem" \
    -signature "$BATS_TEST_TMPDIR/signature"
}

@test "a pull request from a fork is found by its head commit" {
  # gh as the API answers: two open pull requests into main, one of them from a fork.
  gh() {
    printf '%s\n' "$*" >>"$BATS_TEST_TMPDIR/calls"
    printf '[[%s,%s]]' \
      '{"number":7,"state":"open","head":{"sha":"forkhead","repo":{"full_name":"someone/nightshift"}},"base":{"ref":"main","repo":{"full_name":"owner/nightshift"}}}' \
      '{"number":8,"state":"open","head":{"sha":"other","repo":{"full_name":"owner/nightshift"}},"base":{"ref":"main","repo":{"full_name":"owner/nightshift"}}}'
  }
  GITHUB_REPOSITORY=owner/nightshift GITHUB_REF_NAME=main run matching_pulls forkhead
  [ "$status" -eq 0 ]
  [ "$output" = 7 ]
  grep -qF 'repos/owner/nightshift/pulls?state=open&base=main' "$BATS_TEST_TMPDIR/calls"
}

@test "the entry point names its subcommands" {
  run bash .github/release-merge-gate.sh
  [ "$status" -eq 2 ]
  [[ $output == *'report|release-token'* ]] || false
}
