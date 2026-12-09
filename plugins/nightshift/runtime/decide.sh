#!/usr/bin/env bash
# decide.sh — answer one parked decision.
#
#   decide.sh [--project DIR] <id> approve|reject|follow-up|ignore [--by NAME] [--note TEXT] [--plan PLAN]
#
# Sets that decision's status, by and answered, and appends the note under a new
# ## Answer. The name is --by, or the Git user name of the work target. An id that
# matches no decision is refused with the ids still open. Answering again appends
# another answer and leaves the earlier one in the file. follow-up adds one open
# item to the plan named with --plan, creating that plan when it is missing; the
# item links to the decision and the answer links to the plan. The pages that list
# decisions are rebuilt after the file is written.
#
# Prints one verdict per line: `ok`, or `refuse` followed by its `repair`.
# Exit: 0 answered · 1 refused · 2 usage
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
_here="$(cd -P "$_here" && pwd)" || exit 2
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

ok() { printf 'ok %s\n' "$1"; }
refuse() {
  printf 'refuse %s\n' "$1"
  [ -z "${2:-}" ] || printf 'repair %s\n' "$2"
  exit 1
}

# ns_decide_id_of <file> — the id `ns decide` matches. The header, when an older file still carries
# one, else the id at the end of the file name. Nothing for a notice.
ns_decide_id_of() {
  local hid
  _ns_record_is_notice "$1" && return 1
  hid="$(ns_record_header_get "$1" id)"
  if [ -n "$hid" ]; then
    printf '%s' "$hid"
    return 0
  fi
  hid="$(_ns_decision_file_id "$1")"
  [ -n "$hid" ] || return 1
  printf '%s' "$hid"
}

# ns_decide_file <id> — the decision file with that id, in any run or in the project inbox.
ns_decide_file() {
  local f
  for f in "$NS"/runs/*/inbox/decisions/*"$1".md "$NS"/inbox/decisions/*"$1".md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_decide_id_of "$f")" = "$1" ] || continue
    printf '%s\n' "$f"
    return 0
  done
  return 1
}

# ns_decide_open — the ids of every open decision, in the runs and in the project inbox.
ns_decide_open() {
  local f id
  for f in "$NS"/runs/*/inbox/decisions/*.md "$NS"/inbox/decisions/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_record_header_get "$f" status)" = open ] || continue
    id="$(ns_decide_id_of "$f")" || continue
    printf ' %s' "$id"
  done
}

# ns_decide_append <file> <status> <by> <note> <link> — add one ## Answer after the body.
ns_decide_append() {
  {
    printf '\n## Answer\n\n%s by %s\n' "$2" "$3"
    [ -z "$4" ] || printf '\n%s\n' "$4"
    [ -z "$5" ] || printf '\n%s\n' "$5"
  } >>"$1"
}

# ns_decide_follow <file> <title> <id> — one open item on the named plan, linked both ways.
# Prints the answer's link to the plan. The caller holds the lock.
ns_decide_follow() {
  local file="$1" title="$2" id="$3"
  local key dir plan taken item href back pad out created
  key="$(ns_receipt_slug "$PLAN")"
  [ -n "$key" ] || return 1
  dir="$(ns_plans_dir "$NS")" || return 1
  plan="$dir/$key.md"
  created="$(bash "$_here/plan-new.sh" --project "$WORKSPACE" --name "$PLAN" 2>&1)" || {
    printf '%s\n' "$created" >&2
    return 1
  }
  [ -f "$plan" ] && [ ! -L "$plan" ] || return 1
  taken="$(ns_item_ids "$plan" 2>/dev/null | paste -sd' ' -)"
  item="$(ns_item_new_id "$NS" "$taken")" || return 1
  href="$(ns_relative_path "${plan%/*}" "$file")"
  back="$(ns_relative_path "${file%/*}" "$plan")"
  [ -n "$href" ] && [ -n "$back" ] || return 1
  pad="$(mktemp "${TMPDIR:-/tmp}/ns-decide.XXXXXX")" || return 1
  out="$(mktemp "${TMPDIR:-/tmp}/ns-decide.XXXXXX")" || { rm -f "$pad"; return 1; }
  printf '\n- [ ] **%s** <!-- id: %s -->\n  - [%s](%s)\n' "$title" "$item" "$id" "$href" >"$pad" || {
    rm -f "$pad" "$out"
    return 1
  }
  if ! _ns_archive_insert_items "$plan" "$pad" >"$out"; then
    rm -f "$pad" "$out"
    return 1
  fi
  rm -f "$pad"
  mv "$out" "$plan" || { rm -f "$out"; return 1; }
  printf '%s\n' "[${PLAN}](${back})"
}

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}"
ID=""
ANSWER=""
BY=""
NOTE=""
PLAN=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project | --by | --note | --plan)
      [ $# -ge 2 ] || { printf 'decide: %s needs a value\n' "$1" >&2; exit 2; }
      case "$1" in
        --project) PROJECT="$2" ;;
        --by) BY="$2" ;;
        --note) NOTE="$2" ;;
        --plan) PLAN="$2" ;;
      esac
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 2
      ;;
    --*)
      printf 'decide: unknown argument: %s\n' "$1" >&2
      exit 2
      ;;
    *)
      if [ -z "$ID" ]; then ID="$1"
      elif [ -z "$ANSWER" ]; then ANSWER="$1"
      else printf 'decide: unknown argument: %s\n' "$1" >&2; exit 2
      fi
      shift
      ;;
  esac
done
ID="$(printf '%s' "$ID" | tr -d '\r\n')"
ANSWER="$(printf '%s' "$ANSWER" | tr -d '\r\n')"
NOTE="$(printf '%s' "$NOTE" | tr -d '\r\n')"
PLAN="$(printf '%s' "$PLAN" | tr -d '\r\n')"
[ -n "$ID" ] || { printf 'decide: an id is required\n' >&2; exit 2; }
case "$ANSWER" in
  approve) STATUS=approved ;;
  reject) STATUS=rejected ;;
  ignore) STATUS=ignored ;;
  follow-up) STATUS=follow-up ;;
  *) printf 'decide: the answer is approve, reject, follow-up or ignore\n' >&2; exit 2 ;;
esac
if [ "$ANSWER" = follow-up ] && [ -z "${PLAN//[[:space:]]/}" ]; then
  printf 'decide: follow-up needs --plan\n' >&2
  exit 2
fi

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || refuse "workspace no workspace at $PROJECT" "run Setup in the project first"
NS="$WORKSPACE/.nightshift"
if [ ! -d "$NS" ] || [ -L "$NS" ]; then
  refuse "workspace no .nightshift/ at $WORKSPACE" "run Setup in the project first"
fi
ns_layout_path "$NS" decision-index >/dev/null 2>&1 ||
  refuse "layout the workspace keeps no decision files" "preview the move to run folders with ns migrate-state, make it with --apply"

if [ -z "$BY" ]; then
  BY="$(ns_git_user_name "$WORKSPACE")"
fi
BY="$(printf '%s' "$BY" | tr -d '\r\n')"
[ -n "${BY//[[:space:]]/}" ] || refuse "name no --by and no Git user name" "pass --by with the name to put on the answer"
case "$BY" in *" · "*) refuse "name $BY holds the record's separator" "pass a name without ' · '" ;; esac

locked=0
cleanup() {
  [ "$locked" = 1 ] || return 0
  ns_unlock "$NS" || :
  locked=0
}
trap cleanup EXIT
ns_lock "$NS" || refuse "the lock is busy" "wait, then run ns decide again"
locked=1

file="$(ns_decide_file "$ID")" || refuse "no decision $ID" "open decisions:$(ns_decide_open)"
title="$(ns_record_header_body "$file" | awk 'NR == 1 { sub(/\r$/, ""); sub(/^# /, ""); print; exit }')"
[ -n "$title" ] || title="$ID"
link=""
if [ "$ANSWER" = follow-up ]; then
  link="$(ns_decide_follow "$file" "$title" "$ID")" ||
    refuse "plan $PLAN did not take the item" "run ns plan-new --name and read the reason"
fi
if ! { ns_record_header_set "$file" status "$STATUS" && ns_record_header_set "$file" by "$BY" &&
  ns_record_header_set "$file" answered "$(ns_local_now)" &&
  ns_decide_append "$file" "$STATUS" "$BY" "$NOTE" "$link"; }; then
  refuse "decision $ID was not updated" "check that .nightshift/ is writable, then run this again"
fi
cleanup
# A project-inbox file is not under a run. Deriving the run from it would name the wrong folder.
if [ "${file#"$NS"/runs/}" != "$file" ]; then
  run="${file#"$NS"/runs/}"
  NIGHTSHIFT_RUN="${run%%/*}" ns_decisions_build "$NS" ||
    refuse "the answer is saved, but the decision pages were not rewritten" "run ns pages"
else
  ns_decisions_build "$NS" ||
    refuse "the answer is saved, but the decision pages were not rewritten" "run ns pages"
fi
ok "answer $STATUS $ID by $BY"
