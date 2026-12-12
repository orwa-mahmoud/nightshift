#!/usr/bin/env bats
# Each parked decision is one file. A parking-lot bullet below the rule, answered or still open,
# becomes that file, and a second build leaves the files and the page as they are.

bats_require_minimum_version 1.5.0

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"

lib() { bash -c 'set -u; . "$1"; shift; "$@"' _ "$LIB" "$@"; }

field() { lib ns_record_header_get "$1" "$2"; }

title_of() {
  lib ns_record_header_body "$1" | awk 'NR == 1 { sub(/^# /, ""); print; exit }'
}

# decision_dir <project> — layout 3 with one run, and the parking lot's path.
decision_dir() {
  local proj="$1" ns
  ns="$proj/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/export-csv/inbox"
  lib ns_layout_path "$ns" parking-lot
}

file_titled() {
  local dir="$1" title="$2" cand
  for cand in "$dir"/*.md; do
    [ -f "$cand" ] && [ ! -L "$cand" ] || continue
    [ "$(title_of "$cand")" = "$title" ] || continue
    printf '%s\n' "$cand"
    return 0
  done
  return 1
}

# The id lives at the end of the file name. A new file does not repeat it in the header.
file_id() {
  local base="${1##*/}"
  base="${base%.md}"
  printf '%s' "${base##*-}"
}

@test "a lot with open, answered, rejected and wrapped entries becomes one file each" {
  proj="$(new_project decision-import)"
  ns="$proj/.nightshift"
  lot="$(decision_dir "$proj")"
  dir="$(lib ns_layout_path "$ns" parked)"
  sep="$(printf ' \302\267 ')"
  open_title='Keep the old export format'
  wrapped_title='Ship the parser behind a flag because the CLI cannot complete anywhere but a strict shell today'
  rejected_title='Drop the legacy header'
  ignored_title='Skip the rename'
  fixed_title='The retry loop'
  trade_title='Take the slower path'
  {
    printf '%s\n' \
      "- Leave this above the rule${sep}default skip it${sep}the early one stays put" \
      '' \
      'A note above the rule stays on the page.' \
      '' \
      '---' \
      '' \
      "- ${open_title}${sep}default CSV${sep}existing files still open" \
      '  Default: CSV, because existing files still open' \
      '  Rollback: revert the export commit' \
      '- Ship the parser behind a flag because the CLI cannot' \
      "  complete anywhere but a strict shell today${sep}default flag off${sep}answered by ada: ship it dark" \
      '  Default: flag off until the other path lands' \
      '  Rollback: delete the flag' \
      "- ${rejected_title}${sep}default keep${sep}rejected-because: callers still send it" \
      '  Default: keep the header' \
      '  Rollback: remove the header in one commit' \
      "- ${ignored_title}${sep}default leave the name${sep}ignored the docs already moved" \
      "- ${fixed_title}${sep}default leave it${sep}fixed in ab12cd" \
      "- ${trade_title}${sep}default the slow path${sep}accepted-tradeoff: the fast one drops rows" \
      '' \
      'Needs a human for the brand colour, written as a paragraph.'
  } >"$lot"

  lib ns_decision_page "$ns"
  cp "$lot" "$BATS_TEST_TMPDIR/lot-before"
  case "$dir" in
    */runs/export-csv/inbox/decisions) ;;
    *) echo "$dir"; return 1 ;;
  esac

  n=0
  seen=' '
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    n=$((n + 1))
    [ "$(field "$f" kind)" = decision ]
    [ "$(field "$f" run)" = export-csv ]
    [ -z "$(field "$f" item)" ]
    [ -z "$(field "$f" id)" ]
    ! grep -q '^id:' "$f" || false
    [ -n "$(field "$f" created)" ]
    if [ "$(field "$f" status)" = open ]; then
      [ -z "$(field "$f" answered)" ]
      ! grep -q '^answered:' "$f" || false
      ! grep -q '^by:' "$f" || false
    else
      [ -n "$(field "$f" answered)" ]
    fi
    id="$(file_id "$f")"
    case "$id" in
      [a-z][a-z0-9][a-z0-9][a-z0-9]) ;;
      *) echo "$id"; return 1 ;;
    esac
    case " $seen " in
      *" $id "*) echo "$id"; return 1 ;;
    esac
    seen="$seen$id "
    base="$(basename "$f")"
    case "$base" in
      *-"$id".md) ;;
      *) echo "$base"; return 1 ;;
    esac
  done
  [ "$n" -eq 6 ] || { echo "files $n"; return 1; }

  openf="$(file_titled "$dir" "$open_title" || true)"
  [ -n "$openf" ]
  [ "$(basename "$openf")" = "keep-the-old-export-format-$(file_id "$openf").md" ]
  [ "$(field "$openf" status)" = open ]
  [ -z "$(field "$openf" by)" ]
  grep -qxF '  Default: CSV, because existing files still open' "$openf"
  grep -qxF '  Rollback: revert the export commit' "$openf"
  grep -qF 'default CSV' "$openf"
  grep -qF 'existing files still open' "$openf"

  wrapped="$(file_titled "$dir" "$wrapped_title" || true)"
  [ -n "$wrapped" ]
  [ "$(field "$wrapped" status)" = approved ]
  [ "$(field "$wrapped" by)" = ada ]
  grep -qF 'ship it dark' "$wrapped"
  grep -qF 'default flag off' "$wrapped"
  grep -qxF '  Default: flag off until the other path lands' "$wrapped"
  grep -qxF '  Rollback: delete the flag' "$wrapped"

  rejected="$(file_titled "$dir" "$rejected_title" || true)"
  [ -n "$rejected" ]
  [ "$(field "$rejected" status)" = rejected ]
  [ -z "$(field "$rejected" by)" ]
  grep -qF 'callers still send it' "$rejected"
  grep -qxF '  Default: keep the header' "$rejected"
  grep -qxF '  Rollback: remove the header in one commit' "$rejected"

  ignored="$(file_titled "$dir" "$ignored_title" || true)"
  [ -n "$ignored" ]
  [ "$(field "$ignored" status)" = ignored ]
  grep -qF 'the docs already moved' "$ignored"

  fixed="$(file_titled "$dir" "$fixed_title" || true)"
  [ -n "$fixed" ]
  [ "$(field "$fixed" status)" = approved ]
  grep -qF 'ab12cd' "$fixed"

  trade="$(file_titled "$dir" "$trade_title" || true)"
  [ -n "$trade" ]
  [ "$(field "$trade" status)" = approved ]
  grep -qF 'drops rows' "$trade"

  ! grep -qF 'brand colour' "$dir"/*.md || false
  ! grep -qF 'stays on the page' "$dir"/*.md || false
  ! grep -qF 'the early one stays put' "$dir"/*.md || false

  mkdir -p "$BATS_TEST_TMPDIR/snap"
  cp "$dir"/*.md "$BATS_TEST_TMPDIR/snap/"
  lib ns_decision_page "$ns"
  cmp -s "$lot" "$BATS_TEST_TMPDIR/lot-before"
  n2=0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    n2=$((n2 + 1))
    cmp -s "$f" "$BATS_TEST_TMPDIR/snap/$(basename "$f")"
  done
  [ "$n2" -eq 6 ] || { echo "files $n2"; return 1; }
}

@test "open bullets that share a title are each a decision, and an answer that cannot be placed stays in the lot" {
  proj="$(new_project decision-shared-title)"
  ns="$proj/.nightshift"
  lot="$(decision_dir "$proj")"
  dir="$(lib ns_layout_path "$ns" parked)"
  sep="$(printf ' \302\267 ')"
  printf '%s\n' '---' '' \
    "- 2026-11-01${sep}item 5 (permissions)${sep}waiting for owner" \
    "- 2026-11-01${sep}item 6 (API requests)${sep}waiting for owner" \
    "- 2026-11-01${sep}item 5 (permissions)${sep}waiting for owner" >"$lot"

  run lib ns_decision_page "$ns"
  [ "$status" -eq 0 ]
  [ "$(find "$dir" -name '*.md' | wc -l | tr -d ' ')" -eq 2 ]
  grep -lF 'item 5 (permissions)' "$dir"/*.md
  grep -lF 'item 6 (API requests)' "$dir"/*.md

  printf '%s\n' "- 2026-11-01${sep}answered by ada: ship it" >>"$lot"
  run --separate-stderr lib ns_decision_page "$ns"
  [ "$status" -eq 0 ]
  [[ "$stderr" == *"1 parking-lot bullet(s) stay in the parking lot"* ]] || false
  grep -qF "answered by ada: ship it" "$lot"
  for f in "$dir"/*.md; do [ "$(field "$f" status)" = open ]; done

  run lib ns_decision_page "$ns"
  [ "$status" -eq 0 ]
  grep -qF "answered by ada: ship it" "$lot"
  [ "$(find "$dir" -name '*.md' | wc -l | tr -d ' ')" -eq 2 ]
}

@test "two decisions parked at the same moment both exist" {
  proj="$(new_project decision-park)"
  ns="$proj/.nightshift"
  decision_dir "$proj" >/dev/null
  dir="$(lib ns_layout_path "$ns" parked)"
  sep="$(printf ' \302\267 ')"
  b1="- Keep the flag name${sep}default keep it"
  b2="- Drop the flag name${sep}default drop it"

  bash -c 'set -u; . "$1"; ns_decision_park "$2" "$3"' _ "$LIB" "$ns" "$b1" &
  p1=$!
  bash -c 'set -u; . "$1"; ns_decision_park "$2" "$3"' _ "$LIB" "$ns" "$b2" &
  p2=$!
  s1=0
  s2=0
  wait "$p1" || s1=$?
  wait "$p2" || s2=$?
  [ "$s1" -eq 0 ]
  [ "$s2" -eq 0 ]

  keep="$(file_titled "$dir" 'Keep the flag name' || true)"
  drop="$(file_titled "$dir" 'Drop the flag name' || true)"
  [ -n "$keep" ]
  [ -n "$drop" ]
  [ "$keep" != "$drop" ]
  [ "$(field "$keep" status)" = open ]
  [ "$(field "$drop" status)" = open ]
  grep -qF 'default keep it' "$keep"
  grep -qF 'default drop it' "$drop"
  id1="$(file_id "$keep")"
  id2="$(file_id "$drop")"
  [ "$id1" != "$id2" ]
  [ "$(basename "$keep")" = "keep-the-flag-name-$id1.md" ]
  [ "$(basename "$drop")" = "drop-the-flag-name-$id2.md" ]

  cp "$keep" "$BATS_TEST_TMPDIR/keep-before"
  n=0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    n=$((n + 1))
  done
  [ "$n" -eq 2 ] || { echo "files $n"; return 1; }

  lib ns_decision_park "$ns" "$b1"
  n=0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    n=$((n + 1))
  done
  [ "$n" -eq 2 ] || { echo "files $n"; return 1; }
  cmp -s "$keep" "$BATS_TEST_TMPDIR/keep-before"
}

@test "a workspace with no decisions folder still reads the parking lot" {
  proj="$(new_project decisions-lot)"
  ns="$proj/.nightshift"
  lot="$(lib ns_layout_path "$ns" parking-lot)"
  run bash -c 'set -u; . "$1"; ns_parking_entries got "$2"; printf "%s\n" "$got"' _ "$LIB" "$ns"
  [ "$status" -eq 0 ]
  [ "$output" = "$lot" ]
}

@test "a parking lot rewritten within the cache's second is read again" {
  proj="$(new_project decisions-same-second)"
  ns="$proj/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/night/inbox" "$ns/runs/night/run"
  sep="$(printf ' \302\267 ')"
  lib ns_decision_park "$ns" "- Keep the export${sep}waiting for owner"
  lot="$(lib ns_layout_path "$ns" parking-lot)"
  printf '# Parking Lot\n\n---\n\n- A choice%sanswered with A\n' "$sep" >"$lot"
  # The decision files are older than anything below, so only the lot decides freshness.
  find "$ns/runs/night/inbox/decisions" -exec touch -t 202601010000 {} +
  cache="$(lib ns_layout_path "$ns" parking-entries)"
  run bash -c 'set -u; . "$1"; ns_parking_entries got "$2"' _ "$LIB" "$ns"
  [ "$status" -eq 0 ]
  grep -qF 'A choice' "$cache"
  printf '# Parking Lot\n\n---\n\n' >"$lot"
  touch -r "$cache" "$lot"
  run bash -c 'set -u; . "$1"; ns_parking_entries got "$2"' _ "$LIB" "$ns"
  [ "$status" -eq 0 ]
  grep -qF 'Keep the export' "$cache"
  ! grep -qF 'A choice' "$cache" || false
}

@test "status, the morning page, the plan room and the phone questions list the same open decision" {
  proj="$(new_project decision-readers)"
  ns="$proj/.nightshift"
  printf '3\n' >"$ns/state-version"
  mkdir -p "$ns/runs/export-csv/inbox" "$ns/runs/export-csv/run"
  : >"$ns/runs/export-csv/run/.shift-armed"
  sep="$(printf ' \302\267 ')"
  lib ns_decision_park "$ns" "- Keep the export${sep}default CSV${sep}waiting for owner"
  lib ns_decision_park "$ns" "- Drop the header${sep}waiting for owner${sep}answered by ada: no"

  cache="$(lib ns_layout_path "$ns" parking-entries)"
  run bash -c 'set -u; . "$1"; ns_parking_entries got "$2"; printf "%s\n" "$got"' _ "$LIB" "$ns"
  [ "$status" -eq 0 ]
  [ "$output" = "$cache" ]
  [ -f "$cache" ]
  grep -qF 'Keep the export' "$cache"
  grep -qF 'Drop the header' "$cache"

  run "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/status.sh" --project "$proj"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'Keep the export'
  printf '%s\n' "$output" | grep -qF 'parked 1'
  ! printf '%s\n' "$output" | grep -qF 'Drop the header' || false

  run "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/morning-receipt.sh" --project "$proj" --view owner
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'Keep the export'
  ! printf '%s\n' "$output" | grep -qF 'Drop the header' || false

  run lib ns_plan_review "$ns"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'review parked'
  printf '%s\n' "$output" | grep -qF 'Keep the export'
  ! printf '%s\n' "$output" | grep -qF 'Drop the header' || false

  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=1 lib ns_ask_owner_notice "$ns" "$proj"
  seen="$(lib ns_layout_path "$ns" ask-owner-seen)"
  [ -f "$seen" ]
  awk -F '\t' -v OFS='\t' 'NF { $1 = $1 - 120; print }' "$seen" >"$seen.aged"
  mv "$seen.aged" "$seen"
  NIGHTSHIFT_ASK_OWNER=1 NIGHTSHIFT_ASK_OWNER_WAIT=1 run lib ns_ask_owner_notice "$ns" "$proj"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'Keep the export'
  ! printf '%s\n' "$output" | grep -qF 'Drop the header' || false
}

@test "ns pages lists a run's decisions and the project's, the same on both runtimes" {
  proj="$(new_project decision-pages)"
  ns="$proj/.nightshift"
  lot="$(decision_dir "$proj")"
  run="$ns/runs/export-csv"
  mkdir -p "$run/receipts" "$ns/archive/2026-11-01/inbox"
  printf '%s\n' '## Items' '' '- [ ] **Export rows.** <!-- id: cd34 -->' >"$run/punch-list.md"
  printf '# Export rows.\n' >"$run/receipts/01-export-rows-cd34.md"
  mkdir -p "$run/inbox/decisions"
  printf '%s\n' '---' 'kind: decision' 'id: ab12' 'run: export-csv' 'item: cd34' 'status: open' 'by:' \
    'created: 2026-12-01 09:00' 'answered:' '---' '# Keep the flag' >"$run/inbox/decisions/keep-the-flag-ab12.md"
  printf '%s\n' '---' 'kind: notice' 'run: export-csv' 'during: Export rows.' 'created: 2026-12-01 11:00' '---' \
    '# [notice] 2026-12-01 11:00 — the shift session died and the watchman revived it.' \
    >"$run/inbox/decisions/the-shift-session-died-rv11.md"
  printf '%s\n' '---' 'kind: decision' 'id: rv01' 'run: export-csv' 'item: cd34' 'status: open' 'by:' \
    'created: 2026-12-01 10:00' 'answered:' '---' \
    '# [notice] 2026-12-01 10:00 — the shift stopped at a usage limit and the watchman revived it.' \
    >"$run/inbox/decisions/stopped-at-a-usage-limit-rv01.md"
  printf '%s\n' '---' '' 'A paragraph stays.' '' '- Paint the door' '- Keep the flag · answered by ada: yes' >"$lot"
  printf '%s\n' '---' '' '- Keep the old name · ignored' >"$ns/archive/2026-11-01/inbox/parking-lot.md"
  cp "$ns/archive/2026-11-01/inbox/parking-lot.md" "$BATS_TEST_TMPDIR/filed"
  cp -R "$proj" "$BATS_TEST_TMPDIR/ps"

  "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/pages.sh" --project "$proj"
  grep -qF 'A paragraph stays.' "$lot"
  ! grep -q '^- ' "$lot" || false
  [ -n "$(file_titled "$run/inbox/decisions" 'Paint the door')" ]
  [ "$(field "$run/inbox/decisions/keep-the-flag-ab12.md" status)" = approved ]
  grep -qF '[Keep the old name](archive/2026-11-01/inbox/parking-lot.md) | 2026-11-01 | ignored' "$ns/decisions.md"
  grep -qF '## Information' "$lot"
  grep -qF '| Notice | During | Date |' "$lot"
  grep -qF 'the watchman revived it.' "$lot"
  grep -qF '| Export rows. | 2026-12-01 |' "$lot"
  ! grep -qF 'revived' "$ns/decisions.md" || false
  cmp "$ns/archive/2026-11-01/inbox/parking-lot.md" "$BATS_TEST_TMPDIR/filed"
  for page in "$lot" "$ns/decisions.md"; do
    grep -o '](\([^)]*\))' "$page" | sed 's/^](//; s/)$//' | while IFS= read -r link; do
      [ -f "${page%/*}/$link" ] || { echo "broken $link in $page"; exit 1; }
    done
  done
  command -v pwsh >/dev/null 2>&1 || return 0
  pwsh -NoProfile -File "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/pages.ps1" -Project "$BATS_TEST_TMPDIR/ps"
  for page in decisions.md runs/export-csv/inbox/parking-lot.md; do
    diff <(sed -E 's/door-[a-z0-9]{4}/door/' "$ns/$page") <(sed -E 's/door-[a-z0-9]{4}/door/' "$BATS_TEST_TMPDIR/ps/.nightshift/$page")
  done
}

@test "Archive takes a run's answered decisions and leaves the open ones" {
  proj="$(new_project decision-filed)"
  ns="$proj/.nightshift"
  decision_dir "$proj"
  dir="$(lib ns_layout_path "$ns" parked)"
  lib ns_decision_park "$ns" '- Still open'
  lib ns_decision_park "$ns" '- Done · answered by ada: yes'
  lib ns_archive_file_review_source "$proj" parking-lot "$ns/archive/2026-12-05" 2026-12-05
  [ -n "$(file_titled "$dir" 'Still open')" ]
  [ -n "$(file_titled "$ns/archive/2026-12-05/runs/export-csv/inbox/decisions" 'Done')" ]
  ! file_titled "$dir" 'Done' || false
}

@test "a new decision names the item, and a watchman revival is information" {
  proj="$(new_project decision-notice)"
  ns="$proj/.nightshift"
  lot="$(decision_dir "$proj")"
  dir="$(lib ns_layout_path "$ns" parked)"
  run="$ns/runs/export-csv"
  dash="$(printf '\342\200\224')"
  item="Item 11 ${dash} Set default hosts, models and fallbacks"
  sep="$(printf ' \302\267 ')"
  printf '%s\n' '## Items' '' \
    '- [ ] **11. Set default hosts, models and fallbacks** <!-- id: zfds -->' >"$run/punch-list.md"
  mkdir -p "$run/run"
  : >"$run/run/.shift-armed"

  lib ns_decision_park "$ns" '- Keep the flag name'
  openf="$(file_titled "$dir" 'Keep the flag name')"
  [ -n "$openf" ]
  [ "$(field "$openf" kind)" = decision ]
  [ "$(field "$openf" status)" = open ]
  [ "$(field "$openf" item)" = "$item" ]
  [ -z "$(field "$openf" id)" ]
  [ -z "$(field "$openf" by)" ]
  [ -z "$(field "$openf" answered)" ]
  ! grep -q '^id:' "$openf" || false
  ! grep -q '^by:' "$openf" || false
  ! grep -q '^answered:' "$openf" || false
  id="$(file_id "$openf")"
  case "$id" in
    [a-z][a-z0-9][a-z0-9][a-z0-9]) ;;
    *) echo "$id"; return 1 ;;
  esac
  [ "$(basename "$openf")" = "keep-the-flag-name-$id.md" ]

  lib ns_decision_park "$ns" "- Rename the column${sep}answered by ada: yes"
  answered="$(file_titled "$dir" 'Rename the column')"
  [ -n "$answered" ]
  [ "$(field "$answered" status)" = approved ]
  [ "$(field "$answered" by)" = ada ]
  [ -n "$(field "$answered" answered)" ]
  [ "$(field "$answered" item)" = "$item" ]
  grep -q '^by: ada$' "$answered"
  grep -q '^answered: ' "$answered"

  lib ns_decision_park "$ns" "- Drop the column${sep}rejected-because: callers still send it"
  rejected="$(file_titled "$dir" 'Drop the column')"
  [ -n "$rejected" ]
  [ "$(field "$rejected" status)" = rejected ]
  [ -z "$(field "$rejected" by)" ]
  [ -n "$(field "$rejected" answered)" ]
  ! grep -q '^by:' "$rejected" || false
  grep -q '^answered: ' "$rejected"

  revival='- [notice] 2026-12-06 04:00 — the shift session died and the watchman revived it.'
  limit='- [notice] 2026-12-06 05:00 — the shift stopped at a usage limit.'
  hooks='- [notice] 2026-12-06 06:00 — the shift ran without Nightshift hooks.'
  lib ns_decision_park "$ns" "$revival"
  lib ns_decision_park "$ns" "$limit"
  lib ns_decision_park "$ns" "$hooks"
  note="$(file_titled "$dir" '[notice] 2026-12-06 04:00 — the shift session died and the watchman revived it.')"
  stopped="$(file_titled "$dir" '[notice] 2026-12-06 05:00 — the shift stopped at a usage limit.')"
  plain="$(file_titled "$dir" '[notice] 2026-12-06 06:00 — the shift ran without Nightshift hooks.')"
  [ -n "$note" ]
  [ -n "$stopped" ]
  [ -n "$plain" ]
  [ "$(field "$note" kind)" = notice ]
  [ "$(field "$stopped" kind)" = notice ]
  [ "$(field "$note" during)" = "$item" ]
  [ "$(field "$stopped" during)" = "$item" ]
  [ -z "$(field "$note" status)" ]
  [ -z "$(field "$note" by)" ]
  [ -z "$(field "$note" answered)" ]
  [ -z "$(field "$note" id)" ]
  ! grep -q '^status:' "$note" || false
  ! grep -q '^by:' "$note" || false
  ! grep -q '^answered:' "$note" || false
  ! grep -q '^id:' "$note" || false
  [ "$(field "$plain" kind)" = decision ]
  [ "$(field "$plain" status)" = open ]

  lib ns_decision_page "$ns"
  grep -qF '## Information' "$lot"
  grep -qF '| Notice | During | Date |' "$lot"
  grep -qF 'the watchman revived it.' "$lot"
  grep -qF 'usage limit.' "$lot"
  grep -F 'without Nightshift hooks.' "$lot" | grep -qF '| open |'

  run "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/status.sh" --project "$proj"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF 'parked 2'
  parked="$(printf '%s\n' "$output" | grep -F 'parked entry' || true)"
  printf '%s\n' "$parked" | grep -qF 'Keep the flag name'
  ! printf '%s\n' "$parked" | grep -qF 'revived it' || false
  ! printf '%s\n' "$parked" | grep -qF 'usage limit' || false

  run "$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/decide.sh" --project "$proj" --by ada "$(file_id "$note")" approve
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qF "no decision $(file_id "$note")"
}
