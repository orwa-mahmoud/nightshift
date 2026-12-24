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

@test "a file that decides a version needs a releaser" {
  for file in .release-please-manifest.json release-please-plugin-config.json core/version.txt \
    .claude-plugin/marketplace.json .agents/plugins/marketplace.json plugins/nightshift/.*-plugin/plugin.json; do
    run verdict "$(pull maintainer chore/x docs/setup.md "$file")"
    [[ "$output" == "pending"*"a releaser"* ]] || { echo "$file: $output"; false; }
    run verdict "$(pull releaser chore/x "$file")"
    [[ "$output" == success* ]] || { echo "$file: $output"; false; }
  done
}

@test "a dependency update of the app needs no releaser" {
  run verdict "$(pull maintainer chore/x app/package.json app/package-lock.json)"
  [[ "$output" == success* ]] || { echo "$output"; false; }
}

@test "only a releaser or the owner publishes a release by hand" {
  export GITHUB_REPOSITORY_OWNER=Owner
  roster() { echo '["releaser"]'; }
  run require_releaser Releaser owner
  [ "$status" -eq 0 ]
  run require_releaser maintainer maintainer
  [ "$status" -ne 0 ]
  run require_releaser releaser maintainer
  [ "$status" -ne 0 ]
}

# report_on <action> <event> <statuses json> — run the report for commit abc of a maintainer's pull
# request; what it posts is written to $POSTED.
report_on() {
  POSTED="$BATS_TEST_TMPDIR/posted"
  rm -f "$POSTED"
  export GITHUB_REPOSITORY=owner/repo GITHUB_REPOSITORY_OWNER=owner GITHUB_REF_NAME=main GITHUB_RUN_ID=1
  export GITHUB_SERVER_URL=https://example.test GITHUB_EVENT_PATH="$BATS_TEST_TMPDIR/event.json"
  jq -nc --arg action "$1" --arg event "$2" \
    '{action: $action, workflow_run: {event: $event, head_sha: "abc"}}' >"$GITHUB_EVENT_PATH"
  STATUSES="$3"
  PULL=$(pull maintainer fix/typo docs/setup.md |
    jq -c '.state = "open" | .base += {sha: "base", repo: {full_name: "owner/repo"}}')
  require_gate_app() { :; }
  installation_token() { echo token; }
  roster() { echo '["maintainer"]'; }
  gh() {
    case "$*" in
      *"--method POST"*) printf '%s\n' "$*" >"$POSTED" ;;
      */commits/abc/status) printf '%s' "$STATUSES" ;;
      */pulls/7/files*) jq -c '[.]' "$FILES" ;;
      */pulls/7/reviews*) echo '[[]]' ;;
      */pulls/7) printf '%s' "$PULL" ;;
      */pulls\?*) printf '[[%s]]' "$PULL" ;;
      *) echo "unexpected: $*" >&2; return 1 ;;
    esac
  }
  # Bats traces functions, which would run the report's clean-up at the first return inside it.
  (set +T; report_merge_authorization)
}

@test "the end of CI leaves a verdict alone, and gives one where there is none" {
  local reported='{"statuses":[{"context":"Release merge authorization","state":"success"}]}'
  report_on completed pull_request "$reported"
  [ ! -e "$POSTED" ]
  report_on completed pull_request '{"statuses":[]}'
  grep -q 'state=success' "$POSTED"
}

@test "a pull request whose CI starts, and a review, are reported again" {
  local reported='{"statuses":[{"context":"Release merge authorization","state":"pending"}]}'
  report_on requested pull_request "$reported"
  grep -q 'state=success' "$POSTED"
  report_on completed pull_request_review "$reported"
  grep -q 'state=success' "$POSTED"
}

@test "a component's release branch never counts the app that opened it" {
  run verdict "$(pull releaser release-please--branches--main--components--core core/version.txt core/CHANGELOG.md)"
  [[ "$output" == "pending"*"a releaser"* ]] || false
  approved_by releaser
  run verdict "$(pull release-bot release-please--branches--main--components--core core/version.txt core/CHANGELOG.md)"
  [[ "$output" == success*"Approved by releaser"* ]] || false
}

@test "the pins the release app proposes after a release merge with no approval" {
  for pin in core-release.tsv ui-release.tsv; do
    run verdict "$(pull 'nightshift-release-gate[bot]' release/pin-1.2.3 "plugins/nightshift/runtime/$pin")"
    [[ "$output" == success* ]] || { echo "$pin: $output"; false; }
  done
}

@test "a workflow change needs the owner" {
  run verdict "$(pull releaser ci/x .github/workflows/ci.yaml)"
  [[ "$output" == "pending"*"the repository owner"* ]] || false
  run verdict "$(pull owner ci/x .github/workflows/ci.yaml)"
  [[ "$output" == success* ]] || false
}

@test "a pull request with more files than GitHub lists needs the owner" {
  local doc
  doc="$(pull maintainer feat/huge src/a.rs | jq -c '.changed_files = 3001')"
  run verdict "$doc"
  [[ "$output" == "pending"*"the repository owner"* ]] || false
  doc="$(pull owner feat/huge src/a.rs | jq -c '.changed_files = 3001')"
  run verdict "$doc"
  [[ "$output" == success* ]] || false
}
