#!/usr/bin/env bash
# evidence-archive.sh — file tonight's findings ledger into the shift's archive folder.
#
#   evidence-archive.sh --project DIR [--shift-id ID]
#
# Appends the live findings ledger to the shift's folder, at the path the ledger has live
# (`run/evidence/findings.jsonl`), when the ledger exists and is non-empty, and leaves the live file
# empty so the next shift starts lean. A ledger already filed for the shift keeps every record and
# gains the new ones. Best effort: a missing ledger or unreadable shiftId exits 0 with no output.
#
# The ledger's writers are held off while it is filed, and the records move through
# `findings.jsonl.archiving` beside it: an archive interrupted at any point and run again files
# every record exactly once.
#
# Exit: 0 ok or nothing to do · 1 usage · 2 contract failure
set -u

_here="${BASH_SOURCE[0]%/*}"
[ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

usage() {
  awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0" >&2
  exit 1
}

die() {
  printf 'evidence-archive: %s\n' "$1" >&2
  exit "$2"
}

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-$PWD}}"
SHIFT_ID=""

while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || usage
      PROJECT="$2"
      shift 2
      ;;
    --shift-id)
      [ $# -ge 2 ] || usage
      SHIFT_ID="$2"
      shift 2
      ;;
    -h | --help) usage ;;
    *) die "unknown argument: $1" 1 ;;
  esac
done

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || WORKSPACE="$PROJECT"
NS="$WORKSPACE/.nightshift"
JSONL="$(ns_layout_path "$NS" evidence)/findings.jsonl"

STAGE="$JSONL.archiving"
LOCK="$JSONL.lock"
plain() { [ -f "$1" ] && [ ! -L "$1" ]; }
{ plain "$JSONL" && [ -s "$JSONL" ]; } || plain "$STAGE" || exit 0

if [ -z "$SHIFT_ID" ]; then
  SHIFT_ID="$(ns_policy_shift_id "$WORKSPACE" 2>/dev/null)" || SHIFT_ID=""
fi
[ -n "$SHIFT_ID" ] || SHIFT_ID=unknown

# The shift's own folder, at the path the ledger has live: the archive reads like the live site.
dated="$(ns_archive_group "$WORKSPACE" "$(date '+%Y-%m-%d')" "$SHIFT_ID")" ||
  die 'archive.root must name a directory inside .nightshift/' 2
[ ! -L "$dated" ] || die 'refuse to write through a symlink archive path' 2
ns_layout_rel_set rel "$NS" evidence
# shellcheck disable=SC2154 # assigned by name by the layout helper
dest="$dated/$rel/findings.jsonl"
ns_archive_dest "$dest" || die "refuse to write through $dest" 2
mkdir -p "${dest%/*}" || die "cannot create ${dest%/*}" 2

ns_pid_lock "$LOCK" 50 || die "the ledger $JSONL stayed locked by another writer for ten seconds" 2
trap 'ns_pid_unlock "$LOCK"' EXIT

# file_stage — the staged records join the filed ledger once: a filed ledger that already ends with
# them is the mark of an archive interrupted after it wrote them.
file_stage() {
  local size tmp="$dest.tmp.$$"
  plain "$STAGE" || return 0
  size="$(wc -c <"$STAGE" | tr -d '[:space:]')"
  if ! { plain "$dest" && tail -c "$size" "$dest" | cmp -s - "$STAGE"; }; then
    if ! { { [ ! -f "$dest" ] || cat "$dest"; } && cat "$STAGE"; } >"$tmp" || ! mv -f "$tmp" "$dest"; then
      rm -f "$tmp"
      die "cannot append $STAGE to $dest" 2
    fi
  fi
  rm -f "$STAGE" || die "cannot remove $STAGE" 2
}

file_stage
if plain "$JSONL" && [ -s "$JSONL" ]; then
  mv -f "$JSONL" "$STAGE" || die "cannot stage $JSONL" 2
  : >"$JSONL" || die "cannot empty $JSONL" 2
  file_stage
fi
printf '%s\n' "$dest"
exit 0
