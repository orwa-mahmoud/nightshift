#!/usr/bin/env bats
# migrate-state moves a workspace's state files into the current layout. The layout table is the
# plan: every file found at an earlier path of its key moves to its current path, whatever layout
# the workspace started in. It previews by default, moves only with --apply, refuses while anything
# may be writing, never deletes or overwrites, and writes the marker last.

bats_require_minimum_version 1.5.0

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
MIGRATE="$PLUGIN/runtime/migrate-state.sh"
PS_MIGRATE="$PLUGIN/runtime/windows/migrate-state.ps1"
DOCTOR="$PLUGIN/runtime/doctor.sh"
PREFLIGHT="$PLUGIN/runtime/start-preflight.sh"
MODULE="$PLUGIN/lib/Nightshift.psm1"

fingerprint() {
  (cd "$1" && find . -name .git -prune -o \( -type f -o -type l \) -exec cksum {} \; | LC_ALL=C sort)
}

# v1_site [name] — a version-1 workspace with one of everything the move has to handle: a file of
# each group, the runtime's files, a family folder, a settings block under its old name, the page
# an older layout kept beside the punch list, and links that name moved files from live and
# archived pages alike. Echoes the workspace.
v1_site() {
  local ws="$BATS_TEST_TMPDIR/${1:-v1}" ns
  ns="$ws/.nightshift"
  mkdir -p "$ns/archive/2026-09-24" "$ns/receipts" "$ns/usage" "$ns/usage-abc123" "$ns/evidence"
  printf '1\n' >"$ns/state-version"
  printf '{\n  "report": {\n    "enabled": true,\n    "legacyItemReceipts": true\n  },\n  "watchMinutes": 10\n}\n' >"$ns/rules.json"
  printf '# Punch List\n\n## Items\n\n- [x] **1. done.** Decided in [the lot](parking-lot.md#top).\n' >"$ns/punch-list.md"
  printf '# Parking Lot\n\n- a decision · answered: yes\n\nFiled: [2026-09-24](archive/2026-09-24/parking-lot.md)\n' >"$ns/parking-lot.md"
  printf '# Snag Log\n\n- a snag · fixed\n\nFiled: [2026-09-24](archive/2026-09-24/snag-log.md)\n' >"$ns/snag-log.md"
  printf '# Drafting Table\n\nSee [the parked one](parking-lot.md) and [last night](archive/2026-09-24/punch-list.md).\n\n[log]: shift-log.md "The log"\n\n```\n[not a link](parking-lot.md)\n```\n\nAnd `[code](snag-log.md)` stays.\n' >"$ns/drafting-table.md"
  printf '# Work Orders\n' >"$ns/work-orders.md"
  printf '# Opportunity Map\n' >"$ns/opportunity-map.md"
  printf '# Product Research\n' >"$ns/product-research.md"
  printf '# Shift Log\n- line\n' >"$ns/shift-log.md"
  printf 'scheduled run\n' >"$ns/scheduled.log"
  printf '{}\n' >"$ns/capabilities.json"
  printf 'repository\n' >"$ns/work-mode"
  printf '%s\n' "$ws" >"$ns/work-target"
  printf 'a\tb\n' >"$ns/usage/segments.tsv"
  printf 'a\tb\n' >"$ns/usage-abc123/segments.tsv"
  : >"$ns/evidence/findings.jsonl"
  printf '# Previous report\n' >"$ns/shift-report.md"
  printf '# 1. done.\n\nSee [snags](../snag-log.md) and [the report](../shift-report.md).\n' >"$ns/receipts/a1b2-done.md"
  printf '# Parking Lot\n\n- a decision · answered: yes\n' >"$ns/archive/2026-09-24/parking-lot.md"
  printf '# Snag Log\n\n- a snag · fixed\n' >"$ns/archive/2026-09-24/snag-log.md"
  printf '# Punch List\n' >"$ns/archive/2026-09-24/punch-list.md"
  printf '# Drafting Table\n\nStill open: [the parked one](../../parking-lot.md).\n' >"$ns/archive/2026-09-24/drafting-table.md"
  printf 'stray\n' >"$ns/receipt-item.md"
  printf 'mine\n' >"$ns/owner-notes.txt"
  printf 'shiftId=abc\n' >"$ns/.ended"
  printf '%s' "$ws"
}

# R — the run folder a workspace with one unnamed shift moves into: named by date, as a run with
# no name is.
R="runs/$(date +%Y-%m-%d)"

# plan <workspace> — the plan records, as the command computes them.
plan() {
  bash -c '. "$1"; . "${1%/*}/migrate.sh"; ns_migrate_plan "$2"' _ "$LIB" "$1"
}

# links_resolve <state-dir> — every relative link in every Markdown file resolves, outside code.
links_resolve() {
  local ns="$1" f t dir
  while IFS= read -r f; do
    dir="${f%/*}"
    while IFS= read -r t; do
      t="${t%%#*}"
      [ -n "$t" ] || continue
      case "$t" in *:* | /*) continue ;; esac
      [ -e "$dir/$t" ] || { echo "unresolved: ${f#"$ns"/} -> $t"; return 1; }
    done < <(awk '/^[[:space:]]*```/ { fence = !fence; next } !fence' "$f" | sed 's/`[^`]*`//g' \
      | grep -oE '\]\([^)]*\)|^\[[^]]*\]: *[^ ]+' | sed -E 's/^\]\(//; s/\)$//; s/^\[[^]]*\]: *//')
  done < <(find "$ns" -name .git -prune -o -type f -name '*.md' ! -name '*.original.md' -print)
}

@test "the preview lists every move, rename, link and leftover, and changes no byte" {
  ws="$(v1_site)"
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  for line in \
    "move      punch-list.md -> $R/punch-list.md" \
    "move      receipts -> $R/receipts" \
    "move      parking-lot.md -> $R/inbox/parking-lot.md" \
    "move      snag-log.md -> $R/inbox/snag-log.md" \
    'move      drafting-table.md -> staging/drafting-table.md' \
    'move      work-orders.md -> staging/work-orders.md' \
    'move      opportunity-map.md -> product/opportunity-map.md' \
    'move      product-research.md -> product/product-research.md' \
    "move      shift-report.md -> $R/receipts/previous-report.md" \
    "move      shift-log.md -> $R/run/shift-log.md" \
    'move      work-target -> run/work-target' \
    "move      usage -> $R/run/usage" \
    "move      usage-abc123 -> $R/run/usage-abc123" \
    "move      evidence -> $R/run/evidence" \
    "move      .ended -> $R/run/.ended" \
    'rename    rules.json: report -> receipts' \
    'retire    rules.json: receipts.legacyItemReceipts (no version reads it)' \
    "link      $R/punch-list.md: parking-lot.md#top -> inbox/parking-lot.md#top" \
    "link      staging/drafting-table.md: parking-lot.md -> ../$R/inbox/parking-lot.md" \
    'link      staging/drafting-table.md: archive/2026-09-24/punch-list.md -> ../archive/2026-09-24/punch-list.md' \
    "link      staging/drafting-table.md: shift-log.md -> ../$R/run/shift-log.md" \
    "link      $R/receipts/a1b2-done.md: ../shift-report.md -> previous-report.md" \
    "link      $R/receipts/a1b2-done.md: ../snag-log.md -> ../inbox/snag-log.md" \
    "link      archive/2026-09-24/drafting-table.md: ../../parking-lot.md -> ../../$R/inbox/parking-lot.md" \
    'unknown   owner-notes.txt (no Nightshift file has this name; left in place)' \
    'stray     receipt-item.md' \
    'note      a schedule registered before this move still appends to scheduled.log' \
    'marker    state-version 1 -> 3' \
    'Preview only - nothing was changed. Run it again with --apply'; do
    printf '%s\n' "$output" | grep -qF -- "$line" || { echo "missing: $line"; echo "$output"; return 1; }
  done
  # Text inside a fence or a code span is not a link, and an archived file is never copied aside.
  if printf '%s\n' "$output" | grep -q 'not a link\|code\]'; then return 1; fi
  if printf '%s\n' "$output" | grep -q '^ *original '; then return 1; fi
  [ "$(fingerprint "$ws")" = "$before" ]
}

@test "--apply performs exactly what the preview listed, and the links still resolve" {
  ws="$(v1_site)"
  ns="$ws/.nightshift"
  plan "$ws" >"$BATS_TEST_TMPDIR/plan"
  while IFS="$(printf '\t')" read -r kind a b _; do
    [ "$kind" = move ] || continue
    if [ -f "$ns/$a" ]; then cksum <"$ns/$a" >"$BATS_TEST_TMPDIR/sum.${a//\//_}"; fi
  done <"$BATS_TEST_TMPDIR/plan"
  cp "$ns/archive/2026-09-24/drafting-table.md" "$BATS_TEST_TMPDIR/archived"

  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF 'Applied. Nothing was deleted or overwritten.'

  while IFS="$(printf '\t')" read -r kind a b c; do
    case "$kind" in
      move)
        [ ! -e "$ns/$a" ] || { echo "still at $a"; return 1; }
        [ -e "$ns/$b" ] || { echo "not at $b"; return 1; }
        # A moved file keeps its bytes, but for the links the plan named in it.
        grep -q "^link$(printf '\t')$b$(printf '\t')" "$BATS_TEST_TMPDIR/plan" && continue
        if [ -f "$BATS_TEST_TMPDIR/sum.${a//\//_}" ]; then
          [ "$(cksum <"$ns/$b")" = "$(cat "$BATS_TEST_TMPDIR/sum.${a//\//_}")" ] || { echo "changed: $b"; return 1; }
        fi
        ;;
      link) grep -qF "$c" "$ns/$a" || { echo "not repointed: $a $c"; return 1; } ;;
    esac
  done <"$BATS_TEST_TMPDIR/plan"
  [ "$(cat "$ns/state-version")" = 3 ]
  jq -e '.receipts.enabled == true and (has("report") | not) and (.receipts | has("legacyItemReceipts") | not) and .watchMinutes == 10' "$ns/rules.json"
  # The archived file is repointed in place; no second copy is written beside it.
  [ ! -e "$ns/archive/2026-09-24/drafting-table.original.md" ]
  ! cmp -s "$ns/archive/2026-09-24/drafting-table.md" "$BATS_TEST_TMPDIR/archived" || false
  grep -qF "../../$R/inbox/parking-lot.md" "$ns/archive/2026-09-24/drafting-table.md"
  # Fenced text and code spans are left exactly as written.
  grep -qF '[not a link](parking-lot.md)' "$ns/staging/drafting-table.md"
  grep -qF '`[code](snag-log.md)`' "$ns/staging/drafting-table.md"
  # What no layout names stays where it was.
  [ -f "$ns/owner-notes.txt" ]
  [ -f "$ns/receipt-item.md" ]
  links_resolve "$ns"
}

@test "plain-text paths in the moved punch list, parking lot and snag log are rewritten, and apply points at the history section" {
  local ws ns before punch
  ws="$BATS_TEST_TMPDIR/plain"
  ns="$ws/.nightshift"
  mkdir -p "$ns/archive/2026-09-24"
  printf '1\n' >"$ns/state-version"
  printf '%s\n' '# Punch List' '' '## Items' '' \
    '- [x] **1. done.** Decided in [the lot](parking-lot.md#top). See parking-lot.md. The log is `shift-log.md`.' '' \
    '```' 'parking-lot.md' '```' >"$ns/punch-list.md"
  printf '%s\n' '# Parking Lot' '' '- a decision, answered: yes. Noted in shift-log.md.' '' \
    'Filed: [2026-09-24](archive/2026-09-24/parking-lot.md)' >"$ns/parking-lot.md"
  printf '%s\n' '# Snag Log' '' '- a snag, fixed. Recorded in shift-log.md.' >"$ns/snag-log.md"
  printf '%s\n' '# Shift Log' '- line' >"$ns/shift-log.md"
  printf '%s\n' '# Punch List' '' 'see parking-lot.md' >"$ns/archive/2026-09-24/punch-list.md"
  printf '%s\n' '# Parking Lot' '' '- a decision, answered: yes' >"$ns/archive/2026-09-24/parking-lot.md"

  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  for line in \
    "path      $R/punch-list.md: parking-lot.md -> inbox/parking-lot.md" \
    "path      $R/punch-list.md: shift-log.md -> run/shift-log.md" \
    "path      $R/inbox/parking-lot.md: shift-log.md -> ../run/shift-log.md" \
    "path      $R/inbox/snag-log.md: shift-log.md -> ../run/shift-log.md"; do
    printf '%s\n' "$output" | grep -qF -- "$line" || { echo "missing: $line"; echo "$output"; return 1; }
  done
  # A fence is quoted text, and an archived copy is not the file that moved.
  if printf '%s\n' "$output" | grep -qF 'path      archive/'; then echo "$output"; return 1; fi
  if printf '%s\n' "$output" | grep -qF 'Bring old records up to date'; then echo "preview told the model"; return 1; fi
  [ "$(fingerprint "$ws")" = "$before" ]

  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF 'Bring old records up to date: follow the "Bring old records up to date" section of the Archive skill. It lists what to fill in and where each fact may come from.'
  punch="$(cat "$ns/$R/punch-list.md")"
  printf '%s\n' "$punch" | grep -qF 'See inbox/parking-lot.md.'
  printf '%s\n' "$punch" | grep -qF 'The log is `run/shift-log.md`.'
  printf '%s\n' "$punch" | grep -qF '](inbox/parking-lot.md#top)'
  # The fenced line is the only one that still ends in the old name.
  [ "$(printf '%s\n' "$punch" | grep -c 'parking-lot\.md$')" -eq 1 ]
  grep -qF 'Noted in ../run/shift-log.md.' "$ns/$R/inbox/parking-lot.md"
  grep -qF 'Recorded in ../run/shift-log.md.' "$ns/$R/inbox/snag-log.md"
  grep -qF 'see parking-lot.md' "$ns/archive/2026-09-24/punch-list.md"
  [ ! -e "$ns/archive/history-index.md" ]
  links_resolve "$ns"

  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'nothing to do'
  if printf '%s\n' "$output" | grep -qF 'Bring old records up to date'; then echo "$output"; return 1; fi
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -qF 'Bring old records up to date'; then echo "$output"; return 1; fi
  [ "$(fingerprint "$ws")" = "$before" ]
}

@test "a rules file that does not read is a conflict, never a setting to retire" {
  p="$(new_project migrate-torn-rules)"
  printf '{ "watchMinutes": 10, }\n' >"$p/.nightshift/rules.json"
  run bash "$MIGRATE" --project "$p"
  printf '%s\n' "$output" | grep -qF 'is not readable JSON'
  if printf '%s\n' "$output" | grep -qF 'retire'; then
    printf '%s\n' "$output"
    return 1
  fi
}

@test "a second run finds nothing to do and changes nothing" {
  ws="$(v1_site)"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'Every file is where the current layout keeps it; nothing to do.'
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  [ "$(fingerprint "$ws")" = "$before" ]
}

@test "a rerun after an interrupted move finishes it and repoints what the first run moved" {
  ws="$(v1_site)"
  ns="$ws/.nightshift"
  # What an interrupted run leaves: some renames made, their links not yet written, the marker not.
  mkdir -p "$ns/inbox" "$ns/run"
  mv "$ns/parking-lot.md" "$ns/inbox/parking-lot.md"
  mv "$ns/shift-log.md" "$ns/run/shift-log.md"
  [ "$(cat "$ns/state-version")" = 1 ]
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF "link      $R/punch-list.md: parking-lot.md#top -> inbox/parking-lot.md#top"
  printf '%s\n' "$output" | grep -qF "link      staging/drafting-table.md: shift-log.md -> ../$R/run/shift-log.md"
  if printf '%s\n' "$output" | grep -qF 'move      parking-lot.md'; then return 1; fi
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(cat "$ns/state-version")" = 3 ]
  [ -f "$ns/staging/drafting-table.md" ]
  links_resolve "$ns"
}

@test "an armed workspace is refused and nothing changes" {
  ws="$(v1_site)"
  : >"$ws/.nightshift/.shift-armed"
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse    the shift is armed (.shift-armed) - clock out, or run Reset, first'
  printf '%s\n' "$output" | grep -qF 'Refused - nothing was changed.'
  [ "$(fingerprint "$ws")" = "$before" ]
}

@test "a live watchman and a held lock are each refused by name" {
  ws="$(v1_site)"
  sleep 60 &
  pid=$!
  printf '%s\n' "$pid" >"$ws/.nightshift/.watchman"
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws" --apply
  kill "$pid" 2>/dev/null || :
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF "refuse    a watchman is running (pid $pid, .watchman)"
  [ "$(fingerprint "$ws")" = "$before" ]

  rm -f "$ws/.nightshift/.watchman"
  mkdir "$ws/.nightshift/.lock.d"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'refuse    a lock is held (.lock.d)'
  [ "$(cat "$ws/.nightshift/state-version")" = 1 ]
  [ -f "$ws/.nightshift/parking-lot.md" ]
}

@test "a lock held in the run folder a cut-short move is finishing is refused on both hosts" {
  ws="$(v1_site run-lock)"
  # A move cut short left the run folder, and something in it still holds the run's lease lock.
  mkdir -p "$ws/.nightshift/$R/run/.lease-lock.d"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF "refuse    a lock is held ($R/run/.lease-lock.d)"
  [ "$(cat "$ws/.nightshift/state-version")" = 1 ]
  if command -v pwsh >/dev/null 2>&1; then
    run pwsh -NoProfile -NonInteractive -File "$PS_MIGRATE" -Project "$ws" -Apply
    [ "$status" -eq 1 ]
    printf '%s\n' "$output" | grep -qF "refuse    a lock is held ($R/run/.lease-lock.d)"
  fi
  # Without it, nothing of a run holds the move back.
  rmdir "$ws/.nightshift/$R/run/.lease-lock.d"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  if printf '%s\n' "$output" | grep -q '^refuse'; then return 1; fi
}

@test "a file at both paths with different content is refused by name, the same bytes are left" {
  ws="$(v1_site)"
  ns="$ws/.nightshift"
  mkdir -p "$ns/inbox"
  printf 'a different parking lot\n' >"$ns/inbox/parking-lot.md"
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 5 ]
  printf '%s\n' "$output" | grep -qF "conflict  parking-lot.md and $R/inbox/parking-lot.md are both there and differ - keep one by hand"
  [ "$(fingerprint "$ws")" = "$before" ]

  cp "$ns/parking-lot.md" "$ns/inbox/parking-lot.md"
  cp "$ns/parking-lot.md" "$BATS_TEST_TMPDIR/left"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF "leave     parking-lot.md (the same content is already at $R/inbox/parking-lot.md)"
  # Nothing is deleted: the copy left behind stays as it was, and the one in place has its links
  # written for where it sits.
  cmp -s "$ns/parking-lot.md" "$BATS_TEST_TMPDIR/left"
  grep -qF '](../../../archive/2026-09-24/parking-lot.md)' "$ns/$R/inbox/parking-lot.md"
  links_resolve "$ns"
  # The two still hold the same content, so a rerun leaves them as they are.
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF "leave     parking-lot.md (the same content is already at $R/inbox/parking-lot.md)"
  [ "$(fingerprint "$ws")" = "$before" ]
}

@test "the older report page and settings move, including onto an existing page and without jq or python3" {
  ws="$(v1_site)"
  ns="$ws/.nightshift"
  printf '# A different previous report\n' >"$ns/receipts/previous-report.md"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 5 ]
  printf '%s\n' "$output" | grep -qF "conflict  shift-report.md and $R/receipts/previous-report.md are both there and differ"
  [ -f "$ns/shift-report.md" ]

  cp "$ns/shift-report.md" "$ns/receipts/previous-report.md"
  printf '{\n  "report": {\n    "enabled": false\n  },\n  "receipts": {\n    "enabled": false\n  }\n}\n' >"$ns/shift-policy.json"
  # Every tool the move needs, and neither JSON tool.
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  for tool in bash sh awk sed grep cat cp mv mkdir rm mktemp find sort tr cmp ls tail head cksum \
    dirname basename date ps kill env printf wc cut uname id readlink stat touch; do
    t="$(command -v "$tool" 2>/dev/null)" || continue
    ln -s "$t" "$bin/$tool"
  done
  run env PATH="$bin" bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF "leave     shift-report.md (the same content is already at $R/receipts/previous-report.md)"
  printf '%s\n' "$output" | grep -qF "drop      $R/run/shift-policy.json: report (the same value is already under receipts)"
  grep -q '"receipts"' "$ns/rules.json"
  if grep -q '"report"\|legacyItemReceipts' "$ns/rules.json"; then return 1; fi
  if grep -q '"report"' "$ns/$R/run/shift-policy.json"; then return 1; fi
  [ "$(cat "$ns/state-version")" = 3 ]
}

@test "settings present under both names with different values are refused by name" {
  ws="$(v1_site)"
  printf '{\n  "report": {\n    "enabled": true\n  },\n  "receipts": {\n    "enabled": false\n  }\n}\n' >"$ws/.nightshift/rules.json"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 5 ]
  printf '%s\n' "$output" | grep -qF 'conflict  rules.json holds both report and receipts with different values'
  [ "$(cat "$ws/.nightshift/state-version")" = 1 ]
}

@test "a legacy workspace with no marker moves too, and a new one is born in the current layout" {
  ws="$(v1_site)"
  rm -f "$ws/.nightshift/state-version"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'marker    state-version 0 -> 3'
  [ "$(cat "$ws/.nightshift/state-version")" = 3 ]

  fresh="$BATS_TEST_TMPDIR/fresh"
  mkdir -p "$fresh"
  run bash "$PLUGIN/runtime/scaffold.sh" --project "$fresh"
  [ "$status" -eq 0 ]
  [ "$(cat "$fresh/.nightshift/state-version")" = 3 ]
  run bash "$MIGRATE" --project "$fresh"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'nothing to do'
}

@test "the receipts repository gets /run/ left out, on a last line with no newline too" {
  ws="$(v1_site)"
  ns="$ws/.nightshift"
  printf 'STOP\n.stall' >"$ns/.gitignore"
  git -C "$ns" init -q
  run bash "$MIGRATE" --project "$ws"
  printf '%s\n' "$output" | grep -qF 'ignore    .gitignore: add /run/'
  printf '%s\n' "$output" | grep -qF 'note      the receipts repository shows each move once you commit'
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  [ "$(cat "$ns/.gitignore")" = "$(printf 'STOP\n.stall\n/run/')" ]
  run bash "$MIGRATE" --project "$ws"
  if printf '%s\n' "$output" | grep -qF 'ignore'; then return 1; fi
}

@test "a rules file written before the schema moved gets its \$schema URL written again, in place" {
  ws="$BATS_TEST_TMPDIR/schema"
  mkdir -p "$ws"
  run bash "$PLUGIN/runtime/scaffold.sh" --project "$ws"
  [ "$status" -eq 0 ]
  old="$(cat "$PLUGIN/lib/rules-schema-previous.txt")"
  new="$(jq -r '."$schema"' "$PLUGIN/config/nightshift-rules-template.json")"
  printf '{\n  "$schema": "%s",\n  "watchMinutes": 7\n}\n' "$old" >"$ws/.nightshift/rules.json"
  run bash "$DOCTOR" --project "$ws"
  printf '%s\n' "$output" | grep -qF "rules.json \$schema -> $new"
  run bash "$MIGRATE" --project "$ws"
  printf '%s\n' "$output" | grep -qF "schema    rules.json: \$schema -> $new"
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ]
  [ "$(cat "$ws/.nightshift/rules.json")" = "$(printf '{\n  "$schema": "%s",\n  "watchMinutes": 7\n}' "$new")" ]
  run bash "$MIGRATE" --project "$ws"
  if printf '%s\n' "$output" | grep -qF 'schema    '; then return 1; fi
}

@test "Doctor names each file's old and new path, changes nothing, and waits while armed" {
  ws="$(v1_site)"
  before="$(fingerprint "$ws")"
  run bash "$DOCTOR" --project "$ws"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'state version 1 (keeps every state file at the top of .nightshift/)'
  printf '%s\n' "$output" | grep -qF "[confirm] move the state files into layout 3: punch-list.md -> $R/punch-list.md, receipts -> $R/receipts, shift-report.md -> $R/receipts/previous-report.md, parking-lot.md -> $R/inbox/parking-lot.md, snag-log.md -> $R/inbox/snag-log.md"
  printf '%s\n' "$output" | grep -qF ".ended -> $R/run/.ended"
  printf '%s\n' "$output" | grep -qF 'nothing is deleted or overwritten. Preview it with'
  printf '%s\n' "$output" | grep -qF 'migrate-state.sh, then run it again with --apply'
  [ "$(fingerprint "$ws")" = "$before" ]

  : >"$ws/.nightshift/.shift-armed"
  run bash "$DOCTOR" --project "$ws"
  printf '%s\n' "$output" | grep -qF 'the move into layout 3 waits: the shift is armed (.shift-armed)'
  printf '%s\n' "$output" | grep -qF '[blocked] move the state files into layout 3:'
}

@test "Start warns once on a version-1 workspace and arms as usual" {
  ws="$(v1_site start)"
  rm -f "$ws/.nightshift/.ended"
  add_repo "$ws" repo
  printf '%s\n' "$ws/repo" >"$ws/.nightshift/work-target"
  printf '## Items\n- [ ] **1. work.**\n' >"$ws/.nightshift/punch-list.md"
  cp "$RULES_TEMPLATE" "$ws/.nightshift/rules.json"
  run bash "$PREFLIGHT" --project "$ws" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(printf '%s\n' "$output" | grep -c '^warn state-version')" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'warn state-version 1 keeps every state file at the top of .nightshift/ - Doctor offers the move to version 3'
  [ "$(cat "$ws/.nightshift/state-version")" = 1 ]
  [ -f "$ws/.nightshift/parking-lot.md" ]
}

@test "an armed version-1 workspace stays guarded by the upgraded hooks" {
  p="$(new_project)"
  printf '1\n' >"$p/.nightshift/state-version"
  punch_open "$p"
  run gate "$p"
  is_block "$output"
  run hardhat_bash "$p" 'rm .nightshift/.shift-armed'
  is_deny "$output"
  run hardhat_bash "$p" "printf x > $p/.nightshift/rules.json"
  is_deny "$output"
  [ -f "$p/.nightshift/.shift-armed" ]
  [ ! -d "$p/.nightshift/run" ]
}

@test "a version-2 workspace keeps its runtime files in run/ and the hooks guard them there" {
  p="$(new_project v2)"
  rm -f "$p/.nightshift/.shift-armed"
  printf '2\n' >"$p/.nightshift/state-version"
  mkdir -p "$p/.nightshift/run"
  : >"$p/.nightshift/run/.shift-armed"
  punch_open "$p"
  run gate "$p"
  is_block "$output"
  [ -f "$p/.nightshift/run/.shift-session" ]
  [ ! -e "$p/.nightshift/.shift-session" ]
  run hardhat_bash "$p" 'rm .nightshift/run/.shift-armed'
  is_deny "$output"
  run hardhat_bash "$p" 'rm -rf .nightshift/run'
  is_deny "$output"
  [ -f "$p/.nightshift/run/.shift-armed" ]
  punch_done "$p"
  run gate "$p"
  [ "$status" -eq 0 ]
  [ -f "$p/.nightshift/run/.ended" ]
  [ ! -e "$p/.nightshift/.ended" ]
}

@test "ns path answers from the workspace's own layout" {
  ws="$(cd -P "$(v1_site)" && pwd)"
  run bash "$PLUGIN/runtime/path.sh" --project "$ws" parking-lot armed usage-shift
  [ "$status" -eq 0 ]
  [ "$output" = "$(printf '%s\n%s\n%s' "$ws/.nightshift/parking-lot.md" "$ws/.nightshift/.shift-armed" "$ws/.nightshift/usage-")" ]
  run bash "$PLUGIN/runtime/path.sh" --project "$ws" inbox
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF 'path: layout 1 has no inbox'
  printf '2\n' >"$ws/.nightshift/state-version"
  run bash "$PLUGIN/runtime/path.sh" --project "$ws" parking-lot armed
  [ "$output" = "$(printf '%s\n%s' "$ws/.nightshift/inbox/parking-lot.md" "$ws/.nightshift/run/.shift-armed")" ]
}

@test "no hook, watchman or runtime script spells a state path itself" {
  moved='punch-list\.md|rules\.json|state-version|STOP|receipts|archive|support|parking-lot\.md|snag-log\.md|drafting-table\.md|work-orders\.md|opportunity-map\.md|product-research\.md|shift-log\.md|scheduled\.log|shift-policy\.json|capabilities\.json|work-target|work-mode|deadline|\.shift-[a-z]+|\.ended|\.pending-filing|\.stall|\.notified|\.session-end|\.watchman|\.watch-reason|\.mint-failed|\.lock\.d|\.lease-lock\.d|\.mutex-scope|usage|evidence|provision-[a-z]+'
  inline="(\\\$NS|\\\$ns|\\.nightshift)[\"}']?[/\\\\]($moved)"
  cd "$PLUGIN"
  hits="$(git ls-files 'hooks/**' 'runtime/**' 'lib/**' | grep -E '\.(sh|ps1|psm1|awk|jq)$' \
    | xargs grep -nE "$inline" | grep -vE '^[^:]+:[0-9]+:[[:space:]]*#' || true)"
  [ -z "$hits" ] || { echo "$hits"; return 1; }
  # Skill commands name a key; a moved path is never built inline in one.
  hits="$(git ls-files 'skills/**/*.md' | xargs grep -nE "^(touch|rm|mv|cat|mkdir|New-Item|Remove-Item) .*$inline" || true)"
  [ -z "$hits" ] || { echo "$hits"; return 1; }
}

@test "bash and PowerShell plan, render and apply the same move" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  a="$(v1_site bash-side)"
  b="$(v1_site pwsh-side)"
  printf 'fixed\n' >"$a/.nightshift/work-target"
  printf 'fixed\n' >"$b/.nightshift/work-target"
  plan "$a" | sed "s#$a#WS#g" >"$BATS_TEST_TMPDIR/bash.plan"
  pwsh -NoProfile -NonInteractive -Command "Import-Module '$MODULE' -Force -DisableNameChecking; foreach (\$r in (Get-NSMigrationPlan '$b').Records) { [Console]::Out.Write(\$r + \"\`n\") }" \
    | sed "s#$b#WS#g" >"$BATS_TEST_TMPDIR/pwsh.plan"
  diff "$BATS_TEST_TMPDIR/bash.plan" "$BATS_TEST_TMPDIR/pwsh.plan"
  run bash "$MIGRATE" --project "$a" --apply
  [ "$status" -eq 0 ]
  run pwsh -NoProfile -NonInteractive -File "$PS_MIGRATE" -Project "$b" -Apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  diff -r "$a/.nightshift" "$b/.nightshift"
}

# v2_site [name] — a version-2 workspace with a live shift: an open item, a parked decision, and a
# receipt that links to the decision. Echoes the workspace.
v2_site() {
  local ws ns
  ws="$(new_project "${1:-v2live}")"
  ns="$ws/.nightshift"
  rm -f "$ns/.shift-armed"
  printf '2\n' >"$ns/state-version"
  mkdir -p "$ns/inbox" "$ns/receipts" "$ns/run" "$ns/staging"
  printf '# Punch List — Export CSV\n\n## Items\n\n- [ ] **1. Stream it.** <!-- id: ab12 -->\n' >"$ns/punch-list.md"
  printf '# Parking Lot\n\n- Which format · default CSV · the simplest\n' >"$ns/inbox/parking-lot.md"
  printf '# Snag Log\n' >"$ns/inbox/snag-log.md"
  printf '# 1. Stream it.\n\nSee [the decision](../inbox/parking-lot.md).\n' >"$ns/receipts/01-stream-it-ab12.md"
  printf '# Shift Log\n- started\n' >"$ns/run/shift-log.md"
  printf '# Drafting Table\n' >"$ns/staging/drafting-table.md"
  printf '%s' "$ws"
}

@test "a version-2 site's live shift moves into one run folder with every file intact" {
  ws="$(v2_site)"
  ns="$ws/.nightshift"
  before="$(fingerprint "$ws")"
  run bash "$MIGRATE" --project "$ws"
  [ "$status" -eq 0 ]
  for line in \
    'move      punch-list.md -> runs/export-csv/punch-list.md' \
    'move      receipts -> runs/export-csv/receipts' \
    'move      inbox -> runs/export-csv/inbox' \
    'move      run/shift-log.md -> runs/export-csv/run/shift-log.md' \
    'marker    state-version 2 -> 3'; do
    printf '%s\n' "$output" | grep -qF -- "$line" || { echo "missing: $line"; echo "$output"; return 1; }
  done
  # The preview moves nothing.
  [ "$(fingerprint "$ws")" = "$before" ]

  for f in punch-list.md inbox/parking-lot.md inbox/snag-log.md receipts/01-stream-it-ab12.md run/shift-log.md; do
    cksum <"$ns/$f" >"$BATS_TEST_TMPDIR/sum.${f//\//_}"
  done
  run bash "$MIGRATE" --project "$ws" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(cat "$ns/state-version")" = 3 ]
  for f in punch-list.md inbox/parking-lot.md inbox/snag-log.md receipts/01-stream-it-ab12.md run/shift-log.md; do
    [ ! -e "$ns/$f" ] || { echo "still at $f"; return 1; }
    [ "$(cksum <"$ns/runs/export-csv/$f")" = "$(cat "$BATS_TEST_TMPDIR/sum.${f//\//_}")" ] || { echo "changed: $f"; return 1; }
  done
  [ -f "$ns/staging/drafting-table.md" ]
  links_resolve "$ns"
  # The shift's files resolve inside its run folder, and the open item is still open there.
  run bash -c '. "$1"; ns_layout_path "$2" punch-list' _ "$LIB" "$ns"
  [ "$output" = "$ns/runs/export-csv/punch-list.md" ]
  grep -qF -- '- [ ] **1. Stream it.**' "$ns/runs/export-csv/punch-list.md"
}

@test "each runs.layout value names a run folder the way archive.layout names an archive folder" {
  for layout in date shift name date-name; do
    p="$(new_project "names-$layout")"
    rm -f "$p/.nightshift/.shift-armed"
    jq --arg l "$layout" '.archive.layout = $l | .runs.layout = $l' "$p/.nightshift/rules.json" >"$p/rules.new"
    mv "$p/rules.new" "$p/.nightshift/rules.json"
    run bash -c '. "$1"; ns_run_dir "$2" 2026-11-26 abc "Export CSV"' _ "$LIB" "$p"
    [ "$status" -eq 0 ]
    run_name="${output##*/}"
    run bash -c '. "$1"; ns_archive_dir "$2" 2026-11-26 abc "Export CSV"' _ "$LIB" "$p"
    [ "$status" -eq 0 ]
    [ "$run_name" = "${output##*/}" ] || { echo "$layout: run $run_name, archive ${output##*/}"; return 1; }
    [ -d "$p/.nightshift/runs/$run_name" ]
  done
  # A second run that would take a taken name gets the next one, as a second shift's archive does.
  p="$(new_project names-again)"
  jq '.runs.layout = "date"' "$p/.nightshift/rules.json" >"$p/rules.new" && mv "$p/rules.new" "$p/.nightshift/rules.json"
  run bash -c '. "$1"; ns_run_dir "$2" 2026-11-26 one ""; echo; ns_run_dir "$2" 2026-11-26 two ""' _ "$LIB" "$p"
  [ "$(printf '%s\n' "$output" | sed 's|.*/||' | tr '\n' ' ')" = '2026-11-26 2026-11-26-shift-2 ' ]
  # With no runs block the plan's name names the run, and an unnamed run falls back to the date.
  jq 'del(.runs)' "$p/.nightshift/rules.json" >"$p/rules.new" && mv "$p/rules.new" "$p/.nightshift/rules.json"
  run bash -c '. "$1"; ns_runs_layout "$2"' _ "$LIB" "$p"
  [ "$output" = name ]
}

@test "native Windows moves a version-2 site and names run folders the same way" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  a="$(v2_site v2-bash)"
  b="$(v2_site v2-pwsh)"
  run bash "$MIGRATE" --project "$a" --apply
  [ "$status" -eq 0 ]
  run pwsh -NoProfile -NonInteractive -File "$PS_MIGRATE" -Project "$b" -Apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  diff -r -x .git "$a/.nightshift" "$b/.nightshift"
  for layout in date shift name date-name; do
    p="$(new_project "ps-names-$layout")"
    jq --arg l "$layout" '.runs.layout = $l' "$p/.nightshift/rules.json" >"$p/rules.new"
    mv "$p/rules.new" "$p/.nightshift/rules.json"
    bash_name="$(bash -c '. "$1"; ns_run_dir "$2" 2026-11-26 abc "Export CSV"' _ "$LIB" "$p")"
    rm -rf "$p/.nightshift/runs"
    ps_name="$(pwsh -NoProfile -NonInteractive -Command "Import-Module '$MODULE' -Force -DisableNameChecking; Get-NSRunDir '$p' '2026-11-26' 'abc' 'Export CSV'")"
    [ "${bash_name##*/}" = "${ps_name##*/}" ] || { echo "$layout: $bash_name vs $ps_name"; return 1; }
  done
}

# records_site [name] — a version-3 workspace of two live runs and one filed run, each started from a
# plan that left staging but whose record stayed there, plus a plan still staged with its record and a
# record whose run is gone. Each run page links to its record. Echoes the workspace.
records_site() {
  local ws="$BATS_TEST_TMPDIR/${1:-records}" ns r filed dot=' · '
  ns="$ws/.nightshift"
  filed="$ns/archive/2026-12-01-done/runs/done-run"
  mkdir -p "$ns/staging/records" "$ns/staging/plans" "$filed"
  printf '3\n' >"$ns/state-version"
  cp "$RULES_TEMPLATE" "$ns/rules.json"
  for r in live-a live-b; do
    mkdir -p "$ns/runs/$r/run"
    printf '# Punch List — %s\n\n## Items\n\n- [ ] **1. Do it.**\n' "$r" >"$ns/runs/$r/punch-list.md"
    printf '# %s\n\n## Records\n\n- [Plan record](../../staging/records/%s.md)\n' "$r" "$r" >"$ns/runs/$r/README.md"
    printf '# Record — %s\n\n- started%sAnn%s2026-12-01 09:00 (UTC+04:00)%srevision a.b.c%srun %s\n' \
      "$r" "$dot" "$dot" "$dot" "$dot" "$r" >"$ns/staging/records/$r.md"
  done
  printf '# done-run\n\n## Records\n\n- [Plan record](../../../../staging/records/done.md)\n' >"$filed/README.md"
  printf '# Record — Done\n\n- started%sAnn%s2026-11-30 09:00 (UTC+04:00)%srevision a.b.c%srun done-run\n' \
    "$dot" "$dot" "$dot" "$dot" >"$ns/staging/records/done.md"
  printf '# Punch List — Waiting\n\n## Items\n\n- [ ] **1. Wait.**\n' >"$ns/staging/plans/waiting.md"
  printf '# Record — Waiting\n\n- started%sAnn%s2026-11-29 09:00 (UTC+04:00)%srevision a.b.c%srun live-b\n' \
    "$dot" "$dot" "$dot" "$dot" >"$ns/staging/records/waiting.md"
  printf '# Record — Gone\n\n- started%sAnn%s2026-11-28 09:00 (UTC+04:00)%srevision a.b.c%srun gone-run\n' \
    "$dot" "$dot" "$dot" "$dot" >"$ns/staging/records/gone.md"
  printf '%s' "$ws"
}

@test "a plan record a started run left in staging joins that run, live or filed, and its page links to it" {
  w="$(records_site)"
  ns="$w/.nightshift"
  before="$(fingerprint "$ns")"
  run bash "$MIGRATE" --project "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(fingerprint "$ns")" = "$before" ]
  printf '%s\n' "$output" | grep -qxF '  move      staging/records/live-a.md -> runs/live-a/plan-record.md'
  printf '%s\n' "$output" | grep -qxF '  move      staging/records/done.md -> archive/2026-12-01-done/runs/done-run/plan-record.md'
  printf '%s\n' "$output" | grep -qxF '  note      staging/records/gone.md stays: run gone-run has no single live or filed folder to take it'
  ! printf '%s\n' "$output" | grep -q 'waiting.md' || false
  run bash "$MIGRATE" --project "$w" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  for r in live-a live-b; do
    grep -q "run $r\$" "$ns/runs/$r/plan-record.md"
    grep -qxF -- '- [Plan record](plan-record.md)' "$ns/runs/$r/README.md"
  done
  grep -q 'run done-run$' "$ns/archive/2026-12-01-done/runs/done-run/plan-record.md"
  grep -qxF -- '- [Plan record](plan-record.md)' "$ns/archive/2026-12-01-done/runs/done-run/README.md"
  [ "$(cd "$ns/staging/records" && ls)" = "gone.md
waiting.md" ]
  after="$(fingerprint "$ns")"
  run bash "$MIGRATE" --project "$w" --apply
  [ "$status" -eq 0 ]
  [ "$(fingerprint "$ns")" = "$after" ]
}

@test "a workspace of several runs migrates, and a file an older layout left outside every run stays, named" {
  w="$(records_site leftover)"
  mkdir -p "$w/.nightshift/run"
  printf 'old output\n' >"$w/.nightshift/run/worker-output.log"
  run bash "$MIGRATE" --project "$w" --apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qxF '  note      run/worker-output.log stays: runs/ holds several runs, so it has no single run to move into'
  [ -f "$w/.nightshift/run/worker-output.log" ]
  [ -f "$w/.nightshift/runs/live-a/plan-record.md" ]
}

@test "bash and PowerShell plan and apply the same plan-record moves" {
  command -v pwsh >/dev/null 2>&1 || skip 'pwsh is not installed'
  a="$(records_site bash-records)"
  b="$(records_site pwsh-records)"
  plan "$a" | sed "s#$a#WS#g" >"$BATS_TEST_TMPDIR/bash.plan"
  pwsh -NoProfile -NonInteractive -Command "Import-Module '$MODULE' -Force -DisableNameChecking; foreach (\$r in (Get-NSMigrationPlan '$b').Records) { [Console]::Out.Write(\$r + \"\`n\") }" \
    | sed "s#$b#WS#g" >"$BATS_TEST_TMPDIR/pwsh.plan"
  diff "$BATS_TEST_TMPDIR/bash.plan" "$BATS_TEST_TMPDIR/pwsh.plan"
  run bash "$MIGRATE" --project "$a" --apply
  [ "$status" -eq 0 ]
  run pwsh -NoProfile -NonInteractive -File "$PS_MIGRATE" -Project "$b" -Apply
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  diff -r "$a/.nightshift" "$b/.nightshift"
}
