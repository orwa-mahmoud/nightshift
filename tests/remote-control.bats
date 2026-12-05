#!/usr/bin/env bats
# ns remote-control: reads, and on --on sets, remoteControlAtStartup in the owner's Claude Code
# user settings, keeping every other byte and leaving a file it cannot read as it was.

load helpers

RC="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/remote-control.sh"

setup() {
  CFG="$BATS_TEST_TMPDIR/config"
  mkdir -p "$CFG"
  export CLAUDE_CONFIG_DIR="$CFG"
}

settings() { printf "$1" >"$CFG/settings.json"; }

@test "remote-control reads the setting without changing the file" {
  settings '{"theme": "dark"}\n'
  run "$RC"
  [ "$status" -eq 0 ]
  [ "$output" = "ok remote-control off $CFG/settings.json" ]
  [ "$(cat "$CFG/settings.json")" = '{"theme": "dark"}' ]
  settings '{"remoteControlAtStartup": true}\n'
  run "$RC"
  [ "$output" = "ok remote-control on $CFG/settings.json" ]
}

@test "remote-control --on adds the key first and keeps the rest of the file" {
  settings '{\n  "theme": "dark",\n  "model": "opus"\n}\n'
  run "$RC" --on
  [ "$status" -eq 0 ]
  [[ "$output" == "ok remote-control set in $CFG/settings.json"* ]] || false
  [ "$(cat "$CFG/settings.json")" = "$(printf '{\n  "remoteControlAtStartup": true,\n  "theme": "dark",\n  "model": "opus"\n}')" ]
}

@test "remote-control --on flips a false in place and nothing else" {
  settings '{"a": 1, "remoteControlAtStartup" : false, "b": "false"}\n'
  run "$RC" --on
  [ "$status" -eq 0 ]
  [ "$(cat "$CFG/settings.json")" = '{"a": 1, "remoteControlAtStartup" : true, "b": "false"}' ]
}

@test "remote-control --on fills an empty object and creates a missing file" {
  settings '{}\n'
  run "$RC" --on
  [ "$status" -eq 0 ]
  [ "$(cat "$CFG/settings.json")" = "$(printf '{\n  "remoteControlAtStartup": true\n}')" ]
  rm -f "$CFG/settings.json"
  run "$RC" --on
  [ "$status" -eq 0 ]
  [ "$(cat "$CFG/settings.json")" = "$(printf '{\n  "remoteControlAtStartup": true\n}')" ]
}

@test "remote-control --on is a no-op when the setting is already on" {
  settings '{"remoteControlAtStartup": true}\n'
  run "$RC" --on
  [ "$status" -eq 0 ]
  [ "$output" = "ok remote-control on $CFG/settings.json" ]
  [ "$(cat "$CFG/settings.json")" = '{"remoteControlAtStartup": true}' ]
}

@test "remote-control --on leaves a file it cannot use as it was, and names the toggle" {
  for text in '{"a":\n' '[1]\n' '{"remoteControlAtStartup": "yes"}\n'; do
    settings "$text"
    before="$(cat "$CFG/settings.json")"
    run "$RC" --on
    [ "$status" -eq 2 ]
    [[ "${lines[0]}" == 'refuse remote-control '* ]] || false
    [[ "${lines[1]}" == *'Enable Remote Control for all sessions'* ]] || false
    [ "$(cat "$CFG/settings.json")" = "$before" ]
  done
}

@test "remote-control --on writes through a linked settings file" {
  mkdir -p "$BATS_TEST_TMPDIR/real"
  printf '{"x": 1}\n' >"$BATS_TEST_TMPDIR/real/settings.json"
  ln -s "$BATS_TEST_TMPDIR/real/settings.json" "$CFG/settings.json"
  run "$RC" --on
  [ "$status" -eq 0 ]
  [ -L "$CFG/settings.json" ]
  grep -q '"remoteControlAtStartup": true' "$BATS_TEST_TMPDIR/real/settings.json"
}
