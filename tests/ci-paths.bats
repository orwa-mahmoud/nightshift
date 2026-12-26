#!/usr/bin/env bats
# Path classification decides which required checks do work. An empty or failed
# classification is not a skip.

load helpers

CLASS="$BATS_TEST_DIRNAME/ci-paths.sh"
WF="$BATS_TEST_DIRNAME/../.github/workflows/ci.yaml"

flags() {
  printf '%s\n' "$1" | bash "$CLASS"
}

@test "a release-gate test file selects the full suite" {
  run flags 'tests/release-gate.bats'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=true'
}

@test "release metadata does not select the suite" {
  run flags $'CHANGELOG.md\n.release-please-manifest.json\nrelease-please-config.json\nrelease-please-plugin-config.json'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=false'
  printf '%s\n' "$output" | grep -qx 'validate=true'
}

# A release's pull requests hold a version or the digests of published files, and code that passed.
@test "a version or a pinned release is validated and installed, and runs no suite" {
  for path in core/version.txt app/version \
    plugins/nightshift/runtime/core-release.tsv plugins/nightshift/runtime/ui-release.tsv; do
    run flags "$path"
    [ "$status" -eq 0 ]
    for want in suite=false app=false lint=false validate=true package=true; do
      printf '%s\n' "$output" | grep -qx "$want" || { echo "$path: no $want in $output"; false; }
    done
  done
  run flags $'core/version.txt\ncore/crates/ns/src/main.rs'
  printf '%s\n' "$output" | grep -qx 'suite=true'
}

@test "the app's package files count as a version only when nothing else in them changed" {
  cd "$BATS_TEST_TMPDIR"
  git init -q -b main . && git config user.name t && git config user.email t@example.invalid
  mkdir app
  printf '{"version":"1.0.0","scripts":{"test":"t"}}\n' >app/package.json
  printf '{"version":"1.0.0","packages":{"":{"version":"1.0.0"},"node_modules/a":{"version":"2.0.0"}}}\n' >app/package-lock.json
  git add . && git commit -qm base
  base="$(git rev-parse HEAD)"
  printf '{"version":"1.1.0","scripts":{"test":"t"}}\n' >app/package.json
  printf '{"version":"1.1.0","packages":{"":{"version":"1.1.0"},"node_modules/a":{"version":"2.0.0"}}}\n' >app/package-lock.json
  git commit -qam release
  run "$BATS_TEST_DIRNAME/changed-paths.sh" "$base" HEAD
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | sort -u)" = app/version ]
  printf '{"version":"1.1.0","scripts":{"test":"other"}}\n' >app/package.json
  printf '{"version":"1.1.0","packages":{"":{"version":"1.1.0"},"node_modules/a":{"version":"3.0.0"}}}\n' >app/package-lock.json
  git commit -qam more
  run "$BATS_TEST_DIRNAME/changed-paths.sh" "$base" HEAD
  [ "$output" = $'app/package-lock.json\napp/package.json' ]
}

@test "docs and skill prose select those lanes and not the suite" {
  run flags $'docs/readme-extra.md\nplugins/nightshift/skills/nightshift/SKILL.md'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'docs=true'
  printf '%s\n' "$output" | grep -qx 'prose=true'
  printf '%s\n' "$output" | grep -qx 'suite=false'
}

@test "runtime code selects the suite" {
  run flags 'plugins/nightshift/lib/state.sh'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=true'
  printf '%s\n' "$output" | grep -qx 'lint=true'
}

@test "an unknown path selects the suite" {
  run flags 'somewhere/new-tool.py'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=true'
}

@test "a change to the ci workflow alone runs the suite, lint and validate" {
  run flags '.github/workflows/ci.yaml'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=true'
  printf '%s\n' "$output" | grep -qx 'lint=true'
  printf '%s\n' "$output" | grep -qx 'validate=true'
}

@test "another workflow alone is lint and not the suite" {
  run flags '.github/workflows/coverage.yml'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'lint=true'
  printf '%s\n' "$output" | grep -qx 'suite=false'
}

@test "runtime code, tests, templates and skill prose each select validate" {
  for path in plugins/nightshift/hooks/claude/hooks.json tests/status.bats \
    plugins/nightshift/skills/nightshift/references/templates/receipt-item.md \
    plugins/nightshift/skills/nightshift/SKILL.md; do
    run flags "$path"
    [ "$status" -eq 0 ] || return 1
    printf '%s\n' "$output" | grep -qx 'validate=true' || { echo "$path skips validate"; return 1; }
  done
}

@test "no paths is an incomplete classification" {
  run flags ''
  [ "$status" -eq 1 ]
}

@test "the screens select the app's checks and the packaged install, not the suite" {
  run flags 'app/ui/src/app/App.tsx'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'app=true'
  printf '%s\n' "$output" | grep -qx 'package=true'
  printf '%s\n' "$output" | grep -qx 'suite=false'
}

@test "what the core compiles in from the app selects the suite too" {
  for path in app/contracts/api.ts app/fixtures/chat/claude-hello.jsonl; do
    run flags "$path"
    [ "$status" -eq 0 ] || return 1
    printf '%s\n' "$output" | grep -qx 'suite=true' || { echo "$path skips the suite"; return 1; }
    printf '%s\n' "$output" | grep -qx 'app=true' || { echo "$path skips the app"; return 1; }
  done
}

@test "the core and its toolchain select every check that runs it" {
  for path in core/crates/ns/src/main.rs core/Cargo.lock rust-toolchain.toml; do
    run flags "$path"
    [ "$status" -eq 0 ] || return 1
    for class in suite lint app package; do
      printf '%s\n' "$output" | grep -qx "$class=true" || { echo "$path skips $class"; return 1; }
    done
  done
}

@test "plugin code selects the app and the packaged install; skill prose does not" {
  run flags 'plugins/nightshift/runtime/install-core'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'app=true'
  printf '%s\n' "$output" | grep -qx 'package=true'
  run flags 'plugins/nightshift/skills/nightshift/SKILL.md'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'app=false'
  printf '%s\n' "$output" | grep -qx 'package=false'
}

@test "the packaged-install checks select themselves and not the suite" {
  run flags $'tests/packed-install.sh\ntests/packed-install/in-container.sh'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'package=true'
  printf '%s\n' "$output" | grep -qx 'lint=true'
  printf '%s\n' "$output" | grep -qx 'suite=false'
  printf '%s\n' "$output" | grep -qx 'app=false'
}

@test "a component's changelog is release metadata" {
  run flags $'app/CHANGELOG.md\ncore/CHANGELOG.md'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'validate=true'
  for class in suite app package; do
    printf '%s\n' "$output" | grep -qx "$class=false" || { echo "a changelog selects $class"; return 1; }
  done
}

@test "the build workflow, its targets and the shared actions select every check" {
  for path in .github/workflows/build-core.yaml .github/core-targets.json \
    .github/actions/setup-core/action.yml; do
    run flags "$path"
    [ "$status" -eq 0 ] || return 1
    for class in suite lint validate app package; do
      printf '%s\n' "$output" | grep -qx "$class=true" || { echo "$path skips $class"; return 1; }
    done
  done
}

@test "an unknown path selects the app and the packaged install with the suite" {
  run flags 'somewhere/new-tool.py'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'app=true'
  printf '%s\n' "$output" | grep -qx 'package=true'
}

# A platform the launcher installs a core for, and no target that builds it, ships without one.
@test "every asset the launcher installs has one build target, and no target builds another" {
  targets="$BATS_TEST_DIRNAME/../.github/core-targets.json"
  platforms="$BATS_TEST_DIRNAME/../launcher/platforms.json"
  [ "$(jq -r '.[].asset' "$targets" | LC_ALL=C sort)" = "$(jq -r '.[].asset' "$platforms" | LC_ALL=C sort -u)" ]
}

@test "the workflow can read a fork pull request" {
  grep -q 'pull-requests: read' "$WF"
}

# all-checks is the one check of this workflow that main requires. A job it does not need could fail unseen.
@test "the required check always runs and needs every other job" {
  ruby -ryaml -e '
    jobs = YAML.load_file(ARGV[0])["jobs"]
    gate = jobs["all-checks"] or abort "no all-checks job"
    abort "all-checks does not always run" unless gate["if"] == "always()"
    missing = jobs.keys - ["all-checks"] - gate["needs"]
    abort "all-checks does not need: #{missing.join(", ")}" unless missing.empty?
  ' "$WF"
}

verdict() {
  printf '%s' "$1" | bash "$BATS_TEST_DIRNAME/ci-verdict.sh"
}

@test "the verdict passes when every job passed or was skipped after a classification" {
  run verdict '{"changes":{"result":"success"},"linux":{"result":"success"},"app":{"result":"skipped"}}'
  [ "$status" -eq 0 ]
}

@test "a failed or cancelled job fails the verdict and is named" {
  run verdict '{"changes":{"result":"success"},"linux":{"result":"failure"},"app":{"result":"skipped"}}'
  [ "$status" -eq 1 ]
  [[ "$output" == *"not passed: linux (failure)"* ]] || false
  run verdict '{"changes":{"result":"success"},"macos":{"result":"cancelled"}}'
  [ "$status" -eq 1 ]
  [[ "$output" == *"macos (cancelled)"* ]] || false
}

@test "skipped jobs are no pass without a successful classification" {
  run verdict '{"changes":{"result":"failure"},"linux":{"result":"skipped"}}'
  [ "$status" -eq 1 ]
  run verdict '{"changes":{"result":"skipped"},"linux":{"result":"skipped"}}'
  [ "$status" -eq 1 ]
  run verdict '{"linux":{"result":"success"}}'
  [ "$status" -eq 1 ]
  run verdict ''
  [ "$status" -eq 1 ]
}

# A lane that names a file which is gone fails every docs or prose pull request.
@test "the docs and skills contracts name only files that exist, and share theirs once" {
  for lane in run-docs-contract.sh run-skills-contract.sh; do
    while IFS= read -r file; do
      [ -e "$BATS_TEST_DIRNAME/../$file" ] || { echo "$lane names $file, which does not exist"; return 1; }
    done < <(grep -o 'tests/[A-Za-z0-9._/-]*' "$BATS_TEST_DIRNAME/$lane" | grep -v '^tests/run-')
  done
  grep -q -- '--skip-shared' "$BATS_TEST_DIRNAME/run-skills-contract.sh"
  grep -q -- '--skip-shared' "$WF"
}

@test "every host manifest Release Please bumps is release metadata, not the suite" {
  run flags "$(sed -n 's/.*"path": "\(plugins\/nightshift\/[^"]*plugin\.json\)".*/\1/p' \
    "$BATS_TEST_DIRNAME/../release-please-plugin-config.json")"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=false'
  printf '%s\n' "$output" | grep -qx 'validate=true'
}

# A git repository with one commit, and gh answering the artifact lookup from $GH_ANSWER.
tested_tree_site() {
  git init -q "$BATS_TEST_TMPDIR/repo"
  git -C "$BATS_TEST_TMPDIR/repo" -c user.name=t -c user.email=t@example.invalid \
    commit -q --allow-empty -m one
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  cat >"$BATS_TEST_TMPDIR/bin/gh" <<'GH'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$BATS_TEST_TMPDIR/gh-calls"
[ "$GH_ANSWER" = fail ] && exit 1
printf '%s\n' "$GH_ANSWER"
GH
  chmod +x "$BATS_TEST_TMPDIR/bin/gh"
  TREE="$(git -C "$BATS_TEST_TMPDIR/repo" rev-parse 'HEAD^{tree}')"
}

seen_with() {
  (cd "$BATS_TEST_TMPDIR/repo" && GH_ANSWER="$1" GITHUB_REPOSITORY=owner/nightshift \
    PATH="$BATS_TEST_TMPDIR/bin:$PATH" bash "$BATS_TEST_DIRNAME/tested-tree.sh" seen HEAD)
}

@test "a tested-tree record is named after the commit's tree" {
  tested_tree_site
  run bash -c "cd '$BATS_TEST_TMPDIR/repo' && bash '$BATS_TEST_DIRNAME/tested-tree.sh' name HEAD"
  [ "$status" -eq 0 ]
  [ "$output" = "tested-tree-$TREE" ]
}

@test "a live record marks the tree tested and the lookup names it" {
  tested_tree_site
  run seen_with 1
  [ "$status" -eq 0 ]
  grep -qF "repos/owner/nightshift/actions/artifacts?name=tested-tree-$TREE" "$BATS_TEST_TMPDIR/gh-calls"
}

@test "no live record leaves the tree untested" {
  tested_tree_site
  run seen_with 0
  [ "$status" -eq 1 ]
}

@test "a failed lookup or a missing commit is an error, not an untested tree" {
  tested_tree_site
  run seen_with fail
  [ "$status" -eq 2 ]
  [[ "$output" == *"looking up tested-tree-$TREE in owner/nightshift failed"* ]] || false
  run bash -c "cd '$BATS_TEST_TMPDIR/repo' && bash '$BATS_TEST_DIRNAME/tested-tree.sh' seen 0123456789abcdef0123456789abcdef01234567"
  [ "$status" -eq 2 ]
  [[ "$output" == *"is not in this checkout"* ]] || false
}
