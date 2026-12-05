#!/usr/bin/env bash
# archive-receipts.sh — file a shift into its archive folder, laid out the way it was live.
#
# The folder holds the shift's records at the paths they have under .nightshift/: the punch list,
# receipts/ with its index and the morning page, the parking lot and the snag log where the
# workspace keeps them (inbox/), and the shift log, the usage readings and the policy where the
# runtime keeps them (run/). Links between those records keep working as written. A link to one
# that stays live is repointed back to it in the filed page, which is the only copy filed.
#
# Only what is closed is filed, and each record lives in one place: the punch list's ticked items
# with its contract, the receipts of ticked items with every evidence folder they link to,
# including the folder named after the receipt, and the parking lot's and snag log's entries that
# carry a disposition. While an item is still open, the live side
# keeps the contract, the open items, their receipts, and the entries with no disposition, plus one
# Filed: pointer to the filed copy. When the shift has ended and nothing is open or stopped, the
# contract is filed with the items and what is left in runs/<run>/ moves into the archive at the
# same paths; lease and lock files are dropped, and the empty run folder is removed. A record
# leaves live storage only once its filed copy reads back. Once the shift has ended, its shift log
# moves and starts again, its usage readings and a policy of that shift still live move too, and a
# usage-<id>/ folder the Start preflight retired moves into the folder of the shift it belongs to.
# While a shift is armed, or before it has ended, nothing leaves live storage. A leftover shift
# report leaves only when named.
#
# Two different records under one name never overwrite each other: the filed one stands and the
# live one is kept. Skips hidden files and does not follow symlinks. Missing or empty receipts is
# success and creates no receipts folder.
# Archive-only. Hooks, start, status, Doctor, and recovery must never invoke this.
#
#   archive-receipts.sh [--project DIR] [--date YYYY-MM-DD] [--retire NAME]... [--carry-forward]
#
#   --retire NAME   a record established as closed, by file name. Repeatable. On an ended shift the
#                   receipts of ticked items and the shift's own records leave without a name; an
#                   open item's receipt never does.
#   --carry-forward on an ended run, send its open items to a plan and move its unanswered
#                   decisions and open snags to the project inbox. A .pending-filing marker does
#                   the same without this flag. Neither is asked here: the owner was asked already.
#
# Exit: 0 filed or nothing to file · 1 usage · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-$PWD}}"
RUN_NAME=""
DATE=""
RETIRE=""
CARRY=0
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'archive-receipts: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    --run)
      [ $# -ge 2 ] || { printf 'archive-receipts: --run needs a value\n' >&2; exit 1; }
      RUN_NAME="$2"
      shift 2
      ;;
    --date)
      [ $# -ge 2 ] || { printf 'archive-receipts: --date needs a value\n' >&2; exit 1; }
      DATE="$2"
      shift 2
      ;;
    --carry-forward)
      CARRY=1
      shift
      ;;
    --retire)
      [ $# -ge 2 ] || { printf 'archive-receipts: --retire needs a value\n' >&2; exit 1; }
      case "$2" in
        '' | */* | .*) printf 'archive-receipts: --retire takes a record name, not a path: %s\n' "$2" >&2; exit 1 ;;
      esac
      RETIRE="$RETIRE$2
"
      shift 2
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    *) printf 'archive-receipts: unknown argument: %s\n' "$1" >&2; exit 1 ;;
  esac
done

HOST="$(cd -P "$PROJECT" 2>/dev/null && pwd)" || {
  printf 'archive-receipts: cannot cd to %s\n' "$PROJECT" >&2
  exit 1
}

WORKSPACE="$HOST"
if [ -e "$HOST/.nightshift-link" ] || [ -L "$HOST/.nightshift-link" ]; then
  WORKSPACE="$(ns_workspace_root "$HOST" 2>/dev/null)" || {
    printf 'archive-receipts: invalid .nightshift-link — Nightshift will not guess a workspace\n' >&2
    exit 2
  }
fi

KIND="$(ns_state_kind "$WORKSPACE")"
case "$KIND" in
  malformed | future)
    printf 'archive-receipts: %s\n' "$(ns_state_refuse_message "$KIND")" >&2
    exit 2
    ;;
  absent)
    printf 'archive-receipts: no .nightshift/ at %s\n' "$WORKSPACE" >&2
    exit 2
    ;;
esac

NS="$WORKSPACE/.nightshift"
# In a workspace that keeps runs, Archive files one run: the one named, or the only one.
ns_run_choose "$NS" "$RUN_NAME" || {
  printf 'archive-receipts: %s\n' "$NS_RUN_ERR" >&2
  exit 2
}
# A helper keeps no records of its own: its item's receipt, snags and log lines are its parent's,
# and are filed with the parent.
if HELPER_PARENT="$(ns_layout_helper_field "$NS" "${NIGHTSHIFT_RUN-}" parent)"; then
  printf 'archive-receipts: nothing to file for %s: it is a helper of %s, whose records hold its work and are filed with that shift\n' "$NIGHTSHIFT_RUN" "$HELPER_PARENT"
  exit 0
fi
# Items worked while no hook ran are read back from the host transcript before anything is filed,
# so the filed receipt, index and morning page carry those figures.
if ns_lock "$NS"; then
  ns_usage_rebuild_unhooked "$NS" "$WORKSPACE" ||
    printf 'archive-receipts: usage not rebuilt from the session transcript\n' >&2
  ns_unlock "$NS"
else
  printf 'archive-receipts: usage not rebuilt: the accounting lock is busy\n' >&2
fi
declare ARMED_FILE ENDED_FILE USAGE_DIR USAGE_PREFIX POLICY_FILE RECEIPTS_REL USAGE_REL POLICY_REL JOURNAL_REL PUNCH_REL
urel=""
krel=""
ns_layout_set ARMED_FILE "$NS" armed
ns_layout_set ENDED_FILE "$NS" ended
ns_layout_set USAGE_DIR "$NS" usage
ns_layout_set USAGE_PREFIX "$NS" usage-shift ""
ns_layout_set POLICY_FILE "$NS" shift-policy
ns_layout_rel_set RECEIPTS_REL "$NS" receipts
ns_layout_rel_set USAGE_REL "$NS" usage
ns_layout_rel_set POLICY_REL "$NS" shift-policy
ns_layout_rel_set JOURNAL_REL "$NS" shift-log
ns_layout_rel_set PUNCH_REL "$NS" punch-list
if [ -z "$DATE" ]; then
  DATE="$(date +%Y-%m-%d)"
fi
case "$DATE" in
  [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
  *) printf 'archive-receipts: --date must be YYYY-MM-DD\n' >&2; exit 1 ;;
esac

# A closed record leaves live storage only when a shift has actually ended and the archived copy
# has been read back and matches. While a shift is armed nothing is removed at all: its receipts
# are what its own progress checks read, and a half-filed night is worse than an unfiled one.
ARMED=0
{ [ -e "$ARMED_FILE" ] || [ -L "$ARMED_FILE" ]; } && ARMED=1
ENDED=0
{ [ -f "$ENDED_FILE" ] && [ ! -L "$ENDED_FILE" ]; } && ENDED=1
ROTATE=0
[ "$ARMED" -eq 0 ] && [ "$ENDED" -eq 1 ] && ROTATE=1
if [ "$ROTATE" -eq 0 ] && [ -n "$RETIRE" ]; then
  if [ "$ARMED" -eq 1 ]; then
    printf 'archive-receipts: refuse to retire anything while the shift is armed\n' >&2
  else
    printf 'archive-receipts: refuse to retire anything before the shift has ended\n' >&2
  fi
  exit 2
fi

src="$(ns_receipts_dir "$WORKSPACE")"
# Where a shift is filed is the owner's, inside the state area. A root that would climb out of it,
# or reach through a symlink, is refused rather than followed.
if ! root="$(ns_archive_root "$WORKSPACE")"; then
  printf 'archive-receipts: archive.root must name a directory inside .nightshift/ — an absolute path, a path with .., or a symlink is not supported\n' >&2
  exit 2
fi
# Whose records these are. Once the shift has ended, the ending marker says which shift that was,
# even when a policy for the next one is already live; before then the live policy answers.
policy_id="$(ns_policy_shift_id "$WORKSPACE" 2>/dev/null)" || policy_id=""
ended_id="$(ns_ended_field "$WORKSPACE" shiftId)"
shift_id="$policy_id"
if [ "$ROTATE" -eq 1 ] && [ -n "$ended_id" ]; then
  shift_id="$ended_id"
elif [ -z "$shift_id" ] || [ "$shift_id" = unknown ]; then
  [ -z "$ended_id" ] || shift_id="$ended_id"
fi
if ! group="$(ns_archive_group "$WORKSPACE" "$DATE" "$shift_id")"; then
  printf 'archive-receipts: archive.root must name a directory inside .nightshift/\n' >&2
  exit 2
fi
dest="$group/$RECEIPTS_REL"
if [ -L "$src" ]; then
  printf 'archive-receipts: refuse to write through a symlink receipts path\n' >&2
  exit 2
fi
if [ -e "$src" ] && [ ! -d "$src" ]; then
  printf 'archive-receipts: receipts path is not a directory\n' >&2
  exit 2
fi
if [ -L "$root" ] || [ -L "$group" ] || [ -L "$dest" ]; then
  printf 'archive-receipts: refuse to write through a symlink archive path\n' >&2
  exit 2
fi
if { [ -e "$root" ] && [ ! -d "$root" ]; } \
  || { [ -e "$group" ] && [ ! -d "$group" ]; } \
  || { [ -e "$dest" ] && [ ! -d "$dest" ]; }; then
  printf 'archive-receipts: refuse to write through a non-directory archive path\n' >&2
  exit 2
fi

ns_receipt_anchor_run_ignore "$NS" \
  || printf 'archive-receipts: could not anchor run/ in %s; filed run records stay out of the receipts repository\n' \
    "$(ns_layout_name "$NS" gitignore)" >&2

# The run's overview is written before anything moves, so a copy filed with a finished run still
# names its items, their receipts and its start.
[ "$ROTATE" -ne 1 ] || ns_run_page_write "$NS" || true

# The receipts of items nobody finished. They stay live and are not filed, exactly as the box stays
# in the punch list, so the next shift extends the same file; they are filed once their item is
# ticked.
OPEN_NAMES="$(ns_receipts_open_names "$WORKSPACE")
"
TICKED_NAMES="$(ns_receipts_ticked_names "$WORKSPACE")
"

# in_list <name> <list> — status 0 when the newline-separated list holds that name.
in_list() {
  case "
$2" in
    *"
$1
"*) return 0 ;;
  esac
  return 1
}

# The names actually filed, so a --retire the run never copied is refused rather than ignored.
FILED=""
filed_folders=""
copied=0
removed=0
kept=""
filed_lines=""
# The pages this folder already held before this run. They were repointed when they were filed.
PREFILED="$(cd "$group" 2>/dev/null && find . -type f -name '*.md' ! -name '.*' 2>/dev/null | sed 's#^\./##')
"

# ensure_dir <dir> — create a folder inside the shift's folder, refusing one reached through a link.
ensure_dir() {
  mkdir -p "$1" || {
    printf 'archive-receipts: cannot create %s\n' "$1" >&2
    exit 2
  }
  if [ -L "$1" ]; then
    printf 'archive-receipts: refuse to write through a symlink archive path\n' >&2
    exit 2
  fi
}

# file_one <path> <dir> <keep|closed|own> — copy one record into dir, verify it, and retire the
# source when the shift has ended: `closed` when it was named or its item is ticked, `own` always,
# `keep` never. FILE_ONE_FILED says whether the record now has a verified archived copy.
FILE_ONE_FILED=0
file_one() {
  local f="$1" dir="$2" rule="$3" base
  FILE_ONE_FILED=0
  if [ "${f%/*}" = "$src" ]; then
    ns_receipt_refresh "$f" || { printf 'archive-receipts: receipt redraw failed: %s\n' "${f##*/}" >&2; exit 2; }
  fi
  base="${f##*/}"
  case "$base" in
    .* | '') return 0 ;;
  esac
  ensure_dir "$dir"
  # The leaf is checked too. A link left where this record is about to land would carry its bytes
  # somewhere else and then read back as a faithful copy, so the source stays put instead.
  if ! ns_archive_dest "$dir/$base"; then
    kept="$kept$base (a link or a directory is in the way of its archived copy)
"
    return 0
  fi
  if [ -e "$dir/$base" ]; then
    if ! ns_archive_same "$f" "$dir/$base" "$group" "$NS"; then
      # Two different records under one name. Neither is worth losing, so the one already filed
      # stands and the live one stays exactly where it is.
      kept="$kept$base (a different record is already filed under that name)
"
      return 0
    fi
  else
    cp "$f" "$dir/$base" || {
      printf 'archive-receipts: failed to copy %s\n' "$base" >&2
      exit 2
    }
    copied=$((copied + 1))
    if ! cmp -s "$f" "$dir/$base"; then
      kept="$kept$base (the archived copy does not match the source)
"
      return 0
    fi
  fi
  FILED="$FILED$base
"
  FILE_ONE_FILED=1
  [ "$ROTATE" -eq 1 ] || return 0
  case "$rule" in
    own) ;;
    closed) in_list "$base" "$RETIRE" || in_list "$base" "$TICKED_NAMES" || return 0 ;;
    *) return 0 ;;
  esac
  rm -f "$f" || {
    kept="$kept$base (could not be removed from live storage)
"
    return 0
  }
  if [ "${f%/*}" = "$src" ]; then ns_receipt_forget_sessions "$f" || return 1; fi
  removed=$((removed + 1))
}

# file_folder <live-dir> <archived-dir> <name> — one folder of readings, filed as one record: under
# its own name, only when every record in it was, and removed from live storage only then.
file_folder() {
  local live="$1" to="$2" name="$3" whole=1 f
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    if [ -f "$f" ] && [ ! -L "$f" ]; then
      file_one "$f" "$to" keep
      [ "$FILE_ONE_FILED" -eq 1 ] || whole=0
    else
      whole=0
    fi
  done <<FIND
$(find "$live" -mindepth 1 -maxdepth 1 ! -name '.*' 2>/dev/null)
FIND
  if [ "$whole" -eq 0 ]; then
    kept="$kept$name (not every record in it could be filed)
"
    return 0
  fi
  FILED="$FILED$name
"
  [ "$ROTATE" -eq 1 ] || return 0
  if rm -rf "$live" 2>/dev/null && [ ! -e "$live" ]; then
    removed=$((removed + 1))
  else
    kept="$kept$name (could not be removed from live storage)
"
  fi
}

# file_evidence <live-dir> <archived-dir> <receipt> — an item's evidence folder, filed beside its
# receipt file by file, and removed from live storage only once the receipt itself was and every
# file in it was filed.
file_evidence() {
  local live="$1" to="$2" receipt="$3" name="${1##*/}/" whole=1 rel f sub
  if [ -L "$live" ]; then
    kept="$kept$name (a link, not a folder of evidence)
"
    return 0
  fi
  while IFS= read -r rel; do
    [ -n "$rel" ] || continue
    rel="${rel#./}"
    f="$live/$rel"
    sub="$to"
    case "$rel" in */*) sub="$to/${rel%/*}" ;; esac
    if [ -f "$f" ] && [ ! -L "$f" ]; then
      file_one "$f" "$sub" keep
      [ "$FILE_ONE_FILED" -eq 1 ] || whole=0
    else
      whole=0
    fi
  done <<FIND
$(cd "$live" 2>/dev/null && find . -mindepth 1 ! -type d ! -path '*/.*' 2>/dev/null | LC_ALL=C sort)
FIND
  if [ "$whole" -eq 0 ]; then
    kept="$kept$name (not every file in it could be filed)
"
    return 0
  fi
  [ "$ROTATE" -eq 1 ] || return 0
  # A receipt that stayed live keeps its evidence beside it.
  [ ! -e "$receipt" ] || return 0
  if rm -rf "$live" 2>/dev/null && [ ! -e "$live" ]; then
    removed=$((removed + 1))
  else
    kept="$kept$name (could not be removed from live storage)
"
  fi
}

# receipt_evidence_folders <receipt> — one folder name per line: each directory beside the receipt
# that a relative link in it points into. The same links archive-links.awk would repoint.
receipt_evidence_folders() {
  local awk_bin
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk_bin="$(ns_rules_awk_bin)" || awk_bin="awk"
  "$awk_bin" -f "$_here/archive-evidence-folders.awk" "$1"
}

# file_receipt_evidence <folder> — one folder beside the receipt being filed. The folder named
# after that receipt always qualifies. A link qualifies when it points into another folder beside
# the receipt. A folder named after a different receipt that is still live belongs to that
# receipt: it is filed when that receipt is, and it stays while the item is open. Each name once.
file_receipt_evidence() {
  local folder="$1" live owner
  [ -n "$folder" ] || return 0
  case "$folder" in '' | .* | */* | *\\*) return 0 ;; esac
  in_list "$folder" "$filed_folders" && return 0
  live="$src/$folder"
  [ -d "$live" ] || [ -L "$live" ] || return 0
  owner="$src/$folder.md"
  if [ "$owner" != "$f" ] && { [ -e "$owner" ] || [ -L "$owner" ]; }; then
    return 0
  fi
  filed_folders="$filed_folders$folder
"
  file_evidence "$live" "$dest/$folder" "$f"
}

# live_stub <file> — status 0 when nothing of the owner's is left: a restarted shift log, or an
# inbox file whose entries were filed and left the template, a heading and a Filed: pointer.
# A paragraph a person wrote is not a stub.
live_stub() {
  ns_archive_page_stub "$1"
}

# ordinary_run_files <run-dir> — the run's ordinary files, one per line. Hidden files, lock
# directories and *.tmp.* staging are not records; the clear step drops them.
ordinary_run_files() {
  find "$1" \( -name '.*' -o -name '*.tmp.*' \) -prune -o -type f -print
}

# file_finished_run_files <run-dir> — copy what is left in a finished run into the archive, through
# file_one, at the path it has live. The snag log and the parking lot stay for the pass that files
# every remaining entry. A receipts index is a view, so the live one is removed and the archive
# writes its own. A stub whose archived copy is already there is removed.
file_finished_run_files() {
  local run_dir="$1" f rel dest_dir snag_live="" park_live=""
  ns_layout_set snag_live "$NS" snag-log || snag_live=""
  ns_layout_set park_live "$NS" parking-lot || park_live=""
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    # A parking lot with no bullet is the page of its decisions, and is filed with them.
    if [ "$f" = "$snag_live" ] || { [ "$f" = "$park_live" ] && grep -q '^- ' "$f"; }; then
      continue
    fi
    rel="${f#"$NS"/}"
    case "$rel" in
      */receipts/README.md) rm -f "$f"; continue ;;
    esac
    if [ -e "$group/$rel" ] && live_stub "$f"; then
      rm -f "$f"
      continue
    fi
    case "$rel" in
      */*) dest_dir="$group/${rel%/*}" ;;
      *) dest_dir="$group" ;;
    esac
    file_one "$f" "$dest_dir" own
    if [ -e "$f" ]; then
      RUN_FOLDER_BLOCKED=1
    fi
  done <<FIND
$(ordinary_run_files "$run_dir")
FIND
}

# clear_finished_run <run-dir> — drop a stub, then lease, lock and every other
# hidden file, and remove the empty folder. A real file that could not be filed keeps the folder.
clear_finished_run() {
  local run_dir="$1" f
  [ "${RUN_FOLDER_BLOCKED:-0}" -eq 0 ] || return 0
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    if live_stub "$f"; then
      rm -f "$f"
      continue
    fi
    kept="$kept${f#"$NS"/} (left in the run folder)
"
    return 0
  done <<FIND
$(ordinary_run_files "$run_dir")
FIND
  find "$run_dir" -depth \( -name '.*' -o -name '*.tmp.*' -o -type l \) -exec rm -rf {} + 2>/dev/null || true
  find "$run_dir" -depth -type d -exec rmdir {} \; 2>/dev/null || true
  if [ -d "$run_dir" ]; then
    kept="$kept${run_dir#"$NS"/} (could not be removed from live storage)
"
  else
    printf 'archive-receipts: filed the run folder %s\n' "${run_dir#"$NS"/}"
  fi
}

# release_recorded_worktree <record> <kind> — remove one recorded worktree once its branch is in
# the owner's checkout, and keep the branch. <kind> is shift, helper or reviewer, and is only how
# the line names it. An unmerged branch, or a worktree with changes that are not committed, stays
# and is named. A folder or branch that is already gone is not an error: the record is cleared and
# the line says it was already removed. A link is never followed. A folder that is not a checkout,
# whose branch is still there, is left alone.
release_recorded_worktree() {
  local record="$1" kind="$2" path branch checkout
  [ -f "$record" ] && [ ! -L "$record" ] || return 0
  path="$(ns_record_get "$record" path || true)"
  path="${path%$'\r'}"
  [ -n "$path" ] || return 0
  [ ! -L "$path" ] || return 0
  if [ ! -d "$path" ]; then
    rm -f "$record"
    printf 'archive-receipts: the %s worktree %s was already removed\n' "$kind" "$path"
    return 0
  fi
  branch="$(ns_record_get "$record" branch || true)"
  branch="${branch%$'\r'}"
  checkout="$(ns_record_get "$record" checkout || true)"
  checkout="${checkout%$'\r'}"
  if [ -n "$branch" ] && [ -d "$checkout" ] &&
    git -C "$checkout" rev-parse --is-inside-work-tree >/dev/null 2>&1 &&
    ! git -C "$checkout" show-ref --verify --quiet "refs/heads/$branch"; then
    rm -f "$record"
    printf 'archive-receipts: the %s worktree %s was already removed\n' "$kind" "$path"
    return 0
  fi
  git -C "$path" rev-parse --show-toplevel >/dev/null 2>&1 || return 0
  if git -C "$checkout" merge-base --is-ancestor "$branch" HEAD 2>/dev/null; then
    if git -C "$checkout" worktree remove "$path" >/dev/null 2>&1; then
      rm -f "$record"
      printf 'archive-receipts: removed the %s worktree %s; branch %s is merged and kept\n' "$kind" "$path" "$branch"
    else
      printf 'archive-receipts: kept the %s worktree %s: it holds changes or files that are not committed\n' "$kind" "$path" >&2
    fi
  else
    printf 'archive-receipts: kept the %s worktree %s: branch %s is not merged into %s\n' "$kind" "$path" "$branch" "$checkout" >&2
  fi
}

# release_helper_worktrees <run-dir> — each helper folder of a finished run, after it has been
# brought into the run. A reviewer is named as one. A folder with no worktree record is skipped.
release_helper_worktrees() {
  local helpers="$1/helpers" base dir record kind
  [ -d "$helpers" ] && [ ! -L "$helpers" ] || return 0
  while IFS= read -r base; do
    [ -n "$base" ] || continue
    dir="$helpers/$base"
    [ -d "$dir" ] && [ ! -L "$dir" ] || continue
    kind=helper
    case "$base" in
      review-*) kind=reviewer ;;
    esac
    record="$dir/run/shift-worktree"
    release_recorded_worktree "$record" "$kind"
  done <<NAMES
$(
  for entry in "$helpers"/*; do
    [ -d "$entry" ] && [ ! -L "$entry" ] || continue
    printf '%s\n' "${entry##*/}"
  done | sort
)
NAMES
}

if [ -d "$src" ]; then
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    [ -f "$f" ] || continue
    [ -L "$f" ] && continue
    base="${f##*/}"
    # The index is a view of a set of receipts, so each side of the move gets its own, written
    # below from what is actually there. The live one is never filed as a record of its own.
    [ "$base" = README.md ] && continue
    # An open item's receipt stays live only, until its item is ticked.
    in_list "$base" "$OPEN_NAMES" && continue
    file_one "$f" "$dest" closed
    [ "$FILE_ONE_FILED" -eq 1 ] || continue
    # The folder named after the receipt, then every other folder beside it that a relative link
    # points into. Read the filed copy: the live receipt may already have been retired.
    filed_folders=""
    file_receipt_evidence "${base%.md}"
    while IFS= read -r folder; do
      [ -n "$folder" ] || continue
      file_receipt_evidence "$folder"
    done <<FOLDERS
$(receipt_evidence_folders "$dest/$base")
FOLDERS
  done <<FIND
$(find "$src" -maxdepth 1 -type f ! -name '.*' 2>/dev/null)
FIND
fi

# Once the shift has ended, its own records follow it: the usage readings, the policy when no
# clock-out filed it, and the shift log.
if [ "$ROTATE" -eq 1 ]; then
  if [ -d "$USAGE_DIR" ] && [ ! -L "$USAGE_DIR" ]; then
    file_folder "$USAGE_DIR" "$group/$USAGE_REL" "${USAGE_DIR##*/}"
  fi
  if [ -f "$POLICY_FILE" ] && [ ! -L "$POLICY_FILE" ] && [ -n "$policy_id" ] && [ "$policy_id" = "$shift_id" ]; then
    policy_dir="$group"
    case "$POLICY_REL" in */*) policy_dir="$group/${POLICY_REL%/*}" ;; esac
    file_one "$POLICY_FILE" "$policy_dir" own
    [ "$FILE_ONE_FILED" -eq 0 ] || filed_lines="${filed_lines}archive-receipts: filed the shift policy as $group/$POLICY_REL
"
  fi
  if journal="$(ns_archive_file_journal "$WORKSPACE" "$group")"; then
    [ -z "$journal" ] || filed_lines="${filed_lines}archive-receipts: filed the shift log as $journal
"
  else
    kept="$kept${JOURNAL_REL##*/} (the shift log could not be filed)
"
  fi
fi

# A usage-<id>/ folder is a closed shift's readings, set aside by the Start preflight. It goes to the
# folder that shift claimed, at the path the readings have live, or into this shift's folder under
# its own name when no folder is that shift's or its readings are already there.
for u in "$USAGE_PREFIX"*; do
  if ! { [ -d "$u" ] && [ ! -L "$u" ]; }; then continue; fi
  ubase="${u##*/}"
  [ "$ubase" != "${USAGE_PREFIX##*/}" ] || continue
  owner_dir="$(ns_archive_folder_of "$WORKSPACE" "${ubase#"${USAGE_PREFIX##*/}"}")"
  if [ -n "$owner_dir" ] && [ ! -e "$owner_dir/$USAGE_REL" ]; then
    to="$owner_dir/$USAGE_REL"
  else
    ns_layout_rel_set urel "$NS" usage-shift "${ubase#"${USAGE_PREFIX##*/}"}"
    to="$group/$urel"
  fi
  file_folder "$u" "$to" "$ubase"
done

# A leftover shift-report.md (not yet migrated into receipts/) still travels.
ns_layout_rel_at report 0 previous-report
report="$NS/$report"
if [ -f "$report" ] && [ ! -L "$report" ]; then
  file_one "$report" "$group" closed
fi

# The parking lot, the snag log and the plan record: their handled entries are filed, their open
# entries stay live.
# They are written with their links already repointed, so the link pass below leaves them alone.
label="$(ns_archive_review_label "${group##*/}" "$shift_id" "$(ns_archive "$WORKSPACE" layout)")"
REPOINTED="$PUNCH_REL
"
for key in snag-log parking-lot plan-record; do
  ns_layout_rel_set krel "$NS" "$key"
  REPOINTED="$REPOINTED$krel
"
  ns_archive_file_review_source "$WORKSPACE" "$key" "$group" "$label" || {
    printf 'archive-receipts: could not file snag, parking or plan records\n' >&2
    exit 2
  }
done
ns_archive_check_review_pointers "$WORKSPACE" || {
  printf 'archive-receipts: could not check the filed pointers\n' >&2
  exit 2
}

# Carry runs after the handled entries are filed and before a finished run is decided, so the
# open records leave the run and the list no longer counts the items that went to a plan.
# A no (no flag, and no clock-out marker) files them as it always has.
carry=0
if [ "$ROTATE" -eq 1 ] && [ "$CARRY" -eq 1 ]; then
  carry=1
elif [ "$ROTATE" -eq 1 ]; then
  _pending=""
  ns_layout_set _pending "$NS" pending-filing || _pending=""
  if [ -n "$_pending" ] && [ -f "$_pending" ] && [ ! -L "$_pending" ]; then
    carry=1
  fi
fi
if [ "$carry" -eq 1 ] && ns_layout_per_run "$NS" punch-list && [ -n "${NIGHTSHIFT_RUN:-}" ]; then
  _punch=""
  ns_layout_set _punch "$NS" punch-list || _punch=""
  _open=0
  if [ -e "$_punch" ] && [ ! -L "$_punch" ]; then
    _open="$(ns_open_boxes "$_punch")" || {
      printf 'archive-receipts: could not read the punch list\n' >&2
      exit 2
    }
  fi
  if [ "$_open" -gt 0 ]; then
    plan_out="$(bash "$_here/plan-new.sh" --project "$WORKSPACE" --from-run "$NIGHTSHIFT_RUN" 2>&1)" || {
      printf 'archive-receipts: open items were not carried\n%s\n' "$plan_out" >&2
      exit 2
    }
    plan_line="$(printf '%s\n' "$plan_out" | awk 'NF { line = $0 } END { print line }')"
    filed_lines="${filed_lines}archive-receipts: carried open items: ${plan_line}
"
  fi
  ns_carry_open_decisions "$NS" || {
    printf 'archive-receipts: open decisions were not carried\n' >&2
    exit 2
  }
  ns_carry_open_snags "$NS" || {
    printf 'archive-receipts: open snags were not carried\n' >&2
    exit 2
  }
fi

# A finished run has ended, and its list has no open item and no stopped item. An absent list
# has no open work. The decision is taken before the punch list is filed, because a finished
# list is removed.
finish_run=0
run_dir=""
RUN_FOLDER_BLOCKED=0
if [ "$ROTATE" -eq 1 ] && ns_layout_per_run "$NS" punch-list && [ -n "${NIGHTSHIFT_RUN:-}" ]; then
  run_rel="$(ns_layout_run_dir "$NS" "$NIGHTSHIFT_RUN")" || run_rel="runs/$NIGHTSHIFT_RUN"
  run_dir="$NS/$run_rel"
  if [ -d "$run_dir" ] && [ ! -L "$run_dir" ]; then
    _punch=""
    ns_layout_set _punch "$NS" punch-list || _punch=""
    if [ ! -e "$_punch" ]; then
      finish_run=1
    else
      _open="$(ns_open_boxes "$_punch" 2>/dev/null)" || _open=1
      _stopped="$(ns_stopped_boxes "$_punch" 2>/dev/null)" || _stopped=1
      if [ "$_open" -eq 0 ] && [ "$_stopped" -eq 0 ]; then
        finish_run=1
      fi
    fi
  fi
fi

# The punch list, once the shift has ended: its contract and ticked items are filed. Open items
# keep the contract live. A finished list is filed whole and removed. While it is armed the list
# is its contract and nothing here touches it.
if [ "$ROTATE" -eq 1 ]; then
  punch_filed="$(ns_archive_punch_list "$WORKSPACE" "$group" "$shift_id" "$DATE")"
  case "$?" in
    0) [ -z "$punch_filed" ] || filed_lines="${filed_lines}archive-receipts: filed the punch list as $punch_filed
" ;;
    3) printf 'archive-receipts: a different punch list is already filed at %s; the live list is unchanged\n' \
         "$group/$PUNCH_REL" >&2 ;;
    *) printf 'archive-receipts: could not file the punch list into %s\n' "$group" >&2 ;;
  esac
fi
if [ "$finish_run" -eq 1 ] && [ -n "${_punch:-}" ] && [ -e "$_punch" ]; then
  finish_run=0
fi

# A shift that ran in its own worktree leaves the folder once its branch is in the owner's checkout.
# The branch itself is never deleted, and a worktree whose branch is not merged stays and is named.
# A folder or branch already gone is not an error. This runs before a finished run's folder is
# removed, so the record is still there to read. A record left by an earlier shift is never followed.
if [ "$ROTATE" -eq 1 ]; then
  wt_shift="$(ns_shift_worktree_field "$WORKSPACE" shift 2>/dev/null || true)"
  wt_current="$(ns_policy_shift_id "$WORKSPACE" 2>/dev/null || true)"
  wt_ended="$(ns_ended_field "$WORKSPACE" shiftId 2>/dev/null || true)"
  wt_shift="${wt_shift%$'\r'}"
  wt_current="${wt_current%$'\r'}"
  wt_ended="${wt_ended%$'\r'}"
  if [ -n "$wt_shift" ] && { [ "$wt_shift" = "$wt_current" ] || [ "$wt_shift" = "$wt_ended" ] ||
    [ "$wt_shift" = "$NS_SHIFT_CONTINUED" ]; }; then
    if wt_record="$(ns_layout_path "$NS" shift-worktree)"; then
      release_recorded_worktree "$wt_record" shift
    fi
  fi
fi

# What is left in a finished run moves to the same place under the archive folder. Lease and lock
# files are dropped. The snag log and the parking lot then give up every remaining entry, and the
# empty folder is removed. Nothing here runs for a run that still has an open item.
if [ "$finish_run" -eq 1 ]; then
  # A helper started before its folder moved inside the shift still sits beside it. Bring it in
  # first, so the copy below files the shift and its helpers as one folder.
  if ! ns_layout_adopt_helpers "$NS" "$NIGHTSHIFT_RUN"; then
    printf 'archive-receipts: could not move helpers into %s\n' "$NIGHTSHIFT_RUN" >&2
    exit 2
  fi
  # Helpers sit inside the run now, including one that was still beside it. Each worktree is
  # removed the same way the shift's was, and the record is still here to read.
  release_helper_worktrees "$run_dir"
  file_finished_run_files "$run_dir"
  for key in snag-log parking-lot; do
    ns_archive_file_review_source "$WORKSPACE" "$key" "$group" "$label" all || {
      printf 'archive-receipts: could not file snag, parking or plan records\n' >&2
      exit 2
    }
  done
  clear_finished_run "$run_dir"
fi

# The archive gets the index of what landed in it, written before the link pass so a receipt that
# links to its index has one to link to.
if [ -d "$dest" ]; then
  ns_receipts_write_archive_index "$dest" "$(ns_receipts_shift_date "$WORKSPACE")" "$OPEN_NAMES"
fi

# Every page filed by this run keeps working from where it now sits. A record filed beside it is
# reached exactly as written; one that stayed live is further away and its link says so. A page
# filed on an earlier run was repointed then and is left alone. The shift log is raw evidence and
# stays as written.
ARCHIVED_PATHS="$(cd "$group" 2>/dev/null && find . -type f ! -name '.*' ! -name '*.original.md' 2>/dev/null |
  sed 's#^\./##')"
# rewrite_moved <filed page>
rewrite_moved() {
  local page="$1" base
  [ -f "$page" ] && [ ! -L "$page" ] || return 0
  base="${page##*/}"
  if ns_archive_relocate "$page" "$page" "$group" "$NS" >"${page%/*}/.$base.relocated" 2>/dev/null; then
    if cmp -s "$page" "${page%/*}/.$base.relocated"; then
      rm -f "${page%/*}/.$base.relocated"
    else
      mv "${page%/*}/.$base.relocated" "$page" || rm -f "${page%/*}/.$base.relocated"
    fi
  else
    rm -f "${page%/*}/.$base.relocated"
    kept="$kept$base (its links were left as written)
"
  fi
}
while IFS= read -r rel; do
  [ -n "$rel" ] || continue
  case "$rel" in
    *.md) ;;
    *) continue ;;
  esac
  [ "$rel" != "$JOURNAL_REL" ] || continue
  # The index is written into the folder it describes, so its links are already siblings there.
  [ "$rel" != "$RECEIPTS_REL/README.md" ] || continue
  in_list "$rel" "$PREFILED" && continue
  in_list "$rel" "$REPOINTED" && continue
  rewrite_moved "$group/$rel"
done <<PAGES
$ARCHIVED_PATHS
PAGES

# The live folder lists the work still in hand, and loses its index when there is nothing left
# to list.
ns_receipts_write_index "$WORKSPACE" remaining
ns_decisions_build "$NS" || printf 'archive-receipts: the decisions pages were not rebuilt\n' >&2

unmatched=""
while IFS= read -r wanted; do
  [ -n "$wanted" ] || continue
  in_list "$wanted" "$FILED" && continue
  unmatched="$unmatched  $wanted
"
done <<RETIRE_NAMES
$RETIRE
RETIRE_NAMES
if [ -n "$unmatched" ]; then
  printf 'archive-receipts: refused to retire — this run filed no such record:\n' >&2
  printf '%s' "$unmatched" >&2
fi

if [ -n "$kept" ]; then
  printf 'archive-receipts: kept in live storage:\n' >&2
  printf '%s' "$kept" >&2
fi

if [ "$copied" -ne 0 ] || [ "$removed" -ne 0 ] || [ -n "$filed_lines" ]; then
  printf '%s\n' "$group"
  [ "$removed" -eq 0 ] || printf 'archive-receipts: retired %s closed record(s) from live storage\n' "$removed"
fi
printf '%s' "$filed_lines"
exit 0
