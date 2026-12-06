#!/usr/bin/env bats
# Answering a parked decision writes that file and the pages that list it.
# A follow-up adds one open item on the named plan, linked both ways.
# Two answers written at the same moment both stay in the file.

bats_require_minimum_version 1.5.0

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
DECIDE="$PLUGIN/runtime/decide.sh"

lib() { bash -c 'set -u; . "$1"; shift; "$@"' _ "$LIB" "$@"; }

field() { lib ns_record_header_get "$1" "$2"; }
# A decision's id is the end of its file name; the header no longer carries it.
decision_id() { lib _ns_decision_file_id "$1"; }

title_of() {
  lib ns_record_header_body "$1" | awk 'NR == 1 { sub(/\r$/, ""); sub(/^# /, ""); print; exit }'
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

# One run on layout 3, with the named open decisions parked.
site() {
  local sep title
  PROJ="$(new_project "$1")"
  NS="$PROJ/.nightshift"
  printf '3\n' >"$NS/state-version"
  mkdir -p "$NS/runs/export-csv/inbox"
  DIR="$(lib ns_layout_path "$NS" parked)"
  LOT="$(lib ns_layout_path "$NS" parking-lot)"
  sep="$(printf ' \302\267 ')"
  shift
  while [ $# -gt 0 ]; do
    title="$1"
    shift
    lib ns_decision_park "$NS" "- ${title}${sep}$1"
    shift
  done
}

ask() { run bash "$DECIDE" --project "$PROJ" "$@"; }

answers() { grep -c '^## Answer$' "$1" || true; }

listed() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  awk -v name="$2" -v status="$3" 'index($0, name) && index($0, status) { found = 1 } END { exit (found ? 0 : 1) }' "$1"
}

page_snap() {
  if [ -f "$1" ] && [ ! -L "$1" ]; then cp "$1" "$2"; else : >"$2"; fi
}

page_changed() {
  if cmp -s "$1" "$2"; then
    echo 'listing page did not change'
    return 1
  fi
}

index_lists() {
  local idx
  idx="$(lib ns_layout_path "$NS" decision-index 2>/dev/null)" || return 0
  listed "$idx" "$1" "$2"
}

@test "each answer changes that decision and the pages that list it" {
  site decide-each 'Keep the flag name' 'default keep it' 'Drop the flag name' 'default drop it' 'Skip the rename' 'default leave the name'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  DROP="$(file_titled "$DIR" 'Drop the flag name')"
  SKIP="$(file_titled "$DIR" 'Skip the rename')"
  [ -n "$KEEP" ]
  [ -n "$DROP" ]
  [ -n "$SKIP" ]
  keep_id="$(decision_id "$KEEP")"
  drop_id="$(decision_id "$DROP")"
  skip_id="$(decision_id "$SKIP")"

  cp "$DROP" "$BATS_TEST_TMPDIR/drop"
  cp "$SKIP" "$BATS_TEST_TMPDIR/skip"
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"
  ask "$keep_id" approve --by Ada --note approve-note
  [ "$status" -eq 0 ]
  [ "$(field "$KEEP" status)" = approved ]
  [ "$(field "$KEEP" by)" = Ada ]
  [ -n "$(field "$KEEP" answered)" ]
  [ "$(decision_id "$KEEP")" = "$keep_id" ]
  [ "$(answers "$KEEP")" -eq 1 ]
  grep -qF 'default keep it' "$KEEP"
  grep -qF 'approve-note' "$KEEP"
  cmp -s "$DROP" "$BATS_TEST_TMPDIR/drop"
  cmp -s "$SKIP" "$BATS_TEST_TMPDIR/skip"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$KEEP")" approved
  listed "$LOT" "$(basename "$DROP")" open
  index_lists "$(basename "$KEEP")" approved

  cp "$KEEP" "$BATS_TEST_TMPDIR/keep"
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"
  ask "$drop_id" reject --by Bea --note reject-note
  [ "$status" -eq 0 ]
  [ "$(field "$DROP" status)" = rejected ]
  [ "$(field "$DROP" by)" = Bea ]
  [ -n "$(field "$DROP" answered)" ]
  [ "$(decision_id "$DROP")" = "$drop_id" ]
  grep -qF 'default drop it' "$DROP"
  grep -qF 'reject-note' "$DROP"
  cmp -s "$KEEP" "$BATS_TEST_TMPDIR/keep"
  cmp -s "$SKIP" "$BATS_TEST_TMPDIR/skip"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$DROP")" rejected
  listed "$LOT" "$(basename "$KEEP")" approved
  index_lists "$(basename "$DROP")" rejected

  cp "$DROP" "$BATS_TEST_TMPDIR/drop"
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"
  ask "$skip_id" ignore --by Cy --note ignore-note
  [ "$status" -eq 0 ]
  [ "$(field "$SKIP" status)" = ignored ]
  [ "$(field "$SKIP" by)" = Cy ]
  [ -n "$(field "$SKIP" answered)" ]
  [ "$(decision_id "$SKIP")" = "$skip_id" ]
  grep -qF 'default leave the name' "$SKIP"
  grep -qF 'ignore-note' "$SKIP"
  cmp -s "$KEEP" "$BATS_TEST_TMPDIR/keep"
  cmp -s "$DROP" "$BATS_TEST_TMPDIR/drop"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$SKIP")" ignored
  index_lists "$(basename "$SKIP")" ignored
}

@test "a follow-up is one open item in its plan, linked both ways" {
  site decide-follow 'Keep the flag name' 'default keep it' 'Drop the flag name' 'default drop it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  DROP="$(file_titled "$DIR" 'Drop the flag name')"
  keep_id="$(decision_id "$KEEP")"
  plan="$(lib ns_plans_dir "$NS")/$(lib ns_receipt_slug 'Flag work').md"
  [ ! -e "$plan" ]
  cp "$DROP" "$BATS_TEST_TMPDIR/drop"
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"

  ask "$keep_id" follow-up --by Ada --note 'do it next' --plan 'Flag work'
  [ "$status" -eq 0 ]
  [ -f "$plan" ]
  [ ! -L "$plan" ]
  [ "$(lib ns_plan_open_count "$plan")" -eq 1 ]
  [ "$(field "$KEEP" status)" = follow-up ]
  grep -qF 'do it next' "$KEEP"
  to_plan="$(lib ns_relative_path "${KEEP%/*}" "$plan")"
  to_keep="$(lib ns_relative_path "${plan%/*}" "$KEEP")"
  [ -n "$to_plan" ]
  [ -n "$to_keep" ]
  grep -qF -- "$to_plan" "$KEEP"
  grep -qF -- "$to_keep" "$plan"
  cmp -s "$DROP" "$BATS_TEST_TMPDIR/drop"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$KEEP")" follow-up
  index_lists "$(basename "$KEEP")" follow-up
}

@test "an unknown id is refused with the open ids and writes nothing" {
  site decide-missing 'Keep the flag name' 'default keep it' 'Drop the flag name' 'default drop it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  DROP="$(file_titled "$DIR" 'Drop the flag name')"
  keep_id="$(decision_id "$KEEP")"
  drop_id="$(decision_id "$DROP")"
  cp "$KEEP" "$BATS_TEST_TMPDIR/keep"
  cp "$DROP" "$BATS_TEST_TMPDIR/drop"

  ask zzzz approve --by Ada
  [ "$status" -ne 0 ]
  cmp -s "$KEEP" "$BATS_TEST_TMPDIR/keep"
  cmp -s "$DROP" "$BATS_TEST_TMPDIR/drop"
  flat="$(printf '%s' "$output" | tr -s '[:space:]' ' ')"
  case " $flat " in
    *" $keep_id "*) ;;
    *) echo "missing $keep_id"; return 1 ;;
  esac
  case " $flat " in
    *" $drop_id "*) ;;
    *) echo "missing $drop_id"; return 1 ;;
  esac
}

@test "a bad answer writes nothing" {
  site decide-usage 'Keep the flag name' 'default keep it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  keep_id="$(decision_id "$KEEP")"
  plan="$(lib ns_plans_dir "$NS")/$(lib ns_receipt_slug 'Flag work').md"
  cp "$KEEP" "$BATS_TEST_TMPDIR/keep"

  ask "$keep_id" later --by Ada
  [ "$status" -ne 0 ]
  cmp -s "$KEEP" "$BATS_TEST_TMPDIR/keep"
  ! grep -q '^## Answer$' "$KEEP" || false

  ask "$keep_id" follow-up --by Ada
  [ "$status" -ne 0 ]
  cmp -s "$KEEP" "$BATS_TEST_TMPDIR/keep"
  [ ! -e "$plan" ]
}

@test "answering again keeps the earlier answer" {
  site decide-again 'Keep the flag name' 'default keep it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  keep_id="$(decision_id "$KEEP")"

  ask "$keep_id" approve --by Ada --note first-note
  [ "$status" -eq 0 ]
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"
  ask "$keep_id" reject --by Bea --note second-note
  [ "$status" -eq 0 ]
  [ "$(field "$KEEP" status)" = rejected ]
  [ "$(field "$KEEP" by)" = Bea ]
  [ "$(decision_id "$KEEP")" = "$keep_id" ]
  [ "$(answers "$KEEP")" -eq 2 ]
  grep -qF 'default keep it' "$KEEP"
  grep -qF 'first-note' "$KEEP"
  grep -qF 'second-note' "$KEEP"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$KEEP")" rejected
}

@test "two answers at once are both kept" {
  site decide-race 'Keep the flag name' 'default keep it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  keep_id="$(decision_id "$KEEP")"

  bash "$DECIDE" --project "$PROJ" "$keep_id" approve --by Ada --note alpha-note >"$BATS_TEST_TMPDIR/a.out" 2>"$BATS_TEST_TMPDIR/a.err" &
  p1=$!
  bash "$DECIDE" --project "$PROJ" "$keep_id" reject --by Bea --note beta-note >"$BATS_TEST_TMPDIR/b.out" 2>"$BATS_TEST_TMPDIR/b.err" &
  p2=$!
  s1=0
  s2=0
  wait "$p1" || s1=$?
  wait "$p2" || s2=$?
  [ "$s1" -eq 0 ] || { cat "$BATS_TEST_TMPDIR/a.out" "$BATS_TEST_TMPDIR/a.err"; return 1; }
  [ "$s2" -eq 0 ] || { cat "$BATS_TEST_TMPDIR/b.out" "$BATS_TEST_TMPDIR/b.err"; return 1; }
  [ "$(answers "$KEEP")" -eq 2 ]
  grep -qF 'alpha-note' "$KEEP"
  grep -qF 'beta-note' "$KEEP"
  grep -qF 'default keep it' "$KEEP"
  st="$(field "$KEEP" status)"
  case "$st" in
    approved | rejected) ;;
    *) echo "$st"; return 1 ;;
  esac
  listed "$LOT" "$(basename "$KEEP")" "$st"
}

@test "the answer records the Git user name when no name is given" {
  site decide-name 'Keep the flag name' 'default keep it'
  KEEP="$(file_titled "$DIR" 'Keep the flag name')"
  keep_id="$(decision_id "$KEEP")"
  page_snap "$LOT" "$BATS_TEST_TMPDIR/lot"

  ask "$keep_id" approve --note approve-note
  [ "$status" -eq 0 ]
  [ "$(field "$KEEP" by)" = tester ]
  [ "$(field "$KEEP" status)" = approved ]
  grep -qF 'approve-note' "$KEEP"
  page_changed "$LOT" "$BATS_TEST_TMPDIR/lot"
  listed "$LOT" "$(basename "$KEEP")" approved
}
