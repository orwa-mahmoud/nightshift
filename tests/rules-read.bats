#!/usr/bin/env bats
# Strict-subset reader for rules.json — no jq or python3 on the arm/deny path.

bats_require_minimum_version 1.5.0

load helpers

ROOT="$BATS_TEST_DIRNAME/.."
LIB="$ROOT/plugins/nightshift/lib/lib.sh"
TEMPLATE="$ROOT/plugins/nightshift/config/nightshift-rules-template.json"
START="$ROOT/plugins/nightshift/skills/start/SKILL.md"
DOCTOR="$ROOT/plugins/nightshift/runtime/doctor.sh"
STATUS="$ROOT/plugins/nightshift/runtime/status.sh"
HOOKS="$ROOT/plugins/nightshift/hooks"

no_json_bin() {
  build_toolset_bin "$1" bash sh sed tr sort grep cut awk cat mktemp uname date \
    rm mv cp ln printf head tail wc find test dirname basename cksum env true false
}

@test "the shipped template is the accepted shape" {
  run bash -c '. "$1"; ns_rules_load "$2" && rule "$3" watchMinutes "" && printf x' \
    _ "$LIB" "$TEMPLATE" "$(dirname "$TEMPLATE")/../.."
  # rule() wants workspace/.nightshift/rules.json — load the template path directly.
  run bash -c '. "$1"; ns_rules_load "$2" && ns_rules_get "$2" watchMinutes' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = 10 ]
  run bash -c '. "$1"; ns_rules_load "$2" && ns_rules_get "$2" receiptsAutoCommit' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = false ]
  run bash -c '. "$1"; ns_rules_tool_state "$2" AskUserQuestion' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = deny ]
}

@test "comments, trailing commas, unknown types, and unexpected nesting fail closed" {
  dir="$BATS_TEST_TMPDIR/bad"
  mkdir -p "$dir"
  printf '{ "watchMinutes": 10, }\n' >"$dir/trailing.json"
  printf '{ "watchMinutes": 10 }\n// comment\n' >"$dir/comment.json"
  printf '{ "watchMinutes": null }\n' >"$dir/null.json"
  printf '{ "watchMinutes": 1.5 }\n' >"$dir/float.json"
  printf '{ "elevation": { "sudo": "deny" } }\n' >"$dir/nest.json"
  printf '{not json\n' >"$dir/broken.json"

  reject() {
    run bash -c '. "$1"; ns_rules_load "$2" && exit 0; printf "%s\n" "$NS_RULES_ERR"; exit 1' \
      _ "$LIB" "$1"
  }
  reject "$dir/trailing.json"
  [ "$status" -eq 1 ]
  [ "$output" = "trailing comma" ]

  reject "$dir/comment.json"
  [ "$status" -eq 1 ]
  [ "$output" = comment ]

  reject "$dir/null.json"
  [ "$status" -eq 1 ]
  [ "$output" = "unknown type" ]

  reject "$dir/float.json"
  [ "$status" -eq 1 ]
  [ "$output" = "unknown type" ]

  reject "$dir/nest.json"
  [ "$status" -eq 1 ]
  [ "$output" = "unexpected nesting" ]

  reject "$dir/broken.json"
  [ "$status" -eq 1 ]
  [ "$output" = "not a JSON object" ]
}

@test "Start can resolve rules and hardhat can deny sudo without jq or python3" {
  p="$(new_guarded_project rules-nojq)"
  punch_open "$p"
  bin="$(no_json_bin rules-nojq-bin)"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash -c '. "$1"; ns_policy_resolve_table "$2"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'watchMinutes=10 (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'elevation.sudo=deny (rules, permanent)'
  printf '%s\n' "$output" | grep -qxF 'verificationLevel=none (built-in, -)'
  if printf '%s\n' "$output" | grep -qF 'jq or python3'; then
    return 1
  fi

  out="$(jq -nc --arg c 'sudo id' '{tool_name:"Bash",tool_input:{command:$c}}' |
    env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
      CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude hardhat)"
  is_deny "$out"
  printf '%s' "$out" | grep -qF "needs allowance: sudo"
  if printf '%s' "$out" | grep -qF 'jq or python3'; then
    return 1
  fi
}

@test "malformed rules refuse to arm with a named reason" {
  p="$(new_project rules-malformed)"
  printf '{ "watchMinutes": 10, }\n' >"$p/.nightshift/rules.json"
  bin="$(no_json_bin rules-malformed-bin)"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash -c '. "$1"; ns_rules_check "$2"' _ "$LIB" "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "trailing comma" ]

  # The preflight calls the reader and refuses on what it says, so the reason the owner reads is
  # the reason the reader gave — not a paraphrase in a skill.
  PRE="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/start-preflight.sh"
  EXPLAIN="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/preflight-explain.txt"
  grep -qF 'ns_rules_check' "$PRE"
  grep -qF 'rules.json is not the accepted shape' "$PRE"
  grep -qF 'fix that named reason' "$PRE"
  grep -qF 'a shift does not arm on a policy nobody can read' "$EXPLAIN"
  # Reading a policy never asks for a parser: the rule is stated once, on the verdict. The single
  # place a parser is offered is the repair for a host with no text environment at all, which is
  # not this verdict and not a policy question.
  grep -qF 'Never install jq or python3 for any of this' "$EXPLAIN"
  if grep -qF 'install jq or python3' "$START"; then
    echo 'the skill asks for a parser'
    return 1
  fi
  grep -qF 'restore a POSIX text environment, or install jq or python3' "$PRE"
  if grep -qiE '\bawk\b' "$START"; then
    return 1
  fi
}

# A shift that has already read its rules keeps that copy when the file breaks. Start still
# names the live fault and does not arm on the copy.
@test "a broken rules file during a shift keeps the last rules that read" {
  p="$(new_guarded_project rules-last-good)"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/runs/alpha/run" "$p/.nightshift/runs/alpha/inbox"
  printf '## Items\n- [ ] **1. first.**\n' >"$p/.nightshift/runs/alpha/punch-list.md"
  : >"$p/.nightshift/runs/alpha/run/.shift-armed"
  cp "$p/.nightshift/rules.json" "$p/.nightshift/rules-good.json"
  copy="$p/.nightshift/runs/alpha/run/last-rules.json"
  log="$p/.nightshift/runs/alpha/run/shift-log.md"
  lot="$p/.nightshift/runs/alpha/inbox/parking-lot.md"

  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json" && ns_rules_get "$2/.nightshift/rules.json" watchMinutes' \
    _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 10 ]
  [ -f "$copy" ]
  stamp="$(cksum <"$copy")"
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$(cksum <"$copy")" = "$stamp" ]

  jq '.elevation.daemons.pattern = "(unclosed"' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.new"
  mv "$p/.nightshift/rules.new" "$p/.nightshift/rules.json"
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_check "$2"' _ "$LIB" "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "elevation.daemons.pattern is not a valid extended regular expression" ]
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json" && ns_rules_get "$2/.nightshift/rules.json" watchMinutes' \
    _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 10 ]
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_get "$2/.nightshift/rules.json" elevation' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  if printf '%s' "$output" | grep -q '(unclosed'; then
    echo "the broken pattern replaced the last good rules"
    return 1
  fi
  [ "$(grep -cF 'keeps the last rules that read correctly' "$log")" -eq 1 ]
  [ "$(grep -cF 'rules.json broke' "$lot")" -eq 1 ]
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json"' _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$(grep -cF 'keeps the last rules that read correctly' "$log")" -eq 1 ]
  [ "$(grep -cF 'rules.json broke' "$lot")" -eq 1 ]

  run hardhat_bash "$p" "git status"
  is_allow
  run hardhat_bash "$p" "sudo id"
  is_deny "$output"
  printf '%s' "$output" | grep -qF "needs allowance: sudo"

  jq '.watchMinutes = 4' "$p/.nightshift/rules-good.json" >"$p/.nightshift/rules.json"
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json" && ns_rules_get "$2/.nightshift/rules.json" watchMinutes' \
    _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 4 ]
  [ ! -e "$p/.nightshift/runs/alpha/run/last-rules-noted" ]

  printf '{ "watchMinutes": 10, }\n' >"$p/.nightshift/rules.json"
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_check "$2"' _ "$LIB" "$p"
  [ "$status" -eq 1 ]
  [ "$output" = "trailing comma" ]
  run bash -c '. "$1"; NIGHTSHIFT_RUN=alpha ns_rules_load "$2/.nightshift/rules.json" && ns_rules_get "$2/.nightshift/rules.json" watchMinutes' \
    _ "$LIB" "$p"
  [ "$status" -eq 0 ]
  [ "$output" = 4 ]
  [ "$(grep -cF 'keeps the last rules that read correctly' "$log")" -eq 2 ]
  [ "$(grep -cF 'rules.json broke' "$lot")" -eq 2 ]
}

@test "Doctor and Status never ask to install jq or python3" {
  if grep -qF 'install jq or python3' "$DOCTOR"; then
    return 1
  fi
  if grep -qF 'jq or python3 required' "$STATUS"; then
    return 1
  fi
  p="$(new_project rules-doctor)"
  punch_open "$p"
  bin="$(no_json_bin rules-doctor-bin)"
  run env -i PATH="$bin" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
    bash "$DOCTOR" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s' "$output" | grep -q 'rules.json is a JSON object'
  printf '%s' "$output" | grep -qF 'watchMinutes=10 (rules, permanent)'
  if printf '%s' "$output" | grep -qF 'jq or python3'; then
    return 1
  fi
}

@test "the reader agrees on the default awk and on gawk when present" {
  p="$(new_project rules-awk)"
  cp "$TEMPLATE" "$p/.nightshift/rules.json"
  def="$(bash -c '. "$1"; ns_rules_facts "$2/.nightshift/rules.json"' _ "$LIB" "$p")"
  [ -n "$def" ]
  printf '%s\n' "$def" | grep -q $'^r\twatchMinutes\t1\t10$'
  if command -v gawk >/dev/null 2>&1; then
    gawk_out="$(env NS_RULES_AWK=gawk bash -c '. "$1"; ns_rules_facts "$2/.nightshift/rules.json"' _ "$LIB" "$p")"
    [ "$def" = "$gawk_out" ]
    env NS_RULES_AWK=gawk bash -c '
      . "$1"
      printf "{ \"watchMinutes\": 10, }\n" >"$2/bad.json"
      ns_rules_load "$2/bad.json"
      printf "%s\n" "$NS_RULES_ERR"
    ' _ "$LIB" "$BATS_TEST_TMPDIR" | grep -qxF 'trailing comma'
  fi
}

# The three settings blocks are one level of named values: a string, an integer, a bool, a null,
# or a string array. The reader carries every one of them, because a field it quietly skipped
# would read as a setting the owner never wrote.
@test "the settings blocks read back exactly as written" {
  run bash -c '. "$1"; ns_rules_get "$2" shift' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = '{"verificationProfile":"fast","hours":null,"itemBudget":"","execution":"run-direct","toolingPolicy":"auto-add","isolation":"none","prepare":"","copyIn":[],"worktreeRoot":".nightshift/worktrees"}' ]
  run bash -c '. "$1"; ns_rules_get "$2" handoff' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = '{"enabled":true,"view":"owner","language":"auto","detail":"concise","sections":[],"templatePath":""}' ]
  run bash -c '. "$1"; ns_rules_get "$2" archive' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ "$output" = '{"automatic":false,"root":"archive","layout":"date","templatePath":"","historyTemplatePath":""}' ]
}

@test "one field of a settings block reads on its own" {
  run bash -c '. "$1"; ns_rules_get_in "$2" shift verificationProfile' _ "$LIB" "$TEMPLATE"
  [ "$output" = fast ]
  run bash -c '. "$1"; ns_rules_get_in "$2" shift hours' _ "$LIB" "$TEMPLATE"
  [ "$output" = null ]
  run bash -c '. "$1"; ns_rules_get_in "$2" handoff enabled' _ "$LIB" "$TEMPLATE"
  [ "$output" = true ]
  run bash -c '. "$1"; ns_rules_get_in "$2" handoff sections' _ "$LIB" "$TEMPLATE"
  [ "$output" = '[]' ]
  run bash -c '. "$1"; ns_rules_get_in "$2" archive root' _ "$LIB" "$TEMPLATE"
  [ "$output" = archive ]
  # A field nobody wrote reads as nothing, never as a guess.
  run bash -c '. "$1"; ns_rules_get_in "$2" handoff nosuchfield' _ "$LIB" "$TEMPLATE"
  [ "$status" -eq 0 ]
  [ -z "$output" ]
}

@test "a populated section list and an owner value survive the round trip" {
  f="$BATS_TEST_TMPDIR/populated.json"
  printf '%s\n' '{"toolDeny":{"AskUserQuestion":"","request_user_input":"","AskQuestion":""},"shift":{"verificationProfile":"strict","hours":6},"handoff":{"sections":["shift","changed","next"],"language":"de"}}' >"$f"
  run bash -c '. "$1"; ns_rules_get_in "$2" handoff sections' _ "$LIB" "$f"
  [ "$output" = '["shift","changed","next"]' ]
  run bash -c '. "$1"; ns_rules_get_in "$2" shift hours' _ "$LIB" "$f"
  [ "$output" = 6 ]
  run bash -c '. "$1"; ns_rules_get_in "$2" handoff language' _ "$LIB" "$f"
  [ "$output" = de ]
  run bash -c '. "$1"; ns_rules_get "$2" shift' _ "$LIB" "$f"
  [ "$output" = '{"verificationProfile":"strict","hours":6}' ]
}

@test "a settings block still refuses a shape the schema does not describe" {
  d="$BATS_TEST_TMPDIR/deep"
  mkdir -p "$d/.nightshift"
  base='{"toolDeny":{"AskUserQuestion":"","request_user_input":"","AskQuestion":""},'
  printf '%s\n' "$base"'"handoff":{"view":{"nested":"deeper"}}}' >"$d/.nightshift/deep.json"
  run bash -c '. "$1"; ns_rules_load "$2"' _ "$LIB" "$d/.nightshift/deep.json"
  [ "$status" -ne 0 ]
  printf '%s\n' "$base"'"handoff":{"sections":[["nested"]]}}' >"$d/.nightshift/arr.json"
  run bash -c '. "$1"; ns_rules_load "$2"' _ "$LIB" "$d/.nightshift/arr.json"
  [ "$status" -ne 0 ]
  printf '%s\n' "$base"'"shift":{"hours":nul}}' >"$d/.nightshift/nul.json"
  run bash -c '. "$1"; ns_rules_load "$2"' _ "$LIB" "$d/.nightshift/nul.json"
  [ "$status" -ne 0 ]
}

# The native reader has no awk. The same file is accepted or refused on both, and the reason is the
# one this reader prints.
@test "native Windows refuses a settings file for the same reason" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  dir="$BATS_TEST_TMPDIR/winjson"
  mkdir -p "$dir"
  cp "$TEMPLATE" "$dir/template.json"
  printf '{ "watchMinutes": 10, }\n' >"$dir/trailing.json"
  printf '{ "watchMinutes": 10 }\n// comment\n' >"$dir/comment.json"
  printf '{ "a": "\\q" }\n' >"$dir/badstr.json"
  printf '{ "a": [1] }\n' >"$dir/list.json"
  printf '{ "elevation": { "sudo": "deny" } }\n' >"$dir/nest.json"
  printf '{ "shift": { "hours": null }, "handoff": { "sections": ["a"] } }\n' >"$dir/valid.json"
  printf 'template.json\tok\ntrailing.json\ttrailing comma\ncomment.json\tcomment\nbadstr.json\tinvalid string\nlist.json\tunknown type\nnest.json\tunexpected nesting\nvalid.json\tok\n' >"$dir/manifest"

  posix_reason() { # <file>
    bash -c '. "$1"; ns_rules_load "$2" && exit 0; printf "%s" "$NS_RULES_ERR"; exit 1' _ "$LIB" "$1"
  }
  while IFS="$(printf '\t')" read -r name want; do
    [ -n "$name" ] || continue
    if [ "$want" = ok ]; then
      posix_reason "$dir/$name" || { echo "posix refused $name: $(posix_reason "$dir/$name")"; return 1; }
    else
      got="$(posix_reason "$dir/$name" || true)"
      [ "$got" = "$want" ] || { echo "posix $name: expected [$want] got [$got]"; return 1; }
    fi
  done <"$dir/manifest"

  NS_PLUGIN="$ROOT/plugins/nightshift" NS_DIR="$dir" pwsh -NoProfile -NonInteractive -Command '
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue"
    Import-Module (Join-Path $env:NS_PLUGIN "lib/Nightshift.psm1") -Force -DisableNameChecking
    $bad = New-Object System.Collections.Generic.List[string]
    foreach ($line in [IO.File]::ReadAllLines((Join-Path $env:NS_DIR "manifest"))) {
      if ($line.Length -eq 0) { continue }
      $parts = $line.Split("`t")
      $want = $parts[1]
      if ($want -ceq "ok") { $want = "" }
      $got = Get-NSRulesTextProblem (Join-Path $env:NS_DIR $parts[0])
      if ($got -cne $want) { $bad.Add($parts[0] + " want=[" + $want + "] got=[" + $got + "]") }
    }
    if ($bad.Count -gt 0) { $bad | ForEach-Object { Write-Output $_ }; exit 1 }
  '
}
