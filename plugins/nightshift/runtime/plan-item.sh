#!/usr/bin/env bash
# plan-item.sh — move or copy one item from one plan into another.
#
#   plan-item.sh --project DIR <id> --from PLAN --to PLAN [--copy]
#
# The id is the <!-- id: ... --> comment on the item's line. The block is that line and the
# lines under it, up to the next top-level box or heading. It is inserted at the end of the
# target plan's ## Items section. A target plan that does not exist is created the same way
# plan-new starts a plan. A copy leaves the source plan untouched and gives the new block a
# fresh id. A move writes the target plan first and the source plan second, both while the
# site lock is held, so a failure leaves the item in the source plan.
#
# A ticked item stays in its plan: untick it, then move it. A name that has no waiting plan
# file, and is a live run's punch list, is left alone: stop that run, then move the item.
#
# Prints `moved <id> <path>` or `copied <id> <new-id> <path>`.
# Exit: 0 done · 1 usage/resolve/write · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

die() { # <status> <message> [what to do]
  printf 'plan-item: %s\n' "$2" >&2
  [ -z "${3:-}" ] || printf 'plan-item: %s\n' "$3" >&2
  exit "$1"
}

# plan_live_run <nightshift-dir> <key> — the run whose live punch list carries this plan name,
# or `workspace` when the one punch list does. Nothing when the name is not a live punch list.
plan_live_run() {
  local ns="$1" key="$2" saved r punch slug found=""
  saved="${NIGHTSHIFT_RUN-}"
  if ns_layout_per_run "$ns" punch-list; then
    while IFS= read -r r; do
      [ -n "$r" ] || continue
      NIGHTSHIFT_RUN="$r"
      export NIGHTSHIFT_RUN
      ns_layout_live "$ns" || continue
      punch="$(ns_layout_path "$ns" punch-list 2>/dev/null)" || continue
      [ -f "$punch" ] && [ ! -L "$punch" ] || continue
      slug="$(ns_receipt_slug "$(ns_shift_name "$punch")")"
      [ "$slug" = "$key" ] || continue
      found="$r"
      break
    done <<RUNS
$(ns_layout_runs "$ns")
RUNS
  elif ns_layout_live "$ns"; then
    punch="$(ns_layout_path "$ns" punch-list 2>/dev/null)" || punch=""
    if [ -n "$punch" ] && [ -f "$punch" ] && [ ! -L "$punch" ]; then
      slug="$(ns_receipt_slug "$(ns_shift_name "$punch")")"
      [ "$slug" = "$key" ] && found=workspace
    fi
  fi
  if [ -n "$saved" ]; then
    NIGHTSHIFT_RUN="$saved"
    export NIGHTSHIFT_RUN
  else
    unset NIGHTSHIFT_RUN
  fi
  [ -n "$found" ] || return 1
  printf '%s\n' "$found"
}

# The name is a live run's punch list: say which run, and how to stop it.
refuse_live() {
  local name="$1" live="$2"
  if [ "$live" = workspace ]; then
    die 2 "$name is the live punch list" "stop the shift with ns stop-shift, then move the item"
  fi
  die 2 "$name is the punch list of live run $live" "stop that run with ns stop-shift --run $live, then move the item"
}

# write_over <from> <dest> — replace <dest> with <from>, via a temporary file beside <dest>.
write_over() {
  local from="$1" dest="$2" tmp
  tmp="$dest.tmp.$$"
  if ! cat <"$from" >"$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  if ! mv -f "$tmp" "$dest"; then
    rm -f "$tmp"
    return 1
  fi
}

PROJECT=""
ID=""
FROM=""
TO=""
COPY=no
while [ $# -gt 0 ]; do
  case "$1" in
    --project | --from | --to)
      [ $# -ge 2 ] || die 1 "$1 needs a value"
      case "$1" in
        --project) PROJECT="$2" ;;
        --from) FROM="$2" ;;
        --to) TO="$2" ;;
      esac
      shift 2
      ;;
    --copy)
      COPY=yes
      shift
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    -*)
      die 1 "unknown argument: $1"
      ;;
    *)
      [ -z "$ID" ] || die 1 "unknown argument: $1"
      ID="$1"
      shift
      ;;
  esac
done

[ -n "$PROJECT" ] || die 1 "--project is required"
[ -n "$ID" ] || die 1 "an item id is required"
[ -n "$FROM" ] || die 1 "--from is required"
[ -n "$TO" ] || die 1 "--to is required"
ID="$(printf '%s' "$ID" | tr -d '\r\n')"
FROM="$(printf '%s' "$FROM" | tr -d '\r\n')"
TO="$(printf '%s' "$TO" | tr -d '\r\n')"
case "$ID" in
  '' | *[!a-z0-9]*) die 1 "the id is letters and digits" ;;
esac

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || die 1 "no workspace at $PROJECT"
NS="$WORKSPACE/.nightshift"
if [ ! -d "$NS" ] || [ -L "$NS" ]; then
  die 1 "no .nightshift/ at $WORKSPACE - run Setup first"
fi
DIR="$(ns_plans_dir "$NS")" ||
  die 2 "this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files"
if [ -L "$DIR" ] || { [ -e "$DIR" ] && [ ! -d "$DIR" ]; }; then
  die 2 "$(ns_layout_name "$NS" plans) is not a folder"
fi
FROM_KEY="$(ns_receipt_slug "$FROM")"
TO_KEY="$(ns_receipt_slug "$TO")"
[ -n "$FROM_KEY" ] || die 1 "$FROM has no letters or digits to name a file by"
[ -n "$TO_KEY" ] || die 1 "$TO has no letters or digits to name a file by"
[ "$FROM_KEY" != "$TO_KEY" ] || die 2 "the item is already in $FROM" "pass a different plan"

SRC_REL="$(ns_layout_name "$NS" plans)/$FROM_KEY.md"
DST_REL="$(ns_layout_name "$NS" plans)/$TO_KEY.md"
SRC="$DIR/$FROM_KEY.md"
DST="$DIR/$TO_KEY.md"

BLOCK=""
PAD=""
OUT=""
cleanup() {
  ns_unlock "$NS"
  [ -z "$BLOCK" ] || rm -f "$BLOCK"
  [ -z "$PAD" ] || rm -f "$PAD"
  [ -z "$OUT" ] || rm -f "$OUT"
}
ns_lock "$NS" || die 1 "the lock is busy"
trap cleanup EXIT

if [ -L "$SRC" ] || { [ -e "$SRC" ] && [ ! -f "$SRC" ]; }; then
  die 2 "$SRC_REL is not a plain file"
fi
if [ ! -f "$SRC" ]; then
  live="$(plan_live_run "$NS" "$FROM_KEY")" || live=""
  [ -z "$live" ] || refuse_live "$FROM" "$live"
  die 2 "no plan named $FROM in $(ns_layout_name "$NS" plans)" "list the waiting plans with ns plan-enter"
fi

BLOCK="$(mktemp "${TMPDIR:-/tmp}/ns-plan-item.XXXXXX")" || die 1 "could not write a temporary file"
_ns_archive_items one "$SRC" "$ID" >"$BLOCK" || die 1 "could not read $SRC_REL"
[ -s "$BLOCK" ] || die 2 "no item $ID in $SRC_REL"
line=""
IFS= read -r line <"$BLOCK" || line=""
line="${line%$'\r'}"
case "$line" in
  '- [x]'* | '- [X]'*)
    die 2 "$ID is ticked in $FROM" "untick it, then move it, or leave it in the plan"
    ;;
esac

if [ -L "$DST" ] || { [ -e "$DST" ] && [ ! -f "$DST" ]; }; then
  die 2 "$DST_REL is not a plain file"
fi
if [ ! -f "$DST" ]; then
  live="$(plan_live_run "$NS" "$TO_KEY")" || live=""
  [ -z "$live" ] || refuse_live "$TO" "$live"
  created="$(bash "$_here/plan-new.sh" --project "$WORKSPACE" --name "$TO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    printf '%s\n' "$created" >&2
    exit "$rc"
  fi
  [ -f "$DST" ] && [ ! -L "$DST" ] || die 1 "could not write $DST_REL"
fi

skip=no
if [ "$COPY" != yes ]; then
  OUT="$(mktemp "${TMPDIR:-/tmp}/ns-plan-item.XXXXXX")" || die 1 "could not write a temporary file"
  _ns_archive_items one "$DST" "$ID" >"$OUT" || die 1 "could not read $DST_REL"
  if [ -s "$OUT" ]; then
    cmp -s "$BLOCK" "$OUT" ||
      die 2 "$DST_REL already has item $ID" "copy it with --copy so the new item gets its own id"
    skip=yes
  fi
  rm -f "$OUT"
  OUT=""
fi

NEW=""
if [ "$COPY" = yes ]; then
  taken=""
  while IFS= read -r one; do
    [ -n "$one" ] || continue
    taken="$taken $one"
  done <<IDS
$(ns_item_ids "$SRC"; ns_item_ids "$DST")
IDS
  NEW="$(ns_item_new_id "$NS" "$taken")" || die 1 "could not give the copy an id"
  OUT="$(mktemp "${TMPDIR:-/tmp}/ns-plan-item.XXXXXX")" || die 1 "could not write a temporary file"
  awk -v old="$ID" -v new="$NEW" '
    BEGIN { done = 0 }
    {
      if (!done && sub("id:[[:space:]]*" old, "id: " new)) done = 1
      print
    }
  ' "$BLOCK" >"$OUT" || die 1 "could not give the copy an id"
  mv -f "$OUT" "$BLOCK" || die 1 "could not give the copy an id"
  OUT=""
  grep -qF "id: $NEW" "$BLOCK" || die 1 "could not give the copy an id"
fi

# The target plan is written first. The source plan loses the item only after that write is
# in place, so a failure leaves the item in the source plan. A blank line ahead of the block
# keeps it apart from the item above it; the item lines are the ones read from the source.
if [ "$skip" != yes ]; then
  PAD="$BLOCK.pad"
  { printf '\n'; cat "$BLOCK"; } >"$PAD" || die 1 "could not write $DST_REL"
  OUT="$(mktemp "${TMPDIR:-/tmp}/ns-plan-item.XXXXXX")" || die 1 "could not write a temporary file"
  _ns_archive_insert_items "$DST" "$PAD" >"$OUT" || die 1 "could not write $DST_REL"
  [ -s "$OUT" ] || die 1 "could not write $DST_REL"
  write_over "$OUT" "$DST" || die 1 "could not write $DST_REL"
  rm -f "$OUT"
  OUT=""
fi
if [ "$COPY" != yes ]; then
  OUT="$(mktemp "${TMPDIR:-/tmp}/ns-plan-item.XXXXXX")" || die 1 "could not write a temporary file"
  _ns_archive_items without "$SRC" "$ID" >"$OUT" ||
    die 1 "could not update $SRC_REL; $ID is in both plans" "run the move again"
  [ -s "$OUT" ] || die 1 "could not update $SRC_REL; $ID is in both plans" "run the move again"
  write_over "$OUT" "$SRC" ||
    die 1 "could not update $SRC_REL; $ID is in both plans" "run the move again"
  rm -f "$OUT"
  OUT=""
fi

if [ "$COPY" = yes ]; then
  printf 'copied %s %s %s\n' "$ID" "$NEW" "$DST_REL"
else
  printf 'moved %s %s\n' "$ID" "$DST_REL"
fi
exit 0
