#!/usr/bin/env bats
# A finished run can carry its open items, unanswered decisions and open snags forward.
# A yes and an unattended filing put them where the next shift can still reach them.
# A no files them as it always has.

bats_require_minimum_version 1.5.0

load helpers

ARCHIVE_SH="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/archive-receipts.sh"
ARCHIVE_PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/archive-receipts.ps1"
DECIDE_SH="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/decide.sh"
DECIDE_PS1="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/decide.ps1"
LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
MIGRATE_LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/migrate.sh"
START_SKILL="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/start/SKILL.md"

setup_file() { seed_project_fixture standard; }

# layout3 <name> — one version-3 workspace, not armed at the top. Echoes the project.
layout3() {
  local p
  p="$(new_project "$1")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  printf '%s' "$p"
}

# seed_alpha <project> <open|finished> — an ended run `alpha`, plus a second run `beta` that stays.
# One open decision, one answered, one open snag, one fixed snag. Echoes nothing.
seed_alpha() {
  local p="$1" mode="$2" n="$1/.nightshift" run items sep
  sep="$(printf ' \302\267 ')"
  mkdir -p "$n/runs/alpha/inbox/decisions" "$n/runs/alpha/run" "$n/runs/beta/run" "$n/runs/beta/inbox"
  if [ "$mode" = open ]; then
    items="$(printf '%s\n' '- [x] **1. alpha first.** <!-- id: a001 -->' '- [ ] **2. alpha second.** <!-- id: a002 -->')"
  else
    items="$(printf '%s\n' '- [x] **1. alpha first.** <!-- id: a001 -->')"
  fi
  printf '# Punch List — alpha\n\n## Contract\n\nKeep the seam.\n\n## Gates\n\n- bats\n\n## Items\n%s\n' "$items" \
    >"$n/runs/alpha/punch-list.md"
  printf '# Punch List — beta\n\n## Items\n- [ ] **1. beta stays.** <!-- id: b001 -->\n' \
    >"$n/runs/beta/punch-list.md"
  printf '%s\n' '---' 'kind: decision' 'id: kf01' 'run: alpha' 'item: a002' 'status: open' 'by:' \
    'created: 2026-12-01 09:00' 'answered:' '---' '# Keep the flag' \
    >"$n/runs/alpha/inbox/decisions/keep-the-flag-kf01.md"
  printf '%s\n' '---' 'kind: decision' 'id: dn01' 'run: alpha' 'item:' 'status: approved' 'by: ada' \
    'created: 2026-12-01 08:00' 'answered: 2026-12-01 08:30' '---' '# Done already' \
    >"$n/runs/alpha/inbox/decisions/done-already-dn01.md"
  printf '# Snag Log\n\n---\n\n- the open seam is still loose\n- a seam%srecords%sfixed%s2026-12-05\n' \
    "$sep" "$sep" "$sep" >"$n/runs/alpha/inbox/snag-log.md"
  rm -f "$n/runs/alpha/run/.shift-armed"
  : >"$n/runs/alpha/run/.ended"
  cp "$n/runs/alpha/inbox/decisions/keep-the-flag-kf01.md" "$p/flag-before.md"
}

file_alpha() {
  local p="$1" shell="$2" mode="$3"
  if [ "$shell" = posix ]; then
    if [ "$mode" = yes ]; then
      run env -u NIGHTSHIFT_RUN bash "$ARCHIVE_SH" --project "$p" --date 2026-12-05 --run alpha --carry-forward
    else
      run env -u NIGHTSHIFT_RUN bash "$ARCHIVE_SH" --project "$p" --date 2026-12-05 --run alpha
    fi
  else
    if [ "$mode" = yes ]; then
      run env -u NIGHTSHIFT_RUN pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-12-05 -Run alpha -CarryForward
    else
      run env -u NIGHTSHIFT_RUN pwsh -NoProfile -NonInteractive -File "$ARCHIVE_PS1" -Project "$p" -Date 2026-12-05 -Run alpha
    fi
  fi
}

# A yes leaves the open records in the project inbox and the answered ones in the archive.
assert_carried() {
  local p="$1" n="$1/.nightshift" arc plan cache
  [ ! -e "$n/runs/alpha" ]
  [ -d "$n/runs/beta" ]
  arc="$(find "$n/archive" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
  [ -n "$arc" ]
  cmp -s "$p/flag-before.md" "$n/inbox/decisions/keep-the-flag-kf01.md"
  [ ! -e "$arc/runs/alpha/inbox/decisions/keep-the-flag-kf01.md" ]
  grep -qF 'Done already' "$arc/runs/alpha/inbox/decisions/done-already-dn01.md"
  grep -qF 'the open seam is still loose' "$n/inbox/snag-log.md"
  if grep -qF 'the open seam is still loose' "$arc/runs/alpha/inbox/snag-log.md"; then
    echo "the open snag was filed"
    return 1
  fi
  grep -qF 'fixed' "$arc/runs/alpha/inbox/snag-log.md"
  plan="$(find "$n/staging/plans" -name '*.md' -type f | head -n 1)"
  grep -qF 'a002' "$plan"
  if grep -qF 'a001' "$plan"; then echo "the ticked item was copied into the plan"; return 1; fi
  grep -qF 'Keep the flag' "$n/decisions.md"
  grep -qF '| live | open |' "$n/decisions.md"
  run bash -c 'set -u; . "$1"; NIGHTSHIFT_RUN=beta ns_parking_entries got "$2"; printf "%s\n" "$got"' _ "$LIB" "$n"
  [ "$status" -eq 0 ]
  cache="$(printf '%s\n' "$output" | tail -n 1)"
  grep -qF 'Keep the flag' "$cache"
}

assert_decided() {
  local p="$1" shell="$2"
  if [ "$shell" = posix ]; then
    run bash "$DECIDE_SH" --project "$p" --by Ada kf01 approve
  else
    run pwsh -NoProfile -NonInteractive -File "$DECIDE_PS1" -Project "$p" -By Ada kf01 approve
  fi
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'ok answer approved kf01 by Ada'
  grep -qF 'status: approved' "$p/.nightshift/inbox/decisions/keep-the-flag-kf01.md"
  grep -qF '| live | approved |' "$p/.nightshift/decisions.md"
}

@test "a yes carries open records forward and ns decide answers one, on both hosts" {
  local shell p
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(layout3 "carry-yes-$shell")"
    seed_alpha "$p" open
    file_alpha "$p" "$shell" yes
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    assert_carried "$p"
    assert_decided "$p" "$shell"
  done
}

@test "a no leaves a run that still has open items, and files a finished run as before, on both hosts" {
  local shell p n arc
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(layout3 "carry-no-$shell")"
    seed_alpha "$p" open
    file_alpha "$p" "$shell" no
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    n="$p/.nightshift"
    [ -f "$n/runs/alpha/punch-list.md" ]
    grep -qF 'a002' "$n/runs/alpha/punch-list.md"
    [ -f "$n/runs/alpha/inbox/decisions/keep-the-flag-kf01.md" ]
    [ ! -e "$n/inbox/decisions/keep-the-flag-kf01.md" ]
    grep -qF 'the open seam is still loose' "$n/runs/alpha/inbox/snag-log.md"
    [ ! -e "$n/inbox/snag-log.md" ]

    p="$(layout3 "carry-finished-$shell")"
    seed_alpha "$p" finished
    file_alpha "$p" "$shell" no
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    n="$p/.nightshift"
    [ ! -e "$n/runs/alpha" ]
    [ ! -e "$n/inbox/decisions" ]
    [ ! -e "$n/inbox/snag-log.md" ]
    arc="$(find "$n/archive" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
    grep -qF 'Keep the flag' "$arc/runs/alpha/inbox/decisions/keep-the-flag-kf01.md"
    grep -qF 'the open seam is still loose' "$arc/runs/alpha/inbox/snag-log.md"
  done
}

@test "unattended filing carries open records forward without the flag, on both hosts" {
  local shell p
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(layout3 "carry-pending-$shell")"
    seed_alpha "$p" open
    printf 'date=2026-12-05\n' >"$p/.nightshift/runs/alpha/run/.pending-filing"
    file_alpha "$p" "$shell" no
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    assert_carried "$p"
  done
}

@test "a carry-forward files a notice with the run, on both hosts" {
  local shell p n arc notice legacy
  notice='the-shift-session-died-nt01.md'
  legacy='revived-again-nt02.md'
  for shell in posix windows; do
    if [ "$shell" = windows ]; then command -v pwsh >/dev/null 2>&1 || continue; fi
    p="$(layout3 "carry-notice-$shell")"
    seed_alpha "$p" open
    n="$p/.nightshift"
    printf '%s\n' '---' 'kind: notice' 'run: alpha' 'during: Item 2 — alpha second.' \
      'created: 2026-12-01 10:00' '---' \
      '# [notice] 2026-12-01 10:00 — the shift session died and the watchman revived it.' \
      >"$n/runs/alpha/inbox/decisions/$notice"
    printf '%s\n' '---' 'kind: decision' 'id: nt02' 'run: alpha' 'item: a002' 'status: open' 'by:' \
      'created: 2026-12-01 10:05' 'answered:' '---' \
      '# [notice] 2026-12-01 10:05 — the shift session died and the watchman revived it again.' \
      >"$n/runs/alpha/inbox/decisions/$legacy"
    file_alpha "$p" "$shell" yes
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    [ -f "$n/inbox/decisions/keep-the-flag-kf01.md" ]
    [ ! -e "$n/inbox/decisions/$notice" ]
    [ ! -e "$n/inbox/decisions/$legacy" ]
    arc="$(find "$n/archive" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
    [ -n "$arc" ]
    grep -qF 'kind: notice' "$arc/runs/alpha/inbox/decisions/$notice"
    grep -qF 'revived it again' "$arc/runs/alpha/inbox/decisions/$legacy"
    [ ! -e "$n/runs/alpha" ]
  done
}

@test "a layout 3 workspace does not migrate its project inbox, and a layout 2 one still moves the old inbox" {
  local p n
  p="$(layout3 carry-migrate-v3)"
  n="$p/.nightshift"
  mkdir -p "$n/inbox"
  printf '# Snag Log\n\n---\n\n- carried already\n' >"$n/inbox/snag-log.md"
  run bash -c 'set -u; . "$1"; . "$2"; ns_migrate_plan "$3"' _ "$LIB" "$MIGRATE_LIB" "$p"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  if printf '%s\n' "$output" | grep -q $'move\tinbox/snag-log.md\t'; then
    echo "layout 3 planned to move the project snag log"
    printf '%s\n' "$output"
    return 1
  fi
  if printf '%s\n' "$output" | grep -q $'move\tinbox\t'; then
    echo "layout 3 planned to move the project inbox"
    printf '%s\n' "$output"
    return 1
  fi

  p="$(new_project carry-migrate-v2)"
  n="$p/.nightshift"
  rm -f "$n/.shift-armed"
  printf '2\n' >"$n/state-version"
  mkdir -p "$n/inbox"
  printf '# Snag Log\n\n---\n\n- still the old inbox\n' >"$n/inbox/snag-log.md"
  printf '# Punch List — alpha\n\n## Items\n- [x] **1. done.**\n' >"$n/punch-list.md"
  run bash -c 'set -u; . "$1"; . "$2"; ns_migrate_plan "$3"' _ "$LIB" "$MIGRATE_LIB" "$p"
  [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
  printf '%s\n' "$output" | grep -q $'move\tinbox\t' || {
    echo "layout 2 did not plan to move the old inbox"
    printf '%s\n' "$output"
    return 1
  }
}

@test "Start's heads-up names the project inbox" {
  grep -qF '.nightshift/inbox/decisions/' "$START_SKILL"
}
