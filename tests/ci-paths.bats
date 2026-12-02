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
  run flags $'CHANGELOG.md\n.release-please-manifest.json\nrelease-please-config.json'
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'suite=false'
  printf '%s\n' "$output" | grep -qx 'validate=true'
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

@test "the workflow can read a fork pull request and a failed classification fails the required jobs" {
  grep -q 'pull-requests: read' "$WF"
  for job in shellcheck bats bats-macos windows-native validate; do
    awk -v job="$job" '
      $0 ~ "^  " job ":" { on = 1 }
      on && /^  [a-z]/ && $0 !~ "^  " job ":" { exit }
      on && /Require a successful change classification/ { found = 1 }
      on && /always\(\) && !cancelled\(\)/ { armed = 1 }
      END { exit !(found && armed) }
    ' "$WF" || { echo "$job does not fail closed"; return 1; }
  done
}

@test "docs and skills contracts share the two overlapping files" {
  grep -q 'doc-refs.bats' "$BATS_TEST_DIRNAME/run-docs-contract.sh"
  grep -q 'skill-refs.bats' "$BATS_TEST_DIRNAME/run-docs-contract.sh"
  grep -q -- '--skip-shared' "$BATS_TEST_DIRNAME/run-skills-contract.sh"
  grep -q 'doc-refs.bats' "$BATS_TEST_DIRNAME/run-skills-contract.sh"
  grep -q -- '--skip-shared' "$WF"
}

@test "every host manifest Release Please bumps is release metadata, not the suite" {
  run flags "$(sed -n 's/.*"path": "\(plugins\/nightshift\/[^"]*plugin\.json\)".*/\1/p' \
    "$BATS_TEST_DIRNAME/../release-please-config.json")"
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
