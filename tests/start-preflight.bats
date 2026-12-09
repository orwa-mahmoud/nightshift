#!/usr/bin/env bats
# The Start skill's one preflight. Every line is a verdict the skill acts on, so the vocabulary
# and the exit code are the contract — not the prose that used to carry these rules.

bats_require_minimum_version 1.5.0

ROOT="$BATS_TEST_DIRNAME/.."
PLUGIN="$ROOT/plugins/nightshift"
PREFLIGHT="$PLUGIN/runtime/start-preflight.sh"
PS1_TWIN="$PLUGIN/runtime/windows/start-preflight.ps1"
# The POSIX helper's verdicts, with the host checks it runs from hosts/<host>.sh.
preflight_verdicts() { cat "$PREFLIGHT" "$PLUGIN"/hosts/*.sh; }
twin_verdicts() { cat "$PS1_TWIN" "$PLUGIN"/hosts/*.ps1; }
START="$PLUGIN/skills/start/SKILL.md"
HOSTS="$PLUGIN/skills/nightshift/references/hosts/"

load helpers

# A fresh site with one open item and no leftovers: nothing to refuse, nothing to repair.
setup_site() { # <name> [punch-body]
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '%s' "${2:-## Items
- [ ] **1. work.**
}" >"$p/.nightshift/punch-list.md"
  printf '%s' "$p"
}

@test "Cursor start says inherit-recorded-scope cannot revive or clock out" {
  p="$(setup_site preflight-cursor-scope)"
  jq '.recovery.launchScope = "inherit-recorded-scope"' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p" --host cursor
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'under inherit-recorded-scope an unattended revival and a watchman clock-out are impossible'
  printf '%s\n' "$output" | grep -qF 'Set recovery.launchScope to host-default'
}

@test "the shipped host-default lets a Cursor start revive and clock out without a scope warning" {
  p="$(setup_site preflight-cursor-default)"
  run bash "$PREFLIGHT" --project "$p" --host cursor
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -qE '^warn recovery'; then
    printf '%s\n' "$output"
    return 1
  fi
}

@test "a Cursor start warns that its question tool reaches no hook, and a Claude start does not" {
  p="$(setup_site preflight-cursor-questions)"
  run bash "$PREFLIGHT" --project "$p" --host cursor
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qE '^warn questions .*never open the question tool during the shift'
  run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -qE '^warn questions'; then
    printf '%s\n' "$output"
    return 1
  fi
}

@test "a clean site arms and every line is a verdict" {
  p="$(setup_site preflight-clean)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qE '^ok host claude$'
  printf '%s\n' "$output" | grep -qE '^ok workspace '
  printf '%s\n' "$output" | grep -qE '^ok work-mode repository$'
  printf '%s\n' "$output" | grep -qE '^ok work-target '
  printf '%s\n' "$output" | grep -qE '^ok rules readable$'
  printf '%s\n' "$output" | grep -qE '^ok punch-list open=1 ticked=0$'
  printf '%s\n' "$output" | grep -qE '^ok deadline none \(finite list'
  printf '%s\n' "$output" | grep -qE '^ok provision none pending$'
  while IFS= read -r line; do
    case "$line" in
      ok\ * | warn\ * | explain\ * | repair\ * | refuse\ *) ;;
      *) echo "not a verdict: $line"; return 1 ;;
    esac
  done < <(printf '%s\n' "$output")
}

@test "Start resumes the only open run, lists only open runs, and leaves a named run alone" {
  p="$(setup_site preflight-named)"
  ns="$p/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/a/run" "$ns/runs/b/run" "$ns/runs/h/run" "$ns/staging"
  printf '## Items\n- [ ] First\n- [ ] Second\n' >"$ns/runs/a/punch-list.md"
  printf '## Items\n- [x] Finished\n' >"$ns/runs/b/punch-list.md"
  printf 'parent=a\nitem=zz\n' >"$ns/runs/h/run/helper"
  : >"$ns/runs/b/run/.ended"
  printf '# Drafting Table\n\n---\n\n- [ ] Staged draft\n' >"$ns/staging/drafting-table.md"

  run bash "$PREFLIGHT" --project "$p" --host codex --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok run a: not armed, 2 open'
  ! printf '%s\n' "$output" | grep -qF 'ok run b:' || false
  ! printf '%s\n' "$output" | grep -qF 'ok run h:' || false
  ! printf '%s\n' "$output" | grep -qF 'refuse run-selection' || false
  printf '%s\n' "$output" | grep -qxF 'ok punch-list open=2 ticked=0'

  mkdir -p "$ns/runs/c/run"
  printf '## Items\n- [ ] Third\n' >"$ns/runs/c/punch-list.md"
  printf 'stopped by owner\n' >"$ns/runs/a/STOP"
  : >"$ns/runs/a/run/.ended"
  run bash "$PREFLIGHT" --project "$p" --host codex
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qxF 'ok run a: stopped, 2 open'
  printf '%s\n' "$output" | grep -qxF 'ok run c: not armed, 1 open'
  ! printf '%s\n' "$output" | grep -qF 'ok run b:' || false
  ! printf '%s\n' "$output" | grep -qF 'ok run h:' || false
  printf '%s\n' "$output" | grep -qF 'refuse run-selection'
  ! printf '%s\n' "$output" | grep -qF 'ok staged' || false
  [ -f "$ns/runs/a/STOP" ]
  [ -f "$ns/runs/a/run/.ended" ]

  run env NIGHTSHIFT_RUN=c bash "$PREFLIGHT" --project "$p" --host codex --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok punch-list open=1 ticked=0'
  ! printf '%s\n' "$output" | grep -qF 'refuse run-selection' || false
  ! printf '%s\n' "$output" | grep -qF 'ok run a:' || false

  run env NIGHTSHIFT_RUN=b bash "$PREFLIGHT" --project "$p" --host codex --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok punch-list open=0 ticked=1'
  ! printf '%s\n' "$output" | grep -qF 'refuse run-selection' || false
  ! printf '%s\n' "$output" | grep -qF 'ok run a:' || false

  run env NIGHTSHIFT_RUN=a bash "$PREFLIGHT" --project "$p" --host codex --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok punch-list open=2 ticked=0'

  printf '## Items\n- [x] Finished\n' >"$ns/runs/a/punch-list.md"
  printf '## Items\n- [x] Finished\n' >"$ns/runs/c/punch-list.md"
  run bash "$PREFLIGHT" --project "$p" --host codex
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok staged orders=0 drafts=1 plans=0'
}

@test "an oversized journal joins the last ended shift's folder, after the log Archive filed there" {
  p="$(setup_site preflight-rotate)"
  log="$(bash -c '. "$1"; ns_layout_path "$2/.nightshift" shift-log' _ "$PLUGIN/lib/lib.sh" "$p")"
  ended="$(bash -c '. "$1"; ns_layout_path "$2/.nightshift" ended' _ "$PLUGIN/lib/lib.sh" "$p")"
  d="$p/.nightshift/archive/2026-09-20"
  mkdir -p "$d"
  printf '1111222233334444\n' >"$d/.shift-id"
  printf '# Shift Log\na filed line\n' >"$d/shift-log.md"
  printf 'shiftId=1111222233334444\narchiveRoot=archive\narchiveLayout=date\nshiftName=\narchiveFolder=2026-09-20\n' >"$ended"
  { printf '# Shift Log\n'; head -c 600000 /dev/zero | tr '\0' 'x'; printf '\n'; } >"$log"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok journal rotated to archive/2026-09-20/shift-log.md'
  [ "$(sed -n 2p "$d/shift-log.md")" = 'a filed line' ]
  [ "$(sed -n 3p "$d/shift-log.md" | tr -d '\n' | wc -c | tr -d ' ')" -eq 600000 ]
  [ "$(cat "$log")" = '# Shift Log' ]
}

@test "a missing site refuses and names the repair" {
  p="$BATS_TEST_TMPDIR/bare"
  mkdir -p "$p"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse workspace no usable .nightshift/'
  printf '%s\n' "$output" | grep -qF 'repair run Nightshift setup in this project'
}

@test "a .nightshift/ holding only hook bookkeeping is not a site, and the repair names link-workspace" {
  p="$BATS_TEST_TMPDIR/bookkeeping-only"
  mkdir -p "$p/.nightshift/run"
  : >"$p/.nightshift/run/pulse"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF "refuse workspace $(cd -P "$p" && pwd) has no Nightshift site"
  printf '%s\n' "$output" | grep -qF 'repair if the shift lives in another folder, link it from here with ns link-workspace'
  ! printf '%s\n' "$output" | grep -qF 'work-target' || false
}

@test "a site with no repository anywhere says so instead of blaming several child repositories" {
  p="$BATS_TEST_TMPDIR/no-repo-site"
  mkdir -p "$p/.nightshift" "$p/notes"
  cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse work-target no Git repository at'
  ! printf '%s\n' "$output" | grep -qF 'several child repositories' || false
}

@test "several child repositories still refuse as ambiguous" {
  p="$BATS_TEST_TMPDIR/two-repo-site"
  mkdir -p "$p/.nightshift" "$p/a" "$p/b"
  cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json"
  git -C "$p/a" init -q
  git -C "$p/b" init -q
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'several child repositories hold one'
}

@test "a clean work target reports a clean tree, and the site's own folder never counts" {
  p="$(setup_site preflight-tree-clean)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qE '^ok tree clean - no uncommitted changes in '
}

@test "uncommitted changes with isolation none warn with their counts, and the shift still arms" {
  p="$(setup_site preflight-tree-dirty)"
  printf 'one\n' >"$p/tracked.txt"
  git -C "$p" add tracked.txt
  git -C "$p" commit -q -m tracked
  printf 'two\n' >>"$p/tracked.txt"
  printf 'new\n' >"$p/untracked.txt"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qE '^warn tree 1 modified and 1 untracked path\(s\) in .* while shift.isolation is none'
  printf '%s\n' "$output" | grep -qF 'set shift.isolation to worktree'
}

@test "a worktree shift gets no tree verdict" {
  p="$(setup_site preflight-tree-worktree)"
  printf 'new\n' >"$p/untracked.txt"
  jq '.shift.isolation = "worktree"' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p" --host claude --dry-run
  ! printf '%s\n' "$output" | grep -qE '^(ok|warn) tree ' || false
}

@test "baselineGates is off by default and Start runs no gate" {
  p="$(setup_site preflight-baseline-off "## Gates

- \`touch $BATS_TEST_TMPDIR/gate-ran\`

## Items
- [ ] **1. work.**
")"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ ! -e "$BATS_TEST_TMPDIR/gate-ran" ]
  ! printf '%s\n' "$output" | grep -qF 'gate-baseline' || false
}

@test "with baselineGates on, each gate runs once in the work target and a red one is recorded, not refused" {
  p="$(setup_site preflight-baseline-on "## Gates

**Item gate** — runs every item:

- \`test -d .nightshift\`
- \`exit 3\`

## Items
- [ ] **1. work.**
")"
  jq '.baselineGates = true' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok gate-baseline green before the shift: test -d .nightshift'
  printf '%s\n' "$output" | grep -qxF 'warn gate-baseline red before the shift (exit 3): exit 3'
  grep -rqF 'gate-baseline: red before the shift (exit 3): exit 3' "$p/.nightshift"
}

@test "a dry run never runs the baseline gates" {
  p="$(setup_site preflight-baseline-dry "## Gates

- \`touch $BATS_TEST_TMPDIR/dry-gate-ran\`

## Items
- [ ] **1. work.**
")"
  jq '.baselineGates = true' "$p/.nightshift/rules.json" >"$p/r.json"
  mv "$p/r.json" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p" --host claude --dry-run
  [ ! -e "$BATS_TEST_TMPDIR/dry-gate-ran" ]
}

@test "an invalid workspace link refuses rather than guessing a workspace" {
  p="$(setup_site preflight-link)"
  printf '/nowhere/at/all\n' >"$p/.nightshift-link"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse link .nightshift-link does not name one existing Nightshift workspace'
  printf '%s\n' "$output" | grep -qF 'repair rewrite .nightshift-link'
}

@test "a paused shift with a spent deadline gets no silent new budget" {
  p="$(setup_site preflight-spent)"
  : >"$p/.nightshift/STOP"
  printf '100\n' >"$p/.nightshift/deadline"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse control a paused shift with an expired deadline does not get a silent new budget'
  printf '%s\n' "$output" | grep -qF 'never clear STOP and never invent a time budget'
  [ -f "$p/.nightshift/STOP" ]
  [ -f "$p/.nightshift/deadline" ]
}

@test "an open-ended item with no deadline refuses instead of inventing hours" {
  p="$(setup_site preflight-open-ended '## Items
- [ ] **1. walkthrough.** Ending: open-ended
')"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse deadline an open-ended item has no clock'
  printf '%s\n' "$output" | grep -qF 'repair compose the shift through Hunt, which asks for hours; never invent a number'
}

@test "a future deadline is kept and projected, a spent one is cleared" {
  p="$(setup_site preflight-future)"
  future=$(($(date +%s) + 7200))
  printf '%s\n' "$future" >"$p/.nightshift/deadline"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF "ok deadline $future (file"
  [ -f "$p/.nightshift/deadline" ]

  q="$(setup_site preflight-spent-clear)"
  printf '100\n' >"$q/.nightshift/deadline"
  run bash "$PREFLIGHT" --project "$q"
  [ "$status" -eq 0 ]
  [ ! -e "$q/.nightshift/deadline" ]
  printf '%s\n' "$output" | grep -qF 'ok markers '
}

@test "every stale run-control marker is cleared before anything writes a new one" {
  p="$(setup_site preflight-markers)"
  for m in STOP .stall .notified .ended .session-end .shift-pulse .mint-failed .shift-session \
    .shift-armed .watchman-tick .worker-blocked; do
    : >"$p/.nightshift/$m"
  done
  mkdir -p "$p/.nightshift/.lock.d"
  printf 'sid\ntranscript\n1\nstart\nclaude\n' >"$p/.nightshift/.shift-lease"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse lease malformed'
  rm -f "$p/.nightshift/.shift-lease"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 0 ]
  for m in STOP .stall .notified .ended .session-end .shift-pulse .mint-failed .shift-session \
    .shift-armed .watchman-tick .worker-blocked .lock.d .shift-lease; do
    [ ! -e "$p/.nightshift/$m" ] || { echo "left behind: $m"; return 1; }
  done
}

@test "a clean site reports policy none when no snapshot exists" {
  p="$(setup_site preflight-policy-none)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok policy none - arming from rules.json'
  if printf '%s\n' "$output" | grep -qF 'warn policy absent'; then
    echo "absent snapshot is not a warning"
    return 1
  fi
}

@test "a live recorded session refuses a second shift beside it" {
  p="$(setup_site preflight-live)"
  flag="$BATS_TEST_TMPDIR/live-flag"
  ( : >"$flag"; sleep 5 ) &
  worker=$!
  wait_writer "$flag"
  start="$(bash -c ". \"$PLUGIN/lib/lib.sh\"; ns_process_start $worker")"
  printf 'sid-1\n/tmp/t.jsonl\n%s\n%s\nclaude\n' "$worker" "$start" >"$p/.nightshift/.shift-session"
  run bash "$PREFLIGHT" --project "$p"
  kill "$worker" 2>/dev/null || true
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse session an agent is already working this punch list on claude'
  printf '%s\n' "$output" | grep -qF 'repair ask Nightshift for status'
  printf '%s\n' "$output" | grep -qF 'ns reset-shift'
  [ -f "$p/.nightshift/.shift-session" ]
}

@test "Start after stop-work keeps the live usage folder" {
  p="$(setup_site preflight-keep-usage)"
  : >"$p/.nightshift/STOP"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/usage/marks.tsv" ]
}

@test "Start after a finished shift retires usage" {
  p="$(setup_site preflight-retire-usage '## Items
- [x] **1. work.**
')"
  : >"$p/.nightshift/.ended"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ ! -e "$p/.nightshift/usage" ]
}

# site_snapshot <dir> — checksum of every regular file, and every other path, so two reads
# compare byte for byte.
# site_snapshot <dir> — every path and file sum, less the rules copy each rules read refreshes.
site_snapshot() {
  (
    cd "$1" || exit 1
    find . ! -name 'last-rules*' -print | LC_ALL=C sort | while IFS= read -r entry; do
      if [ -f "$entry" ] && [ ! -L "$entry" ]; then
        cksum "$entry"
      else
        printf 'node %s\n' "$entry"
      fi
    done
  )
}

@test "a preflight bound to a finished run leaves that run's files byte for byte the same" {
  p="$(setup_site preflight-keep-finished '## Items
- [x] **1. work.**
')"
  ns="$p/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/done/run/usage" "$ns/runs/other"
  printf '## Items\n- [x] **1. work.**\n' >"$ns/runs/done/punch-list.md"
  printf '## Items\n- [ ] **1. other.**\n' >"$ns/runs/other/punch-list.md"
  printf 'shiftId=1111222233334444\n' >"$ns/runs/done/run/.ended"
  printf 'sid-done\n/tmp/t.jsonl\n\nstart\nclaude\n' >"$ns/runs/done/run/.shift-session"
  printf 'armed\n' >"$ns/runs/done/run/.shift-armed"
  printf 'hold\n' >"$ns/runs/done/STOP"
  printf 'arm\n' >"$ns/runs/done/run/usage/marks.tsv"
  printf '1790380000 sid\n' >"$ns/runs/done/run/.shift-pulse"
  before="$(site_snapshot "$ns")"
  run env NIGHTSHIFT_RUN=done bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok markers kept'
  [ "$(site_snapshot "$ns")" = "$before" ]
}

@test "a preflight bound to an ended run with open items still clears its markers" {
  p="$(setup_site preflight-clear-ended-open)"
  ns="$p/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/open/run"
  printf '## Items\n- [ ] **1. work.**\n' >"$ns/runs/open/punch-list.md"
  printf 'shiftId=1111222233334444\n' >"$ns/runs/open/run/.ended"
  printf 'armed\n' >"$ns/runs/open/run/.shift-armed"
  printf 'hold\n' >"$ns/runs/open/STOP"
  printf 'sid-open\n/tmp/t.jsonl\n\nstart\nclaude\n' >"$ns/runs/open/run/.shift-session"
  run env NIGHTSHIFT_RUN=open bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ ! -e "$ns/runs/open/run/.ended" ]
  [ ! -e "$ns/runs/open/run/.shift-armed" ]
  [ ! -e "$ns/runs/open/run/.shift-session" ]
  [ ! -e "$ns/runs/open/STOP" ]
  ! printf '%s\n' "$output" | grep -qxF 'ok markers kept' || false
}

# Accounting follows the work: a shift that ended with items open is continued, and the open item
# keeps what was already spent on it. The ended shift still gets its own copy.
@test "Start after a shift that ended with items open keeps the readings and copies them for its archive" {
  p="$(setup_site preflight-continue-ended)"
  printf 'shiftId=1111222233334444\n' >"$p/.nightshift/.ended"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/usage/marks.tsv" ]
  [ -f "$p/.nightshift/usage-1111222233334444/marks.tsv" ]
}

@test "a copy that cannot be written warns that the readings could not be kept" {
  p="$(setup_site preflight-usage-keep-fail)"
  printf 'shiftId=1111222233334444\n' >"$p/.nightshift/.ended"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  chmod 555 "$p/.nightshift"
  run bash "$PREFLIGHT" --project "$p" --host claude
  chmod 755 "$p/.nightshift"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q 'warn usage readings of shift 1111222233334444 could not be kept - '
}

@test "a move that cannot be written warns that the readings could not be set aside" {
  p="$(setup_site preflight-usage-aside-fail '## Items
- [x] **1. work.**
')"
  printf 'shiftId=1111222233334444\n' >"$p/.nightshift/.ended"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  chmod 555 "$p/.nightshift"
  run bash "$PREFLIGHT" --project "$p" --host claude
  chmod 755 "$p/.nightshift"
  printf '%s\n' "$output" | grep -q 'warn usage readings of shift 1111222233334444 could not be set aside - '
}

# A shift that died while armed, with no stop and no ending, resumes with its readings, and the gap
# from its last sign of work is on the timeline.
@test "Start after an interrupted shift keeps the readings and records the gap from its last work" {
  p="$(setup_site preflight-interrupted)"
  : >"$p/.nightshift/.shift-armed"
  mkdir -p "$p/.nightshift/usage"
  printf 'arm\n' >"$p/.nightshift/usage/marks.tsv"
  printf '1790380000 sid\n' >"$p/.nightshift/.shift-pulse"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/usage/marks.tsv" ]
  grep -qxF "$(printf '1790380000\tthe shift broke off here and Start resumed it')" "$p/.nightshift/usage/pauses.tsv"
}

@test "a pause already recorded after the last work is not recorded twice" {
  p="$(setup_site preflight-paused-once)"
  : >"$p/.nightshift/STOP"
  mkdir -p "$p/.nightshift/usage"
  printf '1790380500\towner stop-work\n' >"$p/.nightshift/usage/pauses.tsv"
  printf '1790380000 sid\n' >"$p/.nightshift/.shift-pulse"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ "$(wc -l <"$p/.nightshift/usage/pauses.tsv" | tr -d ' ')" -eq 1 ]
}

# Reset removes every marker that says a shift was interrupted. The readings still show it: an open
# item they already charge is the same work going on, and keeps what was spent on it.
open_label() { bash -c '. "$1"; ns_item_rows "$2" open | head -n1 | cut -f1' _ "$PLUGIN/lib/lib.sh" "$1"; }

@test "Start after a Reset keeps the readings of an open item being worked" {
  p="$(setup_site preflight-reset-active)"
  mkdir -p "$p/.nightshift/usage"
  printf '1790380000\tarm\t\n' >"$p/.nightshift/usage/marks.tsv"
  open_label "$p/.nightshift/punch-list.md" >"$p/.nightshift/usage/active"
  run bash "$PLUGIN/runtime/reset-shift.sh" --project "$p"
  [ "$status" -eq 0 ]
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/usage/marks.tsv" ]
  ! compgen -G "$p/.nightshift/usage-*" >/dev/null || false
  grep -qF "$(printf '\towner stop-work')" "$p/.nightshift/usage/pauses.tsv"
}

@test "Start after a Reset keeps the readings when a closed span names an open item" {
  p="$(setup_site preflight-reset-marked)"
  label="$(open_label "$p/.nightshift/punch-list.md")"
  mkdir -p "$p/.nightshift/usage"
  printf '1790380000\tarm\t\n1790380600\t%s\tinput=40\tswitch\n' "$label" >"$p/.nightshift/usage/marks.tsv"
  run bash "$PLUGIN/runtime/reset-shift.sh" --project "$p"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/usage/marks.tsv" ]
}

@test "Start after a Reset retires readings that charge no open item" {
  p="$(setup_site preflight-reset-new-list)"
  mkdir -p "$p/.nightshift/usage"
  printf '1790380000\tarm\t\n1790380600\t9. an item from an earlier list.\tinput=40\ttick\n' \
    >"$p/.nightshift/usage/marks.tsv"
  run bash "$PLUGIN/runtime/reset-shift.sh" --project "$p"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ ! -e "$p/.nightshift/usage" ]
}

@test "Start after a Reset of a finished list still retires its readings" {
  p="$(setup_site preflight-reset-finished '## Items
- [x] **1. work.**
')"
  mkdir -p "$p/.nightshift/usage"
  printf '1790380000\tarm\t\n' >"$p/.nightshift/usage/marks.tsv"
  printf '1. work.\n' >"$p/.nightshift/usage/active"
  run bash "$PLUGIN/runtime/reset-shift.sh" --project "$p"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  [ ! -e "$p/.nightshift/usage" ]
}

@test "a stopped shift with a live leftover pid is not a second agent" {
  p="$(setup_site preflight-stopped-live)"
  flag="$BATS_TEST_TMPDIR/stopped-live-flag"
  ( : >"$flag"; sleep 5 ) &
  worker=$!
  wait_writer "$flag"
  start="$(bash -c ". \"$PLUGIN/lib/lib.sh\"; ns_process_start $worker")"
  printf 'sid-1\n/tmp/t.jsonl\n%s\n%s\nclaude\n' "$worker" "$start" >"$p/.nightshift/.shift-session"
  : >"$p/.nightshift/.shift-armed"
  : >"$p/.nightshift/STOP"
  run bash "$PREFLIGHT" --project "$p"
  kill "$worker" 2>/dev/null || true
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -qF 'refuse session an agent is already working'; then
    echo "paused leftover pid was treated as a second agent"
    return 1
  fi
  [ ! -e "$p/.nightshift/.shift-session" ]
}

@test "a missing rules file is written from the shipped template" {
  p="$(setup_site preflight-rules)"
  rm -f "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p" --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'warn rules rules.json is missing - would write it from the shipped template'
  [ ! -e "$p/.nightshift/rules.json" ]
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF 'warn rules rules.json is missing - wrote it from the shipped template'
  printf '%s\n' "$output" | grep -qF 'ok rules readable'
  cmp -s "$PLUGIN/config/nightshift-rules-template.json" "$p/.nightshift/rules.json"
  grep -q 'rules: rules.json was missing - wrote it from the shipped template' "$p/.nightshift/shift-log.md"
}

@test "a rules path that is not a missing file still refuses" {
  p="$(setup_site preflight-rules-dir)"
  rm -rf "$p/.nightshift/rules.json"
  mkdir "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse rules rules.json is missing'
  [ -d "$p/.nightshift/rules.json" ]
}

@test "a broken rules file refuses with the named reason" {
  p="$(setup_site preflight-rules-broken)"
  printf '{\n' >"$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse rules rules.json is not the accepted shape:'
  printf '%s\n' "$output" | grep -qF 'never half-apply a broken file'
}

@test "an empty watchman recovery key refuses to arm" {
  p="$(setup_site preflight-watchkeys)"
  jq '.revivalPrompt = ""' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.tmp"
  mv "$p/.nightshift/rules.tmp" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse rules revivalPrompt is empty, so the watchman would refuse to arm'
  printf '%s\n' "$output" | grep -qF 'repair restore revivalPrompt from the shipped rules template with Setup'
}

@test "watchMinutes 0 leaves the watchman disarmed and needs no recovery keys" {
  p="$(setup_site preflight-nowatch)"
  jq '.watchMinutes = 0 | .revivalPrompt = ""' "$p/.nightshift/rules.json" >"$p/.nightshift/rules.tmp"
  mv "$p/.nightshift/rules.tmp" "$p/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok watch-minutes 0 (watchman disarmed)'
}

@test "an unrecovered provisioning transaction refuses with the restore instruction" {
  p="$(setup_site preflight-provision)"
  printf '{\n' >"$p/.nightshift/provision-transaction.json"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse provision an interrupted install cannot be proven recovered'
  printf '%s\n' "$output" | grep -qF '.nightshift/provision-transaction.json and .nightshift/provision-baseline/, restore by hand or run'
  printf '%s\n' "$output" | grep -qF 'ns provision rollback after fixing the target, then Start again'
}

@test "an empty punch list warns rather than refusing, and names what is staged" {
  p="$(setup_site preflight-empty '## Items
')"
  printf '## Work order\n\nHours: 2\n\n- [ ] **1. staged.**\n' >"$p/.nightshift/work-orders.md"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok punch-list open=0 ticked=0'
  printf '%s\n' "$output" | grep -qF 'ok staged orders=1 drafts=0'
  printf '%s\n' "$output" | grep -qF 'warn punch-list empty - offer the staged orders, drafts and plans'
}

@test "a future state-version fails closed and never rewrites the marker" {
  p="$(setup_site preflight-future-state)"
  printf '99\n' >"$p/.nightshift/state-version"
  run bash "$PREFLIGHT" --project "$p"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse state-version Nightshift state-version is newer than this plugin supports'
  printf '%s\n' "$output" | grep -qF 'Start never writes it'
  [ "$(cat "$p/.nightshift/state-version")" = 99 ]
}

@test "each host gets its own permission-mode note" {
  p="$(setup_site preflight-perms)"
  export CLAUDE_CONFIG_DIR="$BATS_TEST_TMPDIR/claude-config"
  mkdir -p "$CLAUDE_CONFIG_DIR"
  target="$(cd -P "$p" && pwd)"
  # A run without a worktree: the worker reads the work target's settings and the user settings.
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF "warn permissions no frictionless grant in $target/.claude or $CLAUDE_CONFIG_DIR/settings.json, the settings a headless worker or revival reads" ||
    { echo "$output"; return 1; }
  printf '{"permissions":{"allow":["Bash"]}}\n' >"$CLAUDE_CONFIG_DIR/settings.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF "ok permissions frictionless permissions are granted in $CLAUDE_CONFIG_DIR/settings.json"
  printf '{}\n' >"$CLAUDE_CONFIG_DIR/settings.json"
  mkdir -p "$p/.claude"
  printf '{"permissions":{"defaultMode":"bypassPermissions"}}\n' >"$p/.claude/settings.local.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF "ok permissions frictionless permissions are granted in $target/.claude/settings.local.json"
  # Claude Code ignores a project grant in a repository it has not trusted.
  printf '{"projects":{"/elsewhere":{"hasTrustDialogAccepted":true}}}\n' >"$CLAUDE_CONFIG_DIR/.claude.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF "warn permissions the grant in $target/.claude/settings.local.json is ignored: Claude Code has not trusted $target," ||
    { echo "$output"; return 1; }
  jq -n --arg p "$target" '{projects: {($p): {hasTrustDialogAccepted: true}}}' >"$CLAUDE_CONFIG_DIR/.claude.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF "ok permissions frictionless permissions are granted in $target/.claude/settings.local.json"
  run bash "$PREFLIGHT" --project "$p" --host codex
  printf '%s\n' "$output" | grep -qF 'codex -a never -s danger-full-access'
  run bash "$PREFLIGHT" --project "$p" --host cursor
  printf '%s\n' "$output" | grep -qF 'never passes the IDE conversation id to agent --resume'
}

# Codex hands identity to Nightshift through hook payloads, so the checkpoint can only run once
# the binding probe has written .shift-session — after the marker, before the watchman.
@test "the bind phase classifies the recorded Codex identity" {
  p="$(setup_site preflight-bind)"
  printf '019624f3-6a41-7a6f-9f1e-3a8f0b2c4d5e\n/tmp/r.jsonl\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  run bash "$PREFLIGHT" --project "$p" --phase bind
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok codex-identity resumable'

  printf 'thread_abc123\n/tmp/r.jsonl\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  : >"$p/.nightshift/.shift-armed"
  printf 'lease\n' >"$p/.nightshift/.shift-lease"
  run bash "$PREFLIGHT" --project "$p" --phase bind
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse codex-identity unsupported'
  printf '%s\n' "$output" | grep -qF 'before the watchman or item work'
  # The refused start is taken back in the same process: no marker, no session claim, no lease.
  printf '%s\n' "$output" | grep -qF 'ok disarmed'
  [ ! -e "$p/.nightshift/.shift-armed" ]
  [ ! -e "$p/.nightshift/.shift-session" ]
  [ ! -e "$p/.nightshift/.shift-lease" ]
  grep -qF 'start: refused at bind (session-identity)' "$p/.nightshift/shift-log.md"

  printf 'sid\n/tmp/t.jsonl\n\n\nclaude\n' >"$p/.nightshift/.shift-session"
  run bash "$PREFLIGHT" --project "$p" --phase bind
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok session-identity not-applicable'
}

# plugin_copy <dir> <version> — a second install of the plugin, as a marketplace or directory copy
# beside the first one would be.
plugin_copy() {
  cp -R "$BATS_TEST_DIRNAME/../plugins/nightshift" "$1"
  local m
  for m in "$1"/.*-plugin/plugin.json; do
    sed -i.bak "s/\"version\": \"[^\"]*\"/\"version\": \"$2\"/" "$m"
  done
}

# probe_from <copy> <project> <sid> — the binding probe as that copy's Codex guard sees it.
probe_from() {
  hook_payload "$(jq -nc --arg sid "$3" --arg w "$2" \
    '{session_id:$sid,cwd:$w,tool_name:"Bash",tool_input:{command:": nightshift-binding-probe"}}')" \
    env CODEX_PROJECT_DIR="$2" bash "$1/hooks/run.sh" codex hardhat >/dev/null
}

@test "two Nightshift copies answering one session are refused at bind and named by Doctor" {
  sid=019624f3-6a41-7a6f-9f1e-3a8f0b2c4d5e
  plugin_copy "$BATS_TEST_TMPDIR/directory-copy" 0.25.3
  plugin_copy "$BATS_TEST_TMPDIR/marketplace-copy" 0.28.0
  a="$(cd -P "$BATS_TEST_TMPDIR/directory-copy" && pwd)"
  b="$(cd -P "$BATS_TEST_TMPDIR/marketplace-copy" && pwd)"

  p="$(setup_site preflight-one-copy)"
  : >"$p/.nightshift/.shift-armed"
  printf '%s\n/tmp/r.jsonl\n\n\ncodex\n' "$sid" >"$p/.nightshift/.shift-session"
  probe_from "$b" "$p" "$sid"
  run bash "$PREFLIGHT" --project "$p" --phase bind
  [ "$status" -eq 0 ]

  p="$(setup_site preflight-two-copies)"
  : >"$p/.nightshift/.shift-armed"
  printf '%s\n/tmp/r.jsonl\n\n\ncodex\n' "$sid" >"$p/.nightshift/.shift-session"
  probe_from "$a" "$p" "$sid"
  probe_from "$b" "$p" "$sid"
  run bash "$PREFLIGHT" --project "$p" --phase bind
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF "refuse copies 2 Nightshift copies answer this codex session: $a (0.25.3) and $b (0.28.0)"
  printf '%s\n' "$output" | grep -qF 'ok disarmed'
  [ ! -e "$p/.nightshift/.shift-armed" ]
  [ ! -e "$p/.nightshift/.shift-session" ]
  run bash "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/doctor.sh" --project "$p"
  printf '%s\n' "$output" | grep -qF "2 Nightshift copies answered one codex session: $a (0.25.3) and $b (0.28.0) - disable the extra copy in this host's plugin settings"
}

@test "the preflight needs neither jq nor python3" {
  p="$(setup_site preflight-noparser)"
  bin="$BATS_TEST_TMPDIR/nojson"
  mkdir -p "$bin"
  for tool in bash sh sed awk grep tr cat cut date mkdir mv rm ls wc head tail sort uniq git \
    kill ps stat find od printf sleep touch chmod dirname basename expr sha256sum shasum; do
    src="$(command -v "$tool" 2>/dev/null)" && ln -sf "$src" "$bin/$tool"
  done
  run env -i HOME="$HOME" PATH="$bin" bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  # The snapshot is read either way, so the preflight never downgrades to the rules file alone.
  if printf '%s\n' "$output" | grep -qF 'no JSON parser is installed'; then
    echo "the preflight still bypasses tonight's policy without a parser"
    return 1
  fi
  printf '%s\n' "$output" | grep -qE '^(ok|warn) policy '
}

@test "the dry run reports without touching the site" {
  p="$(setup_site preflight-dry)"
  : >"$p/.nightshift/STOP"
  before="$(find "$p/.nightshift" | sort)"
  run bash "$PREFLIGHT" --project "$p" --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok markers dry-run'
  [ "$(find "$p/.nightshift" | sort)" = "$before" ]
}

@test "usage errors exit 2, distinct from a refusal" {
  run bash "$PREFLIGHT" --phase nonsense --project "$BATS_TEST_TMPDIR"
  [ "$status" -eq 2 ]
  run bash "$PREFLIGHT" --host solaris --project "$BATS_TEST_TMPDIR"
  [ "$status" -eq 2 ]
}

# Both hosts print the same sentences. The PowerShell twin is ASCII by convention, so the POSIX
# helper's verdict lines are ASCII too — otherwise "byte-identical" is a claim nobody can keep.
@test "the two helpers ship together and speak one ASCII vocabulary" {
  [ -f "$PREFLIGHT" ]
  [ -f "$PS1_TWIN" ]
  # A literal class, not a \x escape: BSD grep does not expand those inside brackets, so the
  # escaped form matches x, 8, 0 and f and proves nothing.
  nonascii="$(printf '[^\t\040-\176]')"
  if LC_ALL=C grep -qE "^[[:space:]]*(ok|warn|repair|refuse) \"[^\"]*$nonascii" "$PREFLIGHT"; then
    echo "a verdict line in the POSIX helper is not ASCII"
    return 1
  fi
  if LC_ALL=C grep -q "$nonascii" "$PS1_TWIN"; then
    echo "the Windows twin is not ASCII"
    return 1
  fi
  for phrase in 'workspace no usable .nightshift/ at' \
    'link .nightshift-link does not name one existing Nightshift workspace' \
    'control a paused shift with an expired deadline does not get a silent new budget' \
    'deadline an open-ended item has no clock' \
    'provision an interrupted install cannot be proven recovered' \
    'watch-minutes 0 (watchman disarmed)' \
    'codex-identity resumable' \
    'policy none - arming from rules.json'; do
    preflight_verdicts | grep -qF "$phrase" || { echo "POSIX helper lost: $phrase"; return 1; }
    twin_verdicts | grep -qF "$phrase" || { echo "Windows twin lost: $phrase"; return 1; }
  done
}

# The helpers these skills used to name are gone from the runtime. A skill that still names one
# sends the model looking for a file that will never be there.
@test "the routed skills name no helper the plugin no longer ships" {
  for s in start setup status doctor; do
    f="$PLUGIN/skills/$s/SKILL.md"
    ! grep -qE 'history-context|shift-planner|shift-preview|plan-learning|quality-workflow|redact-untrusted' "$f" \
      || { echo "$s names a helper that no longer exists"; return 1; }
  done
}

@test "the Windows suite runs the portable start-preflight logic" {
  [ -f "$BATS_TEST_DIRNAME/windows/start-preflight-logic.ps1" ]
}

@test "the portable Windows start-preflight logic passes when pwsh is present" {
  if ! command -v pwsh >/dev/null 2>&1; then
    return 0
  fi
  run pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/windows/start-preflight-logic.ps1"
  [ "$status" -eq 0 ]
}

# ---------------------------------------------------------------------------------------------
# A host launched in a parent folder, with the working directory moved afterwards, would arm the
# shift in one workspace and record its session against another. Nightshift names both and stops.

@test "a host opened on one project and a start given another refuses before arming" {
  parent="$BATS_TEST_TMPDIR/parent"
  mkdir -p "$parent"
  p="$(setup_site bind-mismatch)"
  run env CLAUDE_PROJECT_DIR="$parent" bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -ne 0 ]
  printf '%s\n' "$output" | grep -q '^refuse binding '
  printf '%s\n' "$output" | grep -qF "$parent"
  printf '%s\n' "$output" | grep -qF "$p"
  printf '%s\n' "$output" | grep -q '^repair '
  # Nothing was armed, and no marker was left behind in either place.
  [ ! -f "$p/.nightshift/.shift-armed" ]
  [ ! -e "$parent/.nightshift" ]
}

@test "the ordinary direct launch is unaffected" {
  p="$(setup_site bind-direct)"
  run env CLAUDE_PROJECT_DIR="$p" bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -q '^refuse binding '; then
    echo "a direct launch was refused"
    return 1
  fi
}

@test "a linked workspace is a binding, not a mismatch" {
  ws="$(setup_site bind-linked)"
  opened="$BATS_TEST_TMPDIR/opened-elsewhere"
  mkdir -p "$opened"
  printf '%s\n' "$ws" >"$opened/.nightshift-link"
  run env CLAUDE_PROJECT_DIR="$opened" bash "$PREFLIGHT" --project "$ws" --host claude
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -q '^refuse binding '; then
    echo "a linked workspace was read as a mismatch"
    return 1
  fi
}

@test "a host that names no project at all still starts" {
  p="$(setup_site bind-no-env)"
  run env -u CLAUDE_PROJECT_DIR -u CODEX_PROJECT_DIR bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -q '^refuse binding '; then
    echo "a host with no project variable was refused"
    return 1
  fi
}

# The explanation arrives on the verdict that occurred.
#
# The Start skill carried a paragraph per topic and the model read all of them on every Start,
# including the ones for verdicts that did not occur. These hold the move: what each warn and
# refuse says about itself, that `ok` says nothing extra, that a consumer wanting only verdicts can
# still filter, and that the two hosts word the same verdict identically — which they cannot fail
# to do, since both read one file.

TABLE="$PLUGIN/lib/preflight-explain.txt"

ps_ready() {
  command -v pwsh >/dev/null 2>&1 || skip "pwsh not installed"
}

# verdicts_only <output> — the lines a consumer that only wants verdicts keeps.
verdicts_only() { printf '%s\n' "$1" | grep -E '^(ok|warn|refuse) ' || true; }

@test "every explanation in the table is one line, tab-separated, on a known kind" {
  while IFS= read -r line; do
    case "$line" in '' | '#'*) continue ;; esac
    kind="${line%%	*}"
    rest="${line#*	}"
    topic="${rest%%	*}"
    text="${rest#*	}"
    case "$kind" in
      explain | repair) ;;
      *) echo "unknown kind: $kind"; return 1 ;;
    esac
    [ -n "$topic" ] || { echo "no topic: $line"; return 1; }
    [ -n "$text" ] || { echo "no text: $line"; return 1; }
    [ "$text" != "$rest" ] || { echo "not tab-separated: $line"; return 1; }
  done <"$TABLE"
}

@test "every topic the table explains is one the helper can actually emit" {
  for topic in $(grep -E '^(explain|repair)	' "$TABLE" | cut -f2 | sort -u); do
    preflight_verdicts | grep -qE "(refuse|warn) \"$topic " \
      || { echo "table explains '$topic', which no verdict emits"; return 1; }
  done
}

@test "a refusal carries its explanation and then its repair, in that order" {
  p="$(setup_site preflight-explain-order)"
  printf 'nonsense\n' >"$p/.nightshift/work-mode"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -ne 0 ]

  printf '%s\n' "$output" | grep -qF 'refuse work-mode'
  printf '%s\n' "$output" | grep -qF 'explain work-mode The work mode decides where the work happens.'
  printf '%s\n' "$output" | grep -qE '^repair '

  refuse_at="$(printf '%s\n' "$output" | grep -n '^refuse work-mode' | head -1 | cut -d: -f1)"
  explain_at="$(printf '%s\n' "$output" | grep -n '^explain work-mode' | head -1 | cut -d: -f1)"
  repair_at="$(printf '%s\n' "$output" | grep -n -A 3 '^refuse work-mode' | grep '^[0-9]*.repair' | head -1 | cut -d- -f1)"
  [ "$explain_at" -gt "$refuse_at" ]
  [ "$repair_at" -gt "$explain_at" ]
}

@test "an ok line explains nothing: a resolved fact speaks for itself" {
  p="$(setup_site preflight-explain-ok)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  # A topic that only ever resolved is never explained, even when the table has wording for it.
  for topic in $(printf '%s\n' "$output" | grep -E '^ok ' | awk '{print $2}' | sort -u); do
    printf '%s\n' "$output" | grep -qE "^(warn|refuse) $topic " && continue
    if printf '%s\n' "$output" | grep -qE "^explain $topic "; then
      echo "explained '$topic', which only ever resolved"
      return 1
    fi
  done
}

@test "a verdict-only filter still yields exactly the verdicts" {
  p="$(setup_site preflight-explain-filter)"
  printf 'nonsense\n' >"$p/.nightshift/work-mode"
  run bash "$PREFLIGHT" --project "$p" --host claude
  kept="$(verdicts_only "$output")"
  [ -n "$kept" ]
  # Every kept line is a verdict, and no explanation survives the filter.
  ! printf '%s\n' "$kept" | grep -qE '^(explain|repair) ' || false
  printf '%s\n' "$kept" | grep -qF 'refuse work-mode'
}

@test "the binding refusal offers both ways forward, relaunch first" {
  p="$(setup_site preflight-explain-binding)"
  other="$(setup_site preflight-explain-binding-other)"
  run env CLAUDE_PROJECT_DIR="$other" bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -ne 0 ]
  printf '%s\n' "$output" | grep -qF 'refuse binding'
  printf '%s\n' "$output" | grep -qF 'explain binding The host opened one project'

  first="$(printf '%s\n' "$output" | grep -n '^repair reopen the host' | head -1 | cut -d: -f1)"
  second="$(printf '%s\n' "$output" | grep -n '^repair or, if' | head -1 | cut -d: -f1)"
  [ -n "$first" ] && [ -n "$second" ]
  [ "$second" -gt "$first" ]
  printf '%s\n' "$output" | grep -qF 'ns link-workspace'
}

@test "the lease refusal hands the owner the reset to run themselves, never the session" {
  p="$(setup_site preflight-explain-lease)"
  printf 'garbage\n' >"$p/.nightshift/.shift-lease"
  run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qF 'explain lease An agent is already working this punch list'
  printf '%s\n' "$output" | grep -qF 'never run it from the blocked session'
  printf '%s\n' "$output" | grep -qF 'ns_lease_reset_stale'
  printf '%s\n' "$output" | grep -qF 'a false result is a refusal'
}

@test "every repair names a verb, never the helper file behind it" {
  for f in "$PREFLIGHT" "$PS1_TWIN"; do
    if grep -nE '(repair|Write-Repair) .*(stop-shift\.(sh|ps1)|link-workspace\.(sh|ps1)|provision\.sh)' "$f"; then
      echo "$f offers a repair naming a helper file rather than its verb"
      return 1
    fi
  done
}

@test "both hosts word the same verdict identically" {
  ps_ready
  p="$(setup_site preflight-explain-twin)"
  printf 'nonsense\n' >"$p/.nightshift/work-mode"

  bash "$PREFLIGHT" --project "$p" --host claude >"$p/posix.txt" 2>&1 || true
  pwsh -NoProfile -NonInteractive -File "$PS1_TWIN" -Project "$p" -HostName claude \
    >"$p/windows.txt" 2>&1 || true

  # The verdict details carry absolute paths each host canonicalises its own way; the explanations
  # are the shared text, and those must match byte for byte.
  diff -u <(grep '^explain ' "$p/posix.txt") <(grep '^explain ' "$p/windows.txt")
  [ -s "$p/posix.txt" ]
  grep -q '^explain ' "$p/posix.txt"
}

@test "the Start skill relays the verdicts instead of restating them" {
  # The moved paragraphs are gone.
  for phrase in 'Liveness is process evidence' \
    'a paused shift with an expired deadline does not get a silent new budget' \
    'the cross-host handoff fence refused' \
    'Once it has proved no shift is live, the helper clears the leftovers itself' \
    'The work-mode verdicts decide where the work happens'; do
    if grep -qF "$phrase" "$START"; then
      echo "Start still restates: $phrase"
      return 1
    fi
  done

  # The verdict rule and the two policy sentences stay.
  grep -qF 'one verdict, and it explains itself' "$START"
  grep -qF 'Print the `explain` and `repair` lines that follow it' "$START"
  grep -qF 'never invent an explanation the helper did not print' "$START"
  grep -qF 'never kill a live watchman and never start a second shift beside one' "$START"
  grep -qF 'never clear `STOP` or' "$START"
}

@test "each host page carries its own detail and explains no verdict" {
  # One page per host, so the model opens the host it is on and nothing else. A verdict explanation
  # on any of them is a second wording of what the preflight already prints.
  for phrase in '## Process evidence' '## Work mode and work target' \
    '## Linking another workspace' '## State version'; do
    if grep -rqF "$phrase" "$HOSTS"; then
      echo "a host page explains a verdict: $phrase"
      return 1
    fi
  done
  # The resume mechanism is the host detail that most obviously differs, and each page carries only
  # its own: a page that named another host's would send the model to the wrong command.
  for pair in 'claude.md:claude --resume' 'codex.md:codex resume' \
    'cursor.md:agent --resume' 'windows.md:Import-Module'; do
    page="${pair%%:*}"
    phrase="${pair#*:}"
    [ -f "$HOSTS/$page" ] || { echo "no host page $page"; return 1; }
    grep -qF "$phrase" "$HOSTS/$page" || { echo "$page lost $phrase"; return 1; }
    grep -qF '# Start on ' "$HOSTS/$page" || { echo "$page has no title"; return 1; }
  done
}

# A plain Start has no composition step, so it records tonight's snapshot itself: without one the
# gate cannot tell an item that was deleted from one that was finished. It does so in its own phase,
# right before arming, so an item Start cuts from the drafts is part of what the gate holds it to.
@test "a plain Start records a start-defaults snapshot of the list it arms with" {
  p="$(setup_site preflight-snapshot)"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qE '^ok snapshot start-defaults recorded for shift [0-9a-f]{16}$'
  pol="$p/.nightshift/shift-policy.json"
  [ -f "$pol" ]
  jq -e '.source == "start-defaults" and .verificationLevel == "none" and .toolingPolicy == "auto-add" and .deadlineEpoch == null' "$pol" >/dev/null
  lib="$PLUGIN/lib/lib.sh"
  [ "$(jq -r .contractDigest "$pol")" = "$(bash -c '. "$1"; ns_punch_contract_digest "$2"' _ "$lib" "$p/.nightshift/punch-list.md")" ]
  [ "$(jq -r .itemsDigest "$pol")" = "$(bash -c '. "$1"; ns_punch_items_digest "$2"' _ "$lib" "$p/.nightshift/punch-list.md")" ]
}

@test "a plain Start records the verification level and tooling policy the owner saved" {
  local profile level p pol
  for row in fast:none balanced:final strict:per-item custom:custom; do
    profile="${row%%:*}"
    level="${row#*:}"
    p="$(setup_site "preflight-snapshot-$profile")"
    jq --arg v "$profile" '.shift.verificationProfile = $v | .shift.toolingPolicy = "review-missing"' \
      "$p/.nightshift/rules.json" >"$p/.nightshift/rules.next"
    mv "$p/.nightshift/rules.next" "$p/.nightshift/rules.json"
    run bash "$PREFLIGHT" --project "$p" --phase snapshot
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    pol="$p/.nightshift/shift-policy.json"
    jq -e --arg l "$level" '.verificationLevel == $l and .toolingPolicy == "review-missing"' "$pol" >/dev/null \
      || { echo "$profile policy:"; cat "$pol"; return 1; }
  done
}

@test "an artifact-mode Start snapshot keeps existing tools" {
  p="$(setup_site preflight-snapshot-artifact)"
  printf 'artifact\n' >"$p/.nightshift/work-mode"
  run bash -c '. "$1"; ns_start_snapshot "$2" "$3"' _ "$PLUGIN/lib/lib.sh" "$p" "$PLUGIN/runtime/shift-policy.sh"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  jq -e '.toolingPolicy == "existing-tools"' "$p/.nightshift/shift-policy.json" >/dev/null
}

@test "a Start snapshot adopts a deadline the owner already wrote" {
  p="$(setup_site preflight-snapshot-deadline)"
  printf '%s\n' "$(($(date +%s) + 7200))" >"$p/.nightshift/deadline"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  [ "$(jq -r .deadlineEpoch "$p/.nightshift/shift-policy.json")" = "$(tr -d '[:space:]' <"$p/.nightshift/deadline")" ]
}

@test "a dry run and a composed snapshot leave the policy as they found it" {
  p="$(setup_site preflight-snapshot-dry)"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok snapshot dry-run - nothing recorded'
  [ ! -e "$p/.nightshift/shift-policy.json" ]

  q="$(setup_site preflight-snapshot-composed)"
  jq -nc '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",source:"composition",deadlineEpoch:null,verificationLevel:"final",toolingPolicy:"existing-tools"}' |
    bash "$PLUGIN/runtime/shift-policy.sh" --project "$q" set --from-json - >/dev/null
  before="$(cksum <"$q/.nightshift/shift-policy.json")"
  run bash "$PREFLIGHT" --project "$q" --phase snapshot
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'ok snapshot composed - this shift keeps the policy it was composed with'
  [ "$(cksum <"$q/.nightshift/shift-policy.json")" = "$before" ]
}

# A policy is one night's approval: once a night has run under it and been filed, arming it again
# would replay that approval, one-shift allowances included.
@test "a policy whose shift has already run refuses to arm, and a fresh snapshot arms" {
  p="$(setup_site preflight-replay)"
  jq -nc '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T00:00:00Z",source:"composition",deadlineEpoch:null,verificationLevel:"final",toolingPolicy:"existing-tools"}' |
    bash "$PLUGIN/runtime/shift-policy.sh" --project "$p" set --from-json - >/dev/null
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qxF 'ok policy resolved'
  if printf '%s\n' "$output" | grep -q '^refuse replay'; then return 1; fi

  # The same snapshot once a night has been filed under its id, in any folder of the archive.
  # Start sets the live file aside and arms from rules.json. The archived copy stays.
  mkdir -p "$p/.nightshift/archive/2026-09-02/older"
  cp "$p/.nightshift/shift-policy.json" "$p/.nightshift/archive/2026-09-02/older/shift-policy-9f2c40ab77e51d63.json"
  before="$(cat "$p/.nightshift/shift-policy.json")"
  run bash "$PREFLIGHT" --project "$p" --host claude --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'would set aside and arm from rules.json'
  [ "$(cat "$p/.nightshift/shift-policy.json")" = "$before" ]
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qE '^warn replay shift-policy\.json is shift 9f2c40ab77e51d63, which has already run and is filed as .*/archive/2026-09-02/older/shift-policy-9f2c40ab77e51d63\.json - set aside as '
  printf '%s\n' "$output" | grep -qF "explain replay A shift policy is one night's approval, and the verdict names the copy the archive filed"
  if printf '%s\n' "$output" | grep -q '^refuse replay'; then echo "$output"; return 1; fi
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  aside="$(find "$p/.nightshift" -maxdepth 1 -name 'shift-policy.*.json' -print)"
  [ -n "$aside" ]
  [ "$(cat "$aside")" = "$before" ]
  [ "$(cat "$p/.nightshift/archive/2026-09-02/older/shift-policy-9f2c40ab77e51d63.json")" = "$before" ]
  grep -q 'set aside as' "$p/.nightshift/shift-log.md"

  # The live file is gone, so Start's own snapshot draws an id the archive has never seen.
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  [ "$(jq -r .shiftId "$p/.nightshift/shift-policy.json")" != 9f2c40ab77e51d63 ]
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  if printf '%s\n' "$output" | grep -qE '^(refuse|warn) replay'; then echo "$output"; return 1; fi
}

@test "a malformed shift policy is set aside and the shift still arms" {
  p="$(setup_site preflight-malformed-policy)"
  printf '{\n' >"$p/.nightshift/shift-policy.json"
  run bash "$PREFLIGHT" --project "$p" --host claude --dry-run
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'warn policy shift-policy.json is malformed:'
  printf '%s\n' "$output" | grep -qF 'would set aside and arm from rules.json'
  [ "$(cat "$p/.nightshift/shift-policy.json")" = '{' ] || [ "$(cat "$p/.nightshift/shift-policy.json")" = $'{\n' ]
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF 'warn policy shift-policy.json is malformed:'
  printf '%s\n' "$output" | grep -qF 'set aside as '
  printf '%s\n' "$output" | grep -qF 'ok policy none - arming from rules.json'
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  aside="$(find "$p/.nightshift" -maxdepth 1 -name 'shift-policy.*.json' -print)"
  [ "$(cat "$aside")" = "$(printf '{\n')" ]
  grep -q 'policy: shift-policy.json is malformed' "$p/.nightshift/shift-log.md"
}

@test "a symlinked shift policy is not moved aside" {
  p="$(setup_site preflight-policy-link)"
  printf '{}\n' >"$p/policy.json"
  ln -s "$p/policy.json" "$p/.nightshift/shift-policy.json"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 1 ]
  [ -L "$p/.nightshift/shift-policy.json" ]
  printf '%s\n' "$output" | grep -q '^refuse policy '
}

# end_with_policy <project> <shift-id> — what clock-out does to the policy: the ending marker claims
# the shift's folder and the snapshot is filed there.
end_with_policy() {
  bash -c '. "$1"; . "$2"; ns_gate_record_ending "$3" "$4" "$5"' _ "$PLUGIN/lib/lib.sh" \
    "$PLUGIN/hooks/shared/gate-core.sh" "$1/.nightshift" "$1" "$2"
  bash "$PLUGIN/runtime/shift-policy.sh" --project "$1" archive >/dev/null
}

# composed_policy <project> <shift-id> <deadline-epoch|null> — a Hunt-composed snapshot with a
# one-shift allowance and a verification level.
composed_policy() {
  jq -nc --arg id "$2" --argjson d "$3" '{schemaVersion:1,shiftId:$id,createdAt:"2026-09-02T00:00:00Z",source:"composition",deadlineEpoch:$d,verificationLevel:"final",toolingPolicy:"existing-tools",allowances:[{category:"containers",scope:"category",provenance:"one-shift"}]}' |
    bash "$PLUGIN/runtime/shift-policy.sh" --project "$1" set --from-json - >/dev/null
}

@test "a composed shift stopped with items open resumes with its allowance, verification level and deadline" {
  p="$(setup_site preflight-continued-policy)"
  pol="$p/.nightshift/shift-policy.json"
  future=$(($(date +%s) + 7200))
  composed_policy "$p" 7a1c40ab77e51d63 "$future"
  before="$(cksum <"$pol")"
  end_with_policy "$p" 7a1c40ab77e51d63
  [ ! -e "$pol" ]
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qE '^ok policy the continued shift resumes with the policy it ran with, from \.nightshift/archive/.+/shift-policy\.json$' \
    || { echo "$output"; return 1; }
  if printf '%s\n' "$output" | grep -q '^refuse replay'; then echo "$output"; return 1; fi
  printf '%s\n' "$output" | grep -qE "^ok deadline $future \(policy - write it to .*/\.nightshift/deadline\)$" \
    || { echo "$output"; return 1; }
  # The very file the shift ran with is live again, and it is not left filed twice.
  [ "$(cksum <"$pol")" = "$before" ]
  [ -z "$(find "$p/.nightshift/archive" -name shift-policy.json)" ]
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  printf '%s\n' "$output" | grep -qxF 'ok snapshot composed - this shift keeps the policy it was composed with'
  jq -e '.shiftId == "7a1c40ab77e51d63" and .verificationLevel == "final" and .allowances[0].category == "containers"' "$pol" >/dev/null
}

@test "a resumed policy whose deadline has passed comes back without it" {
  p="$(setup_site preflight-continued-spent)"
  pol="$p/.nightshift/shift-policy.json"
  composed_policy "$p" 7a1c40ab77e51d64 1000
  end_with_policy "$p" 7a1c40ab77e51d64
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q '^ok policy the continued shift resumes with the policy it ran with' || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qxF 'ok deadline none (finite list - the last tick is the natural end)' || { echo "$output"; return 1; }
  jq -e '.deadlineEpoch == null and .verificationLevel == "final" and .allowances[0].provenance == "one-shift"' "$pol" >/dev/null
}

@test "a shift that finished its list starts the next one from the defaults" {
  p="$(setup_site preflight-finished-policy)"
  composed_policy "$p" 7a1c40ab77e51d65 null
  printf '## Items\n- [x] **1. work.**\n' >"$p/.nightshift/punch-list.md"
  end_with_policy "$p" 7a1c40ab77e51d65
  # Nothing is open, so the shift is not continued: its policy stays filed.
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  if printf '%s\n' "$output" | grep -q '^ok policy the continued shift'; then echo "$output"; return 1; fi
  [ ! -e "$p/.nightshift/shift-policy.json" ]
  [ -n "$(find "$p/.nightshift/archive" -name shift-policy.json)" ]
}

@test "Start records the snapshot right before it arms" {
  s="$PLUGIN/skills/start/SKILL.md"
  snap="$(grep -n 'start-preflight --phase snapshot' "$s" | head -n1 | cut -d: -f1)"
  arm="$(grep -nF 'touch "$("$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" path armed)"' "$s" | head -n1 | cut -d: -f1)"
  [ -n "$snap" ] && [ -n "$arm" ]
  [ "$snap" -lt "$arm" ]
}

@test "the preflight itself records no snapshot" {
  p="$(setup_site preflight-snapshot-none)"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  ! printf '%s\n' "$output" | grep -q '^ok snapshot' || false
  [ ! -e "$p/.nightshift/shift-policy.json" ]
}

@test "an empty punch list gets no snapshot" {
  p="$(setup_site preflight-snapshot-empty '## Items
')"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qxF 'warn snapshot none recorded - the punch list has no open item to hold a shift to'
  [ ! -e "$p/.nightshift/shift-policy.json" ]
}

@test "an item Start cuts after the preflight is part of the snapshot" {
  p="$(setup_site preflight-snapshot-cut '## Items
')"
  run bash "$PREFLIGHT" --project "$p" --host claude
  [ "$status" -eq 0 ]
  printf '## Items\n- [ ] **1. cut from the drafts.**\n' >"$p/.nightshift/punch-list.md"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  : >"$p/.nightshift/.shift-armed"
  run gate "$p"
  is_block "$output"
  [[ "$output" != *'since this shift armed'* ]] || false
}

@test "after a plain Start, the gate names each change to the list it started with" {
  p="$(setup_site preflight-snapshot-gate '## Items
- [ ] **1. first.**
- [ ] **2. second.**
')"
  run bash "$PREFLIGHT" --project "$p" --phase snapshot
  [ "$status" -eq 0 ]
  : >"$p/.nightshift/.shift-armed"
  printf '## Items\n- [x] **1. first.**\n' >"$p/.nightshift/punch-list.md"
  run gate "$p"
  [ -e "$p/.nightshift/.ended" ]
  grep -rqF 'punch list changed: removed "2. second."' "$p/.nightshift" --include=shift-log.md
}

@test "ask-owner: silent when off, names the ping tool on Claude Code, and warns where no reply can come back" {
  p="$(setup_site preflight-phone)"
  export CLAUDE_CONFIG_DIR="$BATS_TEST_TMPDIR/cfg"; mkdir -p "$CLAUDE_CONFIG_DIR"
  run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner'; then printf '%s\n' "$output"; return 1; fi
  NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 10 minutes for a reply; ping with PushNotification'
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=5 run bash "$PREFLIGHT" --project "$p" --host cursor
  printf '%s\n' "$output" | grep -qxF 'warn ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual'
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=5 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 5 minutes for a reply; ping with PushNotification'
}

@test "ask-owner-phone: one warn line names what is not in place, and nothing is said when all is set, off, or on another host" {
  # The runtime names the project folder with symlinks resolved (macOS keeps temp under /var).
  p="$(setup_site preflight-phone-setup)"; p="$(cd -P "$p" && pwd)"; c="$BATS_TEST_TMPDIR/cfg"; mkdir -p "$c" "$p/.claude"
  u="$c/settings.json"
  rc="Remote Control is not set to connect at startup in $u, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc"
  push="agentPushNotifEnabled is not set in $p/.claude or $u, so pushes may be off"

  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF "warn ask-owner-phone $rc; $push - Customize offers the fix"
  printf '%s\n' "$output" | grep -qxF 'ok ask-owner on: wait 10 minutes for a reply; ping with PushNotification'
  [ "$(printf '%s\n' "$output" | grep -c 'ask-owner-phone')" -eq 1 ]
  if printf '%s\n' "$output" | grep -q '^refuse'; then printf '%s\n' "$output"; return 1; fi

  printf '{"agentPushNotifEnabled": true}\n' >"$p/.claude/settings.local.json"
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  printf '%s\n' "$output" | grep -qxF "warn ask-owner-phone $rc - Customize offers the fix"

  printf '{"remoteControlAtStartup": true}\n' >"$u"
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner-phone'; then printf '%s\n' "$output"; return 1; fi

  rm -f "$u" "$p/.claude/settings.local.json"
  CLAUDE_CONFIG_DIR="$c" run bash "$PREFLIGHT" --project "$p" --host claude
  if printf '%s\n' "$output" | grep -q 'ask-owner'; then printf '%s\n' "$output"; return 1; fi
  CLAUDE_CONFIG_DIR="$c" NIGHTSHIFT_ASK_OWNER=1 run bash "$PREFLIGHT" --project "$p" --host cursor
  if printf '%s\n' "$output" | grep -q 'ask-owner-phone'; then printf '%s\n' "$output"; return 1; fi
}
