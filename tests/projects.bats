#!/usr/bin/env bats
# The person's project list: one absolute path per line in the per-user folder.
# Setup and a shift each add their project once. A missing path stays listed.

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"
PROJECTS="$PLUGIN/runtime/projects.sh"
PS_PROJECTS="$PLUGIN/runtime/windows/projects.ps1"
SCAFFOLD="$PLUGIN/runtime/scaffold.sh"
LIB="$PLUGIN/lib/projects.sh"

setup() {
  export XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/xdg"
  export APPDATA="$BATS_TEST_TMPDIR/appdata"
  export HOME="$BATS_TEST_TMPDIR/home"
  mkdir -p "$XDG_CONFIG_HOME" "$APPDATA" "$HOME"
}

ps_ready() {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
}

canon() { (cd -P -- "$1" && pwd); }

list_file() { printf '%s/nightshift/projects.md' "$XDG_CONFIG_HOME"; }

ws() {
  local p="$BATS_TEST_TMPDIR/$1"
  mkdir -p "$p/.nightshift"
  printf '%s' "$p"
}

@test "the list file is the XDG config directory, else ~/.config, and Application Data on Windows" {
  # shellcheck disable=SC1090
  . "$LIB"
  [ "$(XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/xdg-a" HOME=/unused ns_projects_file_for Darwin)" = "$BATS_TEST_TMPDIR/xdg-a/nightshift/projects.md" ]
  [ "$(XDG_CONFIG_HOME="$BATS_TEST_TMPDIR/xdg-a" HOME=/unused ns_projects_file_for Linux)" = "$BATS_TEST_TMPDIR/xdg-a/nightshift/projects.md" ]
  [ "$(XDG_CONFIG_HOME= HOME="$BATS_TEST_TMPDIR/home-a" ns_projects_file_for Darwin)" = "$BATS_TEST_TMPDIR/home-a/.config/nightshift/projects.md" ]
  [ "$(XDG_CONFIG_HOME= HOME="$BATS_TEST_TMPDIR/home-a" ns_projects_file_for Linux)" = "$BATS_TEST_TMPDIR/home-a/.config/nightshift/projects.md" ]
  [ "$(APPDATA='C:\Users\ada\AppData\Roaming' ns_projects_file_for MINGW64_NT-10.0)" = 'C:\Users\ada\AppData\Roaming\nightshift\projects.md' ]
  [ "$(APPDATA='C:\Users\ada\AppData\Roaming\' ns_projects_file_for MSYS_NT-10.0)" = 'C:\Users\ada\AppData\Roaming\nightshift\projects.md' ]
}

@test "a temporary workspace is recorded only when the list itself is temporary" {
  # shellcheck disable=SC1090
  . "$LIB"
  run ns_projects_auto /tmp/fixture /Users/ada/.config/nightshift/projects.md
  [ "$status" -eq 1 ]
  run ns_projects_auto /var/folders/xx/T/fixture /Users/ada/.config/nightshift/projects.md
  [ "$status" -eq 1 ]
  run ns_projects_auto /tmp/fixture /tmp/xdg/nightshift/projects.md
  [ "$status" -eq 0 ]
  run ns_projects_auto /Users/ada/proj /Users/ada/.config/nightshift/projects.md
  [ "$status" -eq 0 ]
}

@test "setup records the project once, and a second setup does not add it again" {
  p="$(ws setup-once)"
  run bash "$SCAFFOLD" --project "$p"
  [ "$status" -eq 0 ]
  ! printf '%s\n' "$output" | grep -q '^added' || false
  c="$(canon "$p")"
  [ "$(cat "$(list_file)")" = "$c" ]
  run bash "$SCAFFOLD" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(cat "$(list_file)")" = "$c" ]
  # A named extra file is not setup, and does not record a different folder.
  other="$(ws setup-other)"
  run bash "$SCAFFOLD" --project "$other" work-orders
  [ "$status" -eq 0 ]
  [ "$(cat "$(list_file)")" = "$c" ]
}

@test "a shift records its project once, and setup does not add that project again" {
  p="$(ws shift-once)"
  c="$(canon "$p")"
  run bash "$PROJECTS" --project "$p" add
  [ "$status" -eq 0 ]
  [ "$output" = "added	$c" ]
  run bash "$PROJECTS" --project "$p" add
  [ "$status" -eq 0 ]
  [ "$output" = "already	$c" ]
  [ "$(grep -c . "$(list_file)")" -eq 1 ]
  run bash "$SCAFFOLD" --project "$p"
  [ "$status" -eq 0 ]
  [ "$(cat "$(list_file)")" = "$c" ]
}

@test "add accepts a relative path and a trailing slash, and lists, and remove drops it" {
  parent="$BATS_TEST_TMPDIR/rel"
  mkdir -p "$parent/leaf"
  c="$(canon "$parent/leaf")"
  run bash -c 'cd "$1" && bash "$2" add leaf/' _ "$parent" "$PROJECTS"
  [ "$status" -eq 0 ]
  [ "$output" = "added	$c" ]
  run bash "$PROJECTS" add "$parent/leaf"
  [ "$status" -eq 0 ]
  [ "$output" = "already	$c" ]
  run bash "$PROJECTS" list
  [ "$status" -eq 0 ]
  [ "$output" = "$c" ]
  run bash "$PROJECTS" remove "$c"
  [ "$status" -eq 0 ]
  [ "$output" = "removed	$c" ]
  [ ! -e "$(list_file)" ]
  run bash "$PROJECTS" list
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "a deleted folder stays listed as missing until it is removed" {
  p="$(ws gone)"
  c="$(canon "$p")"
  run bash "$PROJECTS" add "$p"
  [ "$status" -eq 0 ]
  rm -rf "$p"
  run bash "$PROJECTS" list
  [ "$status" -eq 0 ]
  [ "$output" = "$c	missing" ]
  [ "$(cat "$(list_file)")" = "$c" ]
  run bash "$PROJECTS" remove "$c"
  [ "$status" -eq 0 ]
  [ "$output" = "removed	$c" ]
}

@test "a note in the list is kept, and a repeated path is one project" {
  p="$(ws noted)"
  c="$(canon "$p")"
  mkdir -p "$(dirname "$(list_file)")"
  printf '# kept\n\n%s\n%s\n' "$c" "$c" >"$(list_file)"
  q="$(ws noted-two)"
  d="$(canon "$q")"
  run bash "$PROJECTS" add "$q"
  [ "$status" -eq 0 ]
  [ "$output" = "added	$d" ]
  got="$(cat "$(list_file)")"
  [ "$got" = "$(printf '# kept\n\n%s\n%s' "$c" "$d")" ]
  run bash "$PROJECTS" list
  [ "$status" -eq 0 ]
  [ "$output" = "$(printf '%s\n%s' "$c" "$d")" ]
}

@test "add refuses a missing path, remove refuses one that is not listed, and a symlink file is refused" {
  run bash "$PROJECTS" add "$BATS_TEST_TMPDIR/no-such-folder"
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'not a folder'
  run bash "$PROJECTS" remove "$BATS_TEST_TMPDIR/no-such-folder"
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'not listed'
  mkdir -p "$(dirname "$(list_file)")"
  printf '/tmp/kept\n' >"$BATS_TEST_TMPDIR/real-list"
  ln -s "$BATS_TEST_TMPDIR/real-list" "$(list_file)"
  p="$(ws link-target)"
  run bash "$PROJECTS" add "$p"
  [ "$status" -eq 2 ]
  printf '%s\n' "$output" | grep -qF 'is a symlink'
  [ "$(cat "$BATS_TEST_TMPDIR/real-list")" = '/tmp/kept' ]
}

@test "two folders that are the same directory are one project" {
  p="$(ws linked)"
  ln -s "$p" "$BATS_TEST_TMPDIR/alias"
  run bash "$PROJECTS" add "$p"
  [ "$status" -eq 0 ]
  run bash "$PROJECTS" add "$BATS_TEST_TMPDIR/alias"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q '^already'
  [ "$(grep -c . "$(list_file)")" -eq 1 ]
}

@test "start, hunt and quality record the project after the shift is bound" {
  for f in start hunt quality; do
    s="$PLUGIN/skills/$f/SKILL.md"
    grep -qF 'runtime/ns" projects add' "$s" || { echo "missing projects add: $f"; return 1; }
    grep -qF 'ns.ps1" projects add' "$s" || { echo "missing Windows projects add: $f"; return 1; }
  done
  grep -qF 'ns_projects_remember' "$SCAFFOLD"
  grep -qF 'bash "$_here/scaffold.sh"' "$PLUGIN/runtime/start-run.sh"
  grep -qF 'Add-NSProjectsRemembered' "$PLUGIN/lib/Nightshift.03.ps1"
  grep -qF 'Get-NSScaffoldKeys @()' "$PLUGIN/runtime/windows/start-run.ps1"
}

# agent_records <claude-cwd> <codex-cwd> <cursor-folder> — what each agent keeps of the folders it ran in.
agent_records() {
  local claude="$HOME/.claude/projects/-one" codex="$HOME/.codex/sessions/2026/12/06" cursor
  mkdir -p "$claude" "$codex"
  printf '{"type":"summary"}\n{"type":"user","cwd":"%s","message":"hi"}\n' "$1" >"$claude/a.jsonl"
  printf '{"type":"session_meta","payload":{"cwd":"%s"}}\n{"type":"event"}\n' "$2" >"$codex/rollout-1.jsonl"
  # shellcheck disable=SC1090
  cursor="$(. "$LIB"; ns_projects_cursor_storage_for "$(uname -s)")/abc"
  mkdir -p "$cursor"
  printf '{\n  "folder": "file://%s"\n}\n' "$(printf '%s' "$3" | sed 's/ /%20/g')" >"$cursor/workspace.json"
}

@test "found names the workspaces the agents worked in, never one only its workers ran in, and import adds them once" {
  one="$(ws one)"
  mkdir -p "$one/repo/src"
  two="$(ws two)"
  three="$(ws 'three spaced')"
  four="$(ws four)"
  linked="$BATS_TEST_TMPDIR/linked-repo"
  mkdir -p "$linked" "$BATS_TEST_TMPDIR/plain"
  printf '%s\n' "$four" >"$linked/.nightshift-link"
  agent_records "$one/repo/src" "$two" "$three"
  # A shift's own worker in a worktree is not the person working there.
  worker="$(ws worker-only)"
  mkdir -p "$HOME/.claude/projects/-worker"
  printf '{"type":"user","cwd":"%s"}\n' "$worker/.nightshift/worktrees/abc" >"$HOME/.claude/projects/-worker/w.jsonl"
  mkdir -p "$HOME/.claude/projects/-linked"
  printf '{"type":"user","cwd":"%s"}\n' "$linked" >"$HOME/.claude/projects/-linked/b.jsonl"
  mkdir -p "$HOME/.claude/projects/-plain"
  printf '{"type":"user","cwd":"%s"}\n' "$BATS_TEST_TMPDIR/plain" >"$HOME/.claude/projects/-plain/c.jsonl"
  bash "$PROJECTS" add "$four" >/dev/null
  run bash "$PROJECTS" found
  [ "$status" -eq 0 ]
  [ "$output" = "$(canon "$one")"$'\n'"$(canon "$three")"$'\n'"$(canon "$two")" ] || { echo "$output"; return 1; }
  run bash "$PROJECTS" import
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | grep -c '^added	')" -eq 3 ]
  run bash "$PROJECTS" found
  [ "$status" -eq 0 ] && [ -z "$output" ]
  [ "$(bash "$PROJECTS" list | wc -l | tr -d ' ')" -eq 4 ]
  run bash "$PROJECTS" found "$one"
  [ "$status" -eq 1 ]
  [ "$output" = 'projects: found takes no folder' ]
}

@test "the PowerShell runtime finds the same workspaces" {
  ps_ready
  one="$(ws one)"
  two="$(ws two)"
  three="$(ws 'three spaced')"
  agent_records "$one" "$two" "$three"
  mkdir -p "$HOME/.claude/projects/-worker"
  printf '{"type":"user","cwd":"%s"}\n' "$(ws worker-only)/.nightshift/worktrees/abc" >"$HOME/.claude/projects/-worker/w.jsonl"
  [ "$(pwsh -NoProfile -File "$PS_PROJECTS" found)" = "$(bash "$PROJECTS" found)" ]
  [ -n "$(bash "$PROJECTS" found)" ]
}

@test "the PowerShell runtime lists, adds and removes the same file" {
  ps_ready
  cfg="$BATS_TEST_TMPDIR/shared"
  mkdir -p "$cfg"
  p="$(ws ps-one)"
  q="$(ws ps-two)"
  c="$(canon "$p")"
  d="$(canon "$q")"
  run env XDG_CONFIG_HOME="$cfg" APPDATA="$cfg" bash "$PROJECTS" add "$p"
  [ "$status" -eq 0 ]
  [ "$output" = "added	$c" ]
  run env XDG_CONFIG_HOME="$cfg" APPDATA="$cfg" pwsh -NoProfile -NonInteractive -File "$PS_PROJECTS" add "$q"
  [ "$status" -eq 0 ]
  [ "$output" = "added	$d" ]
  run env XDG_CONFIG_HOME="$cfg" APPDATA="$cfg" pwsh -NoProfile -NonInteractive -File "$PS_PROJECTS" add "$p"
  [ "$status" -eq 0 ]
  [ "$output" = "already	$c" ]
  [ "$(grep -c . "$cfg/nightshift/projects.md")" -eq 2 ]
  rm -rf "$q"
  run env APPDATA="$cfg" pwsh -NoProfile -NonInteractive -File "$PS_PROJECTS" list
  [ "$status" -eq 0 ]
  [ "$output" = "$(printf '%s\n%s\tmissing' "$c" "$d")" ]
  run env APPDATA="$cfg" pwsh -NoProfile -NonInteractive -File "$PS_PROJECTS" remove "$d"
  [ "$status" -eq 0 ]
  [ "$output" = "removed	$d" ]
  run env APPDATA="$cfg" pwsh -NoProfile -NonInteractive -File "$PS_PROJECTS" -Project "$p"
  [ "$status" -eq 0 ]
  [ "$output" = "$c" ]
}
