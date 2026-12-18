#!/usr/bin/env bats
# Who may merge what: the gate's verdict for a pull request, read from its files, its reviews and
# the roles on main, with the release configuration of this checkout.

setup() {
  cd "$BATS_TEST_DIRNAME/.." || return
  # shellcheck source=/dev/null
  . .github/release-merge-gate.sh
  FILES="$BATS_TEST_TMPDIR/files.json"
  REVIEWS="$BATS_TEST_TMPDIR/reviews.json"
  printf '[]' >"$REVIEWS"
}

# pull <author> <head ref> <file>… — the pull request document, with its files written to $FILES.
pull() {
  local author="$1" ref="$2"
  shift 2
  jq -nc '$ARGS.positional | map({filename: ., previous_filename: null})' --args "$@" >"$FILES"
  jq -nc --arg author "$author" --arg ref "$ref" --argjson count "$#" \
    '{number: 7, changed_files: $count, user: {login: $author}, head: {ref: $ref, sha: "abc"}, base: {ref: "main"}}'
}

approved_by() {
  jq -nc --arg login "$1" '[{state: "APPROVED", commit_id: "abc", user: {login: $login}}]' >"$REVIEWS"
}

verdict() {
  merge_authorization "$1" "$FILES" "$REVIEWS" owner '["maintainer"]' '["releaser"]'
}

@test "a maintainer merges an ordinary change, and a contributor waits for one" {
  run verdict "$(pull maintainer fix/typo docs/setup.md)"
  [[ "$output" == success* ]] || false
  run verdict "$(pull someone fix/typo docs/setup.md)"
  [[ "$output" == "pending"*"a maintainer" ]] || false
}

@test "each component's release files need a releaser" {
  for file in CHANGELOG.md core/CHANGELOG.md core/version.txt app/CHANGELOG.md app/package.json \
    plugins/nightshift/.claude-plugin/plugin.json .release-please-manifest.json; do
    run verdict "$(pull maintainer chore/x "$file")"
    [[ "$output" == "pending"*"a releaser"* ]] || { echo "$file: $output"; false; }
  done
  run verdict "$(pull releaser chore/x core/version.txt)"
  [[ "$output" == success* ]] || false
}

@test "a component's release branch never counts the app that opened it" {
  run verdict "$(pull releaser release-please--branches--main--components--core core/version.txt core/CHANGELOG.md)"
  [[ "$output" == "pending"*"a releaser"* ]] || false
  approved_by releaser
  run verdict "$(pull release-bot release-please--branches--main--components--core core/version.txt core/CHANGELOG.md)"
  [[ "$output" == success*"Approved by releaser"* ]] || false
}

@test "the core pin a release proposes needs a releaser's approval" {
  run verdict "$(pull release-bot release/pin-core-1.2.3 plugins/nightshift/runtime/core-release.tsv)"
  [[ "$output" == "pending"*"a releaser"* ]] || false
  approved_by maintainer
  run verdict "$(pull release-bot release/pin-core-1.2.3 plugins/nightshift/runtime/core-release.tsv)"
  [[ "$output" == "pending"* ]] || false
  approved_by releaser
  run verdict "$(pull release-bot release/pin-core-1.2.3 plugins/nightshift/runtime/core-release.tsv)"
  [[ "$output" == success* ]] || false
}

@test "the screens an app release names in the plugin need a releaser's approval" {
  run verdict "$(pull release-bot release/screens-1.2.3 plugins/nightshift/runtime/ui-release.tsv)"
  [[ "$output" == "pending"*"a releaser"* ]] || false
  approved_by releaser
  run verdict "$(pull release-bot release/screens-1.2.3 plugins/nightshift/runtime/ui-release.tsv)"
  [[ "$output" == success* ]] || false
}

@test "a workflow change needs the owner" {
  run verdict "$(pull releaser ci/x .github/workflows/ci.yaml)"
  [[ "$output" == "pending"*"the repository owner"* ]] || false
  run verdict "$(pull owner ci/x .github/workflows/ci.yaml)"
  [[ "$output" == success* ]] || false
}
