#!/usr/bin/env bash
# scaffold.sh — copy the state templates into the workspace, never over an existing file.
#
#   scaffold.sh --project <ws> [--list] [<file>...]
#
# With no file named it writes what every shift uses: the punch list, the parking lot, the snag
# log, the drafting table, and the shift log's header, and records the workspace once on the
# person's project list. The rest waits until something needs it:
# `work-orders` when Hunt stages an order, `product` (the opportunity map and the research notes)
# when a product-evolution item is cut, `plan-record` when the plan room opens, and `shared` (the
# site's .gitignore and .gitattributes) when a team shares its records through Git. Each file lands
# where the workspace's layout keeps it, and a `.nightshift/` this run creates gets the current
# state-version first.
#
# Copying a file does not require its text: the model reads none of the templates, and what that
# saves in context it also saves in fidelity — a copy cannot paraphrase.
#
# Never clobbers. A file already in `.nightshift/` is the owner's, whatever it now contains, so an
# existing name is reported `kept` and left exactly as it is. Running this twice is safe, and that
# is what makes it usable as a repair.
#
# The copy resolves `$NIGHTSHIFT_WORKSPACE` and `$NS` to the paths this workspace actually has,
# because the owner reads their copy and a person cannot paste a shell variable they do not have.
# The shipped template is never changed.
#
# Prints one line per file: `wrote <path>` or `kept <path>`, relative to `.nightshift/`.
# Exit: 0 done · 1 usage · 2 refused
set -u

_here="${BASH_SOURCE[0]%/*}"
[ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
_here="$(cd -P "$_here" && pwd)" || exit 2
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"
# shellcheck source=plugins/nightshift/lib/projects.sh
. "$_here/../lib/projects.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-$PWD}}"
LIST=no
NAMES=""
while [ $# -gt 0 ]; do
  case "$1" in
    --project)
      [ $# -ge 2 ] || { printf 'scaffold: --project needs a value\n' >&2; exit 1; }
      PROJECT="$2"
      shift 2
      ;;
    --list)
      LIST=yes
      shift
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
    work-orders | opportunity-map | product-research | plan-record)
      NAMES="$NAMES $1"
      shift
      ;;
    product)
      NAMES="$NAMES opportunity-map product-research"
      shift
      ;;
    shared)
      NAMES="$NAMES gitignore gitattributes"
      shift
      ;;
    -*) printf 'scaffold: unknown argument: %s\n' "$1" >&2; exit 1 ;;
    *) printf 'scaffold: %s is not a file scaffold writes on request (work-orders, product, plan-record, shared)\n' "$1" >&2; exit 1 ;;
  esac
done
[ -n "$NAMES" ] || NAMES="punch-list parking-lot snag-log drafting-table"

TEMPLATES="$(ns_templates_dir)"
[ -d "$TEMPLATES" ] || {
  printf 'scaffold: no templates at %s\n' "$TEMPLATES" >&2
  exit 2
}

# template_for <key> — the shipped template a key is copied from: <key>.md, or <key>.txt for a file
# that is not Markdown.
template_for() {
  if [ -f "$TEMPLATES/$1.md" ]; then printf '%s' "$TEMPLATES/$1.md"; else printf '%s' "$TEMPLATES/$1.txt"; fi
}

if [ "$LIST" = yes ]; then
  for key in punch-list parking-lot snag-log drafting-table work-orders opportunity-map product-research plan-record gitignore gitattributes; do
    t="$(template_for "$key")"
    [ -f "$t" ] && printf '%s\n' "${t##*/}"
  done
  exit 0
fi

HOST="$(cd -P "$PROJECT" 2>/dev/null && pwd)" || {
  printf 'scaffold: cannot cd to %s\n' "$PROJECT" >&2
  exit 1
}
WORKSPACE="$HOST"
if [ -e "$HOST/.nightshift-link" ] || [ -L "$HOST/.nightshift-link" ]; then
  WORKSPACE="$(ns_workspace_root "$HOST" 2>/dev/null)" || {
    printf 'scaffold: invalid .nightshift-link — Nightshift will not guess a workspace\n' >&2
    exit 2
  }
fi
NS="$WORKSPACE/.nightshift"
ns_state_dir_ensure "$WORKSPACE" 2>/dev/null || {
  printf 'scaffold: cannot create %s\n' "$NS" >&2
  exit 2
}

# first_run — a per-run file needs a run to live in. A workspace with none gets its first run here,
# named the way every run is named (a shift with no name yet is named by date); one with several
# and none named refuses rather than guess.
first_run() {
  local run runs
  ns_layout_run_set run "$NS" && return 0
  if [ -n "${NIGHTSHIFT_RUN-}" ]; then
    printf 'scaffold: NIGHTSHIFT_RUN is not a run folder name: %s\n' "$NIGHTSHIFT_RUN" >&2
    exit 2
  fi
  runs="$(ns_layout_runs "$NS")"
  if [ -n "$runs" ]; then
    printf 'scaffold: several runs and none named - set NIGHTSHIFT_RUN to one of: %s\n' "$(printf '%s' "$runs" | tr '\n' ' ')" >&2
    exit 2
  fi
  ns_run_dir "$WORKSPACE" "$(date +%Y-%m-%d)" unknown "" >/dev/null || {
    printf 'scaffold: cannot create a run folder under %s/runs\n' "$NS" >&2
    exit 2
  }
}

# write <key> <template|line> <source> — one file, copied from a template or holding one line,
# unless the name is taken.
write() {
  local key="$1" kind="$2" src="$3" dest rel ok run run_rel home="$NS"
  if ns_layout_per_run "$NS" "$key"; then
    first_run
    if ns_layout_run_set run "$NS"; then
      run_rel="$(ns_layout_run_dir "$NS" "$run")" || run_rel="runs/$run"
      home="$NS/$run_rel"
    fi
  fi
  ns_layout_set dest "$NS" "$key" || return 0
  ns_layout_rel_set rel "$NS" "$key"
  # A name that is already taken is the owner's, whatever it holds and whatever kind of file it is.
  if [ -e "$dest" ] || [ -L "$dest" ]; then
    printf 'kept %s\n' "$rel"
    return 0
  fi
  mkdir -p "${dest%/*}" 2>/dev/null || {
    printf 'scaffold: cannot create %s\n' "${dest%/*}" >&2
    exit 2
  }
  # The owner's copy carries resolved paths: a person pasting a command out of their own punch
  # list has no `$NS`. The shipped template is never changed.
  ok=0
  if [ "$kind" = template ]; then
    ns_owner_template "$src" "$WORKSPACE" "$home" >"$dest" 2>/dev/null && ok=1
  else
    printf '%s\n' "$src" >"$dest" 2>/dev/null && ok=1
  fi
  if [ "$ok" -eq 1 ]; then
    printf 'wrote %s\n' "$rel"
  else
    rm -f "$dest" 2>/dev/null || :
    printf 'scaffold: cannot write %s\n' "$dest" >&2
    exit 2
  fi
}

for key in $NAMES; do
  t="$(template_for "$key")"
  [ -f "$t" ] || {
    printf 'scaffold: no template for %s\n' "$key" >&2
    exit 2
  }
  write "$key" template "$t"
done
case " $NAMES " in
  *" punch-list "*)
    write shift-log line '# Shift Log'
    # The runtime's markers land beside the shift log from the first arming on.
    ns_layout_parent "$NS" armed || :
    ns_projects_remember "$WORKSPACE" || :
    ;;
esac
exit 0
