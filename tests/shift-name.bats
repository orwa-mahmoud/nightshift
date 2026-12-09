#!/usr/bin/env bats
# A shift's name is read from its punch list's title, which may sit below an opening note.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
RUNTIME="$PLUGIN/runtime"
LOGIC="$BATS_TEST_DIRNAME/windows/shift-name-logic.ps1"

setup() {
  dir="$(mktemp -d)"
  # shellcheck source=plugins/nightshift/lib/lib.sh
  source "$LIB"
}

teardown() {
  rm -rf "$dir"
}

# noted_site — a repository whose site holds one plan that opens with a private note above its title.
noted_site() {
  local r="$BATS_TEST_TMPDIR/site"
  git init -q -b main "$r"
  git -C "$r" config user.email dev@example.com
  git -C "$r" config user.name tester
  printf 'app\n' >"$r/app.txt"
  mkdir -p "$r/.nightshift/staging/plans" "$r/.nightshift/runs" "$r/.nightshift/run"
  printf '3\n' >"$r/.nightshift/state-version"
  cp "$RULES_TEMPLATE" "$r/.nightshift/rules.json"
  printf '%s\n' "$(cd -P "$r" && pwd)" >"$r/.nightshift/run/work-target"
  printf 'repository\n' >"$r/.nightshift/run/work-mode"
  printf '> **Private.** Keep this plan local.\n\n# Punch List — Noted plan\n\n## Contract\n\n- Work in the run.\n\n## Gates\n\n## Items\n\n- [ ] **1. One thing.**\n  - Verify: true\n' \
    >"$r/.nightshift/staging/plans/noted-plan.md"
  git -C "$r" add -A
  git -C "$r" commit -q -m site
  printf '%s' "$r"
}

start_noted() { # <site>
  (cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
    bash "$RUNTIME/start-run.sh" --project "$1" --plan "Noted plan" --host claude 2>&1)
}

@test "the title on the first line names the shift" {
  printf '# Punch List — Archive follow-ups\n\n## Items\n' >"$dir/list.md"
  [ "$(ns_shift_name "$dir/list.md")" = "Archive follow-ups" ]
}

@test "a note, a comment and blank lines before the title are passed over" {
  printf '> **Private.** Never commit this plan.\n> Keep it local.\n\n<!--\nkept for tools\n-->\n# Punch List - A local UI\n' >"$dir/list.md"
  [ "$(ns_shift_name "$dir/list.md")" = "A local UI" ]
}

@test "a first line that is neither a note nor the title names nothing" {
  printf 'Some text first.\n# Punch List — Late title\n' >"$dir/list.md"
  [ -z "$(ns_shift_name "$dir/list.md")" ]
}

@test "start-run names and resumes a plan whose title sits below a note" {
  site="$(noted_site)"
  run start_noted "$site"
  [[ "$output" == *"ok run "*"noted-plan"* ]] || false
  run start_noted "$site"
  [[ "$output" != *"already holds another punch list"* ]] || false
  [[ "$output" == *"noted-plan"* ]] || false
}

@test "Windows shift name logic passes when pwsh is present" {
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$LOGIC"
  [ "$status" -eq 0 ]
}
