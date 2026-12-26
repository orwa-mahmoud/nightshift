#!/usr/bin/env bats
# What a release merges to bring the plugin with it, and what it refuses to merge: the script
# against a repository of its own and a GitHub that answers from files.

setup() {
  SCRIPT="$BATS_TEST_DIRNAME/../.github/ship-plugin.sh"
  HUB="$BATS_TEST_TMPDIR/hub"
  REPO="$BATS_TEST_TMPDIR/repo"
  mkdir -p "$HUB" "$BATS_TEST_TMPDIR/bin"
  git init -q --bare -b main "$BATS_TEST_TMPDIR/origin"
  git init -q -b main "$REPO"
  cd "$REPO" || return
  git config user.name t
  git config user.email t@example.invalid
  git remote add origin "$BATS_TEST_TMPDIR/origin"
  mkdir -p plugins/nightshift/.claude-plugin
  printf '{"name":"nightshift","version":"1.0.0"}\n' >plugins/nightshift/.claude-plugin/plugin.json
  printf '{".":"1.0.0","core":"0.3.0"}\n' >.release-please-manifest.json
  printf '{"packages":{".":{"exclude-paths":["app","core"]}}}\n' >release-please-plugin-config.json
  printf '# Changelog\n' >CHANGELOG.md
  git add . && git commit -qm base && git tag v1.0.0 && git push -q origin main v1.0.0
  # gh: the pull requests by branch, one commit's checks, its statuses, the comments of the release
  # that waits (#8), and every write it is asked for.
  cat >"$BATS_TEST_TMPDIR/bin/gh" <<'GH'
#!/usr/bin/env bash
for path in "$@"; do case "$path" in repos/*) break ;; esac; done
for body in "$@"; do case "$body" in body=*) break ;; esac; done
# comments <jq program> — change the kept comments.
comments() {
  local kept
  kept=$(cat "$HUB/comments.json" 2>/dev/null || echo '[]')
  jq -c --arg id "${path##*/}" --arg body "${body#body=}" "$1" <<<"$kept" >"$HUB/comments.json"
}
case " $* " in
  *" --method POST "*/issues/8/comments*)
    comments '. + [{id: (length + 1), user: {login: "nightshift-release-gate[bot]"}, body: $body}]'; exit ;;
  *" --method PATCH "*/issues/comments/*) comments 'map(if "\(.id)" == $id then .body = $body else . end)'; exit ;;
  *" --method DELETE "*/issues/comments/*) comments 'map(select("\(.id)" != $id))'; exit ;;
esac
case " $* " in
  *" --method PUT "*)
    printf 'token=%s %s\n' "$GH_TOKEN" "$*" >>"$HUB/merges"
    ;;
  *" --method POST "*) printf 'token=%s %s\n' "$GH_TOKEN" "$*" >>"$HUB/statuses" ;;
  *" --method PATCH "*) printf 'token=%s %s\n' "$GH_TOKEN" "$*" >>"$HUB/closes" ;;
  *)
    case "$path" in
      */pulls\?*) branch="${path#*head=owner:}"; branch="${branch%%&*}"; cat "$HUB/${branch//\//_}.json" 2>/dev/null || echo '[]' ;;
      */issues/*/comments\?*) cat "$HUB/comments.json" 2>/dev/null || echo '[]' ;;
      */pulls/*) echo '{"title":"the title"}' ;;
      */check-runs\?*)
        # The checks end on the second look at them all.
        looks=$(cat "$HUB/looks" 2>/dev/null || echo 0)
        case "$path" in *check_name=all-checks*) looks=$((looks + 1)); echo "$looks" >"$HUB/looks" ;; esac
        if [ "$looks" -lt 2 ]; then echo '{"check_runs":[{"status":"in_progress","conclusion":null}]}'
        else
          ended="${CHECK:-success}"
          # SCAN is how the second skill scan ended, when it is not as the rest.
          case "$path" in *check_name=NVIDIA%20SkillSpector*) ended="${SCAN:-$ended}" ;; esac
          printf '{"check_runs":[{"status":"completed","conclusion":"%s"}]}\n' "$ended"
        fi ;;
      */status) echo '{"statuses":[{"context":"Release merge authorization","state":"pending"}]}' ;;
      *) echo "gh: unexpected $*" >&2; exit 1 ;;
    esac
    ;;
esac
GH
  # The release app's own token is asked of GitHub with curl.
  printf '#!/usr/bin/env bash\ncat >/dev/null\necho %s\n' "'{\"token\":\"status-token\"}'" >"$BATS_TEST_TMPDIR/bin/curl"
  chmod +x "$BATS_TEST_TMPDIR/bin"/*
  openssl genrsa -out "$BATS_TEST_TMPDIR/key" 2048 2>/dev/null
  RELEASE_GATE_PRIVATE_KEY="$(cat "$BATS_TEST_TMPDIR/key")"
  export HUB RELEASE_GATE_PRIVATE_KEY PATH="$BATS_TEST_TMPDIR/bin:$PATH"
  export GITHUB_REPOSITORY=owner/nightshift GITHUB_REPOSITORY_OWNER=owner GITHUB_SERVER_URL=https://example.invalid
  export GITHUB_API_URL=https://example.invalid GITHUB_RUN_ID=1 RELEASE_GATE_APP_ID=1 RELEASE_GATE_INSTALLATION_ID=1
  export GH_TOKEN=read APP_TOKEN=app SHIP_WAIT_SECONDS=0 SHIP_WAIT_TRIES=4
}

# on_hub <branch> <state> <merged at or null> <commit> [<author> [<number>]]
on_hub() {
  jq -nc --arg state "$2" --argjson merged "$3" --arg sha "$4" --arg by "${5:-nightshift-release-gate[bot]}" \
    --argjson number "${6:-7}" \
    '[{number: $number, state: $state, merged_at: $merged, head: {sha: $sha}, user: {login: $by}}]' >"$HUB/${1//\//_}.json"
}

PLUGIN=release-please--branches--main--components--plugin

# plugin_release — a release of the plugin with core 0.3.0, pushed; its commit in $COMMIT.
plugin_release() {
  git switch -q -c release
  printf '{"name":"nightshift","version":"1.0.1"}\n' >plugins/nightshift/.claude-plugin/plugin.json
  printf '{".":"1.0.1","core":"0.3.0"}\n' >.release-please-manifest.json
  printf '# Changelog\n\n## 1.0.1\n\n* run core 0.3.0 ([abc](x))\n' >CHANGELOG.md
  "${1:-true}"
  git add . && git commit -qm release && git push -q origin release
  COMMIT="$(git rev-parse HEAD)"
  git switch -q main
  on_hub "$PLUGIN" open null "$COMMIT"
}

@test "the pin is merged at the commit the release made, once its checks pass" {
  on_hub release/pin-core-0.3.0 open null made
  run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ "$(cat "$HUB/looks")" -eq 2 ]
  grep -q '^token=app .*pulls/7/merge .*sha=made .*commit_title=the title (#7)' "$HUB/merges"
}

@test "a pin another commit or another author changed is not merged" {
  on_hub release/pin-core-0.3.0 open null changed
  run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 1 ]
  on_hub release/pin-core-0.3.0 open null made someone
  run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 1 ]
  [ ! -e "$HUB/merges" ]
}

@test "failed checks and checks that never end leave the pull request open" {
  on_hub release/pin-core-0.3.0 open null made
  CHECK=failure run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 1 ]
  [[ "$output" == *"ended in failure"* ]] || false
  rm "$HUB/looks"
  SHIP_WAIT_TRIES=1 run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 1 ]
  [[ "$output" == *"did not come"* ]] || false
  [ ! -e "$HUB/merges" ]
}

@test "a skill scan with a serious finding leaves the pull request open" {
  on_hub release/pin-core-0.3.0 open null made
  SCAN=failure run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 1 ]
  [[ "$output" == *"NVIDIA SkillSpector of made ended in failure"* ]] || false
  [ ! -e "$HUB/merges" ]
}

# A job renamed in its workflow would leave the release run waiting for a check that never comes.
@test "every check the release run waits for is a job of a workflow" {
  while IFS= read -r check; do
    grep -rqxE "    name: $check|  $check:" "$BATS_TEST_DIRNAME/../.github/workflows" || { echo "no job reports $check"; false; }
  done < <(. "$SCRIPT" && printf '%s\n' "${REQUIRED_CHECKS[@]}")
}

@test "a pin that is merged already is said and skipped" {
  on_hub release/pin-core-0.3.0 closed '"2026-01-01T00:00:00Z"' made
  run "$SCRIPT" pin 0.3.0 made
  [ "$status" -eq 0 ]
  [[ "$output" == *"pinned already"* ]] || false
  [ ! -e "$HUB/merges" ]
}

@test "the plugin's release that holds the core is authorized and merged" {
  plugin_release
  run "$SCRIPT" release 0.3.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  grep -q "^token=status-token .*statuses/$COMMIT .*state=success .*Released with core 0.3.0" "$HUB/statuses"
  grep -q "^token=app .*pulls/7/merge .*sha=$COMMIT" "$HUB/merges"
}

hook_slipped_in() { printf '{"name":"nightshift","version":"1.0.1","hooks":"x"}\n' >plugins/nightshift/.claude-plugin/plugin.json; }
code_slipped_in() { printf 'x\n' >plugins/nightshift/run.sh; }
core_moved() { printf '{".":"1.0.1","core":"0.9.0"}\n' >.release-please-manifest.json; }
no_core() { printf '# Changelog\n\n## 1.0.1\n\n* run core 0.2.0 ([abc](x))\n' >CHANGELOG.md; }

@test "a plugin release that changes anything but versions and the changelog waits for a releaser" {
  for change in hook_slipped_in code_slipped_in core_moved no_core; do
    git branch -qD release 2>/dev/null || true
    git push -q origin :release 2>/dev/null || true
    plugin_release "$change"
    run "$SCRIPT" release 0.3.0
    [ "$status" -eq 1 ] || { echo "$change: $output"; false; }
  done
  [ ! -e "$HUB/merges" ]
  [ ! -e "$HUB/statuses" ]
}

@test "a plugin released with the core already is said and skipped" {
  plugin_release
  git merge -q --ff-only release && git push -q origin main
  on_hub "$PLUGIN" closed '"2026-01-01T00:00:00Z"' "$COMMIT"
  run "$SCRIPT" release 0.3.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ ! -e "$HUB/merges" ]
}

# The history a changelog grows into: more than a pipe holds, below the release's own line.
long_changelog() {
  awk 'BEGIN { for (i = 0; i < 6000; i++) print "* an earlier change of an earlier release, number " i }' >>CHANGELOG.md
}

@test "a release is found in a changelog longer than a pipe holds, before it is merged and after" {
  plugin_release long_changelog
  run "$SCRIPT" release 0.3.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ -e "$HUB/merges" ]
  rm "$HUB/merges"
  git merge -q --ff-only release && git push -q origin main
  on_hub "$PLUGIN" closed '"2026-01-01T00:00:00Z"' "$COMMIT"
  run "$SCRIPT" release 0.3.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ ! -e "$HUB/merges" ]
}

@test "the pull request that names the screens is merged at the commit the release made" {
  on_hub release/screens-0.4.0 open null made
  run "$SCRIPT" screens 0.4.0 made
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  grep -q '^token=app .*pulls/7/merge .*sha=made .*commit_title=the title (#7)' "$HUB/merges"
  rm "$HUB/merges" "$HUB/looks"
  on_hub release/screens-0.4.0 open null changed
  run "$SCRIPT" screens 0.4.0 made
  [ "$status" -eq 1 ]
  [ ! -e "$HUB/merges" ]
}

RELEASE=release-please--branches--main

# What the script answered: its last line, after anything it noted on the way.
said() { printf '%s\n' "$output" | tail -n 1; }

@test "while a core or app release waits, the plugin's own release pull request is closed" {
  on_hub "$RELEASE" open null waiting nightshift-release-gate[bot] 8
  on_hub "$PLUGIN" open null plugins
  run "$SCRIPT" hold
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ "$(said)" = held ]
  grep -q '^token=app .*issues/7/comments .*#8' "$HUB/statuses"
  grep -q '^token=app .*pulls/7 .*state=closed' "$HUB/closes"
}

@test "a release that waits with no plugin release open closes nothing" {
  on_hub "$RELEASE" open null waiting
  run "$SCRIPT" hold
  [ "$status" -eq 0 ]
  [ "$(said)" = held ]
  on_hub "$PLUGIN" closed '"2026-01-01T00:00:00Z"' plugins
  run "$SCRIPT" hold
  [ "$(said)" = held ]
  [ ! -e "$HUB/closes" ]
}

# lands <subject> <file> [<body>] — a commit on main that changes the file.
lands() {
  mkdir -p "$(dirname "$2")"
  printf '%s\n' "$1" >>"$2"
  git add . && git commit -qm "$1" ${3:+-m "$3"}
}

# The bodies of the comments on the release that waits, and how many there are.
listed() { jq -r '.[].body' "$HUB/comments.json"; }
comment_count() { jq length "$HUB/comments.json"; }

@test "the release that waits lists the plugin's changes, and only those a release carries" {
  on_hub "$RELEASE" open null waiting nightshift-release-gate[bot] 8
  lands 'feat: open the plan from a link' plugins/nightshift/open.sh
  lands 'fix(app): a button of the app alone' app/button.ts
  lands 'docs: words nobody installs for' plugins/nightshift/words.md
  lands 'refactor: drop the old flag' plugins/nightshift/flag.sh 'BREAKING CHANGE: the old flag is gone'
  run "$SCRIPT" hold
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ "$(said)" = held ]
  [ "$(comment_count)" -eq 1 ]
  [ "$(listed | grep -c '^\* ')" -eq 2 ] || { listed; false; }
  listed | grep -qF "* feat: open the plan from a link ($(git rev-parse --short HEAD~3))"
  listed | grep -qF '* refactor: drop the old flag ('
}

@test "a later plugin change is added to the same comment, beside the comments of others" {
  on_hub "$RELEASE" open null waiting nightshift-release-gate[bot] 8
  jq -nc '[{id: 1, user: {login: "someone"}, body: "<!-- plugin-changes --> mine"}]' >"$HUB/comments.json"
  lands 'feat: the first' plugins/nightshift/first.sh
  run "$SCRIPT" hold
  lands 'fix: the second' plugins/nightshift/second.sh
  run "$SCRIPT" hold
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ "$(comment_count)" -eq 2 ]
  [ "$(jq -r '.[0].body' "$HUB/comments.json")" = '<!-- plugin-changes --> mine' ]
  listed | grep -qF '* feat: the first ('
  listed | grep -qF '* fix: the second ('
}

@test "the comment goes once the plugin's changes are released, by a tag the checkout lacks" {
  on_hub "$RELEASE" open null waiting nightshift-release-gate[bot] 8
  lands 'feat: the first' plugins/nightshift/first.sh
  run "$SCRIPT" hold
  [ "$(comment_count)" -eq 1 ]
  printf '{".":"1.1.0","core":"0.3.0"}\n' >.release-please-manifest.json
  git commit -qam 'chore(main): release 1.1.0'
  git push -q origin main main:refs/tags/v1.1.0
  run "$SCRIPT" hold
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ "$(comment_count)" -eq 0 ]
}

@test "with no core or app release waiting the plugin's own release pull request stays" {
  on_hub "$PLUGIN" open null plugins
  for waiting in none merged closed someone; do
    case "$waiting" in
      merged) on_hub "$RELEASE" closed '"2026-01-01T00:00:00Z"' done ;;
      closed) on_hub "$RELEASE" closed null done ;;
      someone) on_hub "$RELEASE" open null theirs someone ;;
    esac
    run "$SCRIPT" hold
    [ "$status" -eq 0 ] || { echo "$waiting: $output"; false; }
    [ "$(said)" = free ] || { echo "$waiting: $output"; false; }
  done
  [ ! -e "$HUB/closes" ]
}

@test "after an app release the plugin's waiting release is merged with no core in it" {
  plugin_release no_core
  run "$SCRIPT" release screens 0.4.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  grep -q "^token=status-token .*statuses/$COMMIT .*state=success .*Released with screens 0.4.0" "$HUB/statuses"
  grep -q "^token=app .*pulls/7/merge .*sha=$COMMIT" "$HUB/merges"
}

@test "after an app release a plugin with nothing waiting has no release to merge" {
  run "$SCRIPT" release screens 0.4.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  on_hub "$PLUGIN" closed '"2026-01-01T00:00:00Z"' released
  run "$SCRIPT" release screens 0.4.0
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  [ ! -e "$HUB/merges" ]
}

@test "after an app release a plugin release that changes more than release files waits for a releaser" {
  for change in hook_slipped_in code_slipped_in core_moved; do
    git branch -qD release 2>/dev/null || true
    git push -q origin :release 2>/dev/null || true
    plugin_release "$change"
    run "$SCRIPT" release screens 0.4.0
    [ "$status" -eq 1 ] || { echo "$change: $output"; false; }
  done
  [ ! -e "$HUB/merges" ]
}
