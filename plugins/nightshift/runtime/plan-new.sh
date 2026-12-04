#!/usr/bin/env bash
# plan-new.sh — start a named plan: a punch list that waits its turn.
#
#   plan-new.sh --project DIR --name NAME
#   plan-new.sh --project DIR --from-run RUN
#
# Writes `<plans>/<key>.md`, where <key> is the name lowercased with every other character a
# hyphen. With `--name`, the file holds the shipped punch-list contract and its empty gates block,
# with the workspace's paths written in as Setup writes them, under the title `# Punch List — NAME`
# and an empty `## Items` section. The live punch list is not read: a new plan never inherits the
# last shift's branch, scans or permissions. The planning conversation writes the plan's own
# contract and gates into this file, and Start cuts it into the punch list whole.
#
# With `--from-run`, the file holds that run's contract, gates and open items, named from the punch
# list's title (or the run's name when the title has none). Ticked and stopped items are left out
# of the plan, by the same item splitter Archive uses. Once the plan file is written, those open
# items come out of the run's list, so the run files whole; ticked and stopped items stay. An
# armed run — the armed marker is present and the shift has not ended — is refused, and nothing
# is written. Pass one of `--name` or `--from-run`.
#
# A plan that already has the key is kept exactly as it is, and the run's list is left as it is.
#
# Prints `wrote <path>` or `kept <path>`, relative to the workspace.
# Exit: 0 done · 1 usage/resolve · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# The programs this script runs sit beside lib.sh.
PROGRAMS="$_here/../lib"
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT=""
NAME=""
FROM_RUN=""
FROM_SET=no
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'plan-new: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    --name)
      [ $# -ge 2 ] || { printf 'plan-new: --name needs a value\n' >&2; exit 1; }
      NAME="$2"
      shift 2
      ;;
    --from-run)
      [ $# -ge 2 ] || { printf 'plan-new: --from-run needs a value\n' >&2; exit 1; }
      FROM_SET=yes
      FROM_RUN="$2"
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'plan-new: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done
[ -n "$PROJECT" ] || { printf 'plan-new: --project is required\n' >&2; exit 1; }
NAME="$(printf '%s' "$NAME" | tr -d '\r\n')"
FROM_RUN="$(printf '%s' "$FROM_RUN" | tr -d '\r\n')"
if [ "$FROM_SET" = yes ] && [ -z "${FROM_RUN//[[:space:]]/}" ]; then
  printf 'plan-new: --from-run needs a value\n' >&2
  exit 1
fi
if [ -n "${FROM_RUN//[[:space:]]/}" ] && [ -n "${NAME//[[:space:]]/}" ]; then
  printf 'plan-new: pass --name or --from-run, not both\n' >&2
  exit 1
fi
if [ -z "${FROM_RUN//[[:space:]]/}" ] && [ -z "${NAME//[[:space:]]/}" ]; then
  printf 'plan-new: --name is required\n' >&2
  exit 1
fi

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || { printf 'plan-new: no workspace at %s\n' "$PROJECT" >&2; exit 1; }
NS="$WORKSPACE/.nightshift"
if [ ! -d "$NS" ] || [ -L "$NS" ]; then
  printf 'plan-new: no .nightshift/ at %s — run Setup first\n' "$WORKSPACE" >&2
  exit 1
fi
DIR="$(ns_plans_dir "$NS")" || {
  printf 'plan-new: this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files\n' >&2
  exit 2
}
LIST=""
if [ -n "${FROM_RUN//[[:space:]]/}" ]; then
  if ! ns_layout_per_run "$NS" punch-list; then
    printf 'plan-new: --from-run needs a workspace that keeps named runs\n' >&2
    exit 2
  fi
  ns_run_choose "$NS" "$FROM_RUN" || { printf 'plan-new: %s\n' "$NS_RUN_ERR" >&2; exit 2; }
  if ns_layout_live "$NS"; then
    printf 'plan-new: %s is armed\n' "$NIGHTSHIFT_RUN" >&2
    exit 2
  fi
  # The named run's own list, not a helper's parent. Once the plan file is written, its open
  # items come out of this list. A plan that is kept leaves the list as it is.
  ver=""
  rel=""
  ns_layout_version_set ver "$NS"
  ns_layout_rel_at rel "$ver" punch-list || { printf 'plan-new: %s has no punch list\n' "$NIGHTSHIFT_RUN" >&2; exit 2; }
  run_rel="$(ns_layout_run_dir "$NS" "$NIGHTSHIFT_RUN")" || run_rel="runs/$NIGHTSHIFT_RUN"
  LIST="$NS/$run_rel/${rel#runs/*/}"
  if [ ! -f "$LIST" ] || [ -L "$LIST" ] || [ ! -s "$LIST" ]; then
    printf 'plan-new: %s has no punch list\n' "$NIGHTSHIFT_RUN" >&2
    exit 2
  fi
  NAME="$(ns_shift_name "$LIST")"
  [ -n "$NAME" ] || NAME="$NIGHTSHIFT_RUN"
  NAME="$(printf '%s' "$NAME" | tr -d '\r\n')"
else
  TEMPLATE="$(ns_templates_dir)/punch-list.md"
  [ -f "$TEMPLATE" ] || { printf 'plan-new: no shipped punch-list template at %s\n' "$TEMPLATE" >&2; exit 1; }
fi

KEY="$(ns_receipt_slug "$NAME")"
[ -n "$KEY" ] || { printf 'plan-new: %s has no letters or digits to name a file by\n' "$NAME" >&2; exit 1; }
REL="$(ns_layout_name "$NS" plans)/$KEY.md"
FILE="$DIR/$KEY.md"

if [ -L "$DIR" ] || { [ -e "$DIR" ] && [ ! -d "$DIR" ]; }; then
  printf 'plan-new: %s is not a folder\n' "$(ns_layout_name "$NS" plans)" >&2
  exit 2
fi
if [ -e "$FILE" ] || [ -L "$FILE" ]; then
  [ -f "$FILE" ] && [ ! -L "$FILE" ] || { printf 'plan-new: %s is not a plain file\n' "$REL" >&2; exit 2; }
  printf 'kept %s\n' "$REL"
  exit 0
fi
mkdir -p "$DIR" || { printf 'plan-new: could not create %s\n' "$(ns_layout_name "$NS" plans)" >&2; exit 1; }

TMP="$DIR/.$KEY.md.tmp.$$"
written=no
if {
  if [ -n "$LIST" ]; then
    _ns_archive_items open "$LIST"
  else
    printf '# Punch List — %s\n' "$NAME"
    # The shipped contract and gates: everything after the template's title line and before
    # `## Items`.
    # On a layout with run folders the plan's run does not exist yet: `$RUN` stays for Start to fill
    # when it places the plan in its run. Earlier layouts keep the shift at the top of the site.
    if ns_layout_per_run "$NS" punch-list; then
      ns_owner_template "$TEMPLATE" "$WORKSPACE"
    else
      ns_owner_template "$TEMPLATE" "$WORKSPACE" "$NS"
    fi | awk -f "$PROGRAMS/plan-new-template-head.awk"
    printf '## Items\n\n'
  fi
} >"$TMP" 2>/dev/null; then
  mv -f "$TMP" "$FILE" 2>/dev/null && written=yes
fi
if [ "$written" != yes ]; then
  rm -f "$TMP"
  printf 'plan-new: could not write %s\n' "$REL" >&2
  exit 1
fi
# The plan exists. Take its open items out of the run's list. If that fails, remove the plan
# just written so a retry is not a kept plan that leaves the items in both places.
if [ -n "$LIST" ]; then
  rest="$DIR/.$KEY.list.tmp.$$"
  if ! _ns_archive_items rest "$LIST" >"$rest" || ! mv -f "$rest" "$LIST"; then
    rm -f "$FILE" "$rest"
    printf 'plan-new: could not update %s\n' "$(ns_layout_name "$NS" punch-list)" >&2
    exit 1
  fi
fi
printf 'wrote %s\n' "$REL"
