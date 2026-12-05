#!/usr/bin/env bash
# layout.sh — where each state file sits under .nightshift/. It needs nothing else, so the idle
# and cold-stop hooks load it on its own to find the markers before the library loads; lib.sh loads
# it with the rest of the library.

# State layout. Every path under .nightshift/ comes from state-layout.tsv beside this file, read
# once when this file loads: a key resolves to the path its workspace's layout gives it. Layout
# 3 is the one this plugin writes; a workspace on an earlier layout keeps the paths it has, so an
# upgraded plugin goes on guarding it, a shift armed before the upgrade included.
#
# Layout 3 keeps each shift in its own folder, `runs/<run>/`. A helper of that shift lives in
# `runs/<run>/helpers/<role>-<item>/`; a helper folder already at `runs/<name>/` is still that run.
# A per-run key resolves inside the run the caller names in NIGHTSHIFT_RUN; with none named, inside
# the only run the workspace has. With several runs and none named it resolves inside
# `runs/.unnamed/`, a folder no run is ever given (a run name never starts with a dot): nothing
# guesses between two runs, a caller reads no punch list, no armed marker and no session there, and
# so stands off every shift.
NS_LAYOUT_VERSION=3

_ns_layout_load() { # <table>
  local key since path kind reach v
  NS_LAYOUT_ROWS=''
  NS_LAYOUT_PARENT_KEYS=' '
  while IFS=$'\t' read -r key since path kind reach; do
    case "$key" in '' | '#'*) continue ;; esac
    NS_LAYOUT_ROWS="$NS_LAYOUT_ROWS$key	$since	$path	$kind
"
    case "$kind" in field | retired | stray) continue ;; esac
    [ "$reach" != parent ] || NS_LAYOUT_PARENT_KEYS="$NS_LAYOUT_PARENT_KEYS$key "
    v="$since"
    while [ "$v" -le "$NS_LAYOUT_VERSION" ]; do
      printf -v "_NS_L${v}_${key//-/_}" '%s' "$path"
      v=$((v + 1))
    done
  done <"$1"
}

# ns_layout_version_set <var> <state-dir> — the layout this state directory uses: its
# state-version when that is a layout this plugin knows, 1 for version 1, legacy and a marker that
# cannot be read. A newer marker reads as the newest layout; the state-version check refuses it.
ns_layout_version_set() {
  local _nsv=""
  if [ -f "$2/state-version" ] && [ ! -L "$2/state-version" ]; then
    { IFS= read -r _nsv <"$2/state-version"; } 2>/dev/null || :
  fi
  _nsv="${_nsv%$'\r'}"
  case "$_nsv" in
    '' | *[!0-9]* | 0?* | ?????????*) _nsv=1 ;;
  esac
  if [ "$_nsv" -lt 1 ]; then
    _nsv=1
  elif [ "$_nsv" -gt "$NS_LAYOUT_VERSION" ]; then
    _nsv="$NS_LAYOUT_VERSION"
  fi
  printf -v "$1" '%s' "$_nsv"
}

# ns_run_name_ok <name> — status 0 for a name a run folder may have: one path segment, not hidden.
ns_run_name_ok() {
  case "$1" in '' | .* | */* | *\\* | *$'\n'*) return 1 ;; esac
  return 0
}

# ns_layout_run_set <var> <state-dir> — the run a per-run key resolves in: NIGHTSHIFT_RUN when it
# names one, else the only run. Status 1 when the name is not a run folder name, when there is no
# run, and when there are several and none is named. A helper inside its shift counts as a run.
# <var> must not begin with _nsr.
ns_layout_run_set() {
  local _nsr_found="" _nsr_n=0 _nsr_line
  if [ -n "${NIGHTSHIFT_RUN-}" ]; then
    ns_run_name_ok "$NIGHTSHIFT_RUN" || return 1
    printf -v "$1" '%s' "$NIGHTSHIFT_RUN"
    return 0
  fi
  while IFS= read -r _nsr_line; do
    [ -n "$_nsr_line" ] || continue
    _nsr_found="$_nsr_line"
    _nsr_n=$((_nsr_n + 1))
  done <<RUNS
$(ns_layout_runs "$2")
RUNS
  [ "$_nsr_n" -eq 1 ] || return 1
  printf -v "$1" '%s' "$_nsr_found"
}

# ns_layout_per_run <state-dir> <key> — status 0 when <key> belongs to one run in that directory's
# layout (its path starts `runs/*/`).
ns_layout_per_run() {
  local _nslp_v _nslp_name
  ns_layout_version_set _nslp_v "$1"
  _nslp_name="_NS_L${_nslp_v}_${2//-/_}"
  case "${!_nslp_name-}" in 'runs/*/'*) return 0 ;; esac
  return 1
}

# ns_layout_run_dir <state-dir> <name> — the folder of the run <name>, relative to the state
# directory. A shift is `runs/<name>`. A helper is `runs/<parent>/helpers/<role>-<item>` when that
# folder exists; a helper folder already at `runs/<name>` still resolves there. Status 1 when
# <name> is not a run folder name or no such folder exists.
ns_layout_run_dir() {
  local _nsd_root="$1" _nsd_name="$2" _nsd_top _nsd_item _nsd_rest _nsd_role _nsd_parent _nsd_nested
  ns_run_name_ok "$_nsd_name" || return 1
  _nsd_top="runs/$_nsd_name"
  if [ -d "$_nsd_root/$_nsd_top" ] && [ ! -L "$_nsd_root/$_nsd_top" ]; then
    printf '%s' "$_nsd_top"
    return 0
  fi
  _nsd_item="${_nsd_name##*-}"
  case "$_nsd_item" in '' | *[!a-z0-9]*) return 1 ;; esac
  _nsd_rest="${_nsd_name%-"$_nsd_item"}"
  _nsd_rest="${_nsd_rest%-}"
  _nsd_role="${_nsd_rest##*-}"
  case "$_nsd_role" in helper | review) ;; *) return 1 ;; esac
  _nsd_parent="${_nsd_rest%-"$_nsd_role"}"
  _nsd_parent="${_nsd_parent%-}"
  ns_run_name_ok "$_nsd_parent" || return 1
  _nsd_nested="runs/$_nsd_parent/helpers/$_nsd_role-$_nsd_item"
  if [ -d "$_nsd_root/$_nsd_nested" ] && [ ! -L "$_nsd_root/$_nsd_nested" ]; then
    printf '%s' "$_nsd_nested"
    return 0
  fi
  return 1
}

# ns_layout_runs <state-dir> — every run name, one per line, in byte order: each folder under
# runs/, and each helper kept inside a shift at runs/<run>/helpers/<role>-<item>/, named
# <run>-<role>-<item>. A name that is both places is listed once.
ns_layout_runs() {
  local _nsu_d _nsu_name _nsu_h _nsu_role_item _nsu_item
  {
    for _nsu_d in "$1"/runs/*/; do
      [ -d "$_nsu_d" ] && [ ! -L "${_nsu_d%/}" ] || continue
      _nsu_d="${_nsu_d%/}"
      _nsu_name="${_nsu_d##*/}"
      ns_run_name_ok "$_nsu_name" || continue
      printf '%s\n' "$_nsu_name"
      for _nsu_h in "$_nsu_d"/helpers/*/; do
        [ -d "$_nsu_h" ] && [ ! -L "${_nsu_h%/}" ] || continue
        _nsu_h="${_nsu_h%/}"
        _nsu_role_item="${_nsu_h##*/}"
        case "$_nsu_role_item" in
          helper-* | review-*) ;;
          *) continue ;;
        esac
        _nsu_item="${_nsu_role_item#*-}"
        case "$_nsu_item" in '' | *[!a-z0-9]*) continue ;; esac
        printf '%s\n' "$_nsu_name-$_nsu_role_item"
      done
    done
  } | _ns_layout_sort_u
}

# One of each line, in byte order. awk, so a hook whose PATH has no sort still answers and
# does not write a shell error onto the host's JSON.
_ns_layout_sort_u() {
  LC_ALL=C awk '
    {
      line = $0
      sub(/\r$/, "", line)
      if (!(line in seen)) {
        seen[line] = 1
        rows[++n] = line
      }
    }
    END {
      for (i = 2; i <= n; i++) {
        key = rows[i]
        j = i - 1
        while (j >= 1 && rows[j] > key) {
          rows[j + 1] = rows[j]
          j--
        }
        rows[j + 1] = key
      }
      for (i = 1; i <= n; i++) print rows[i]
    }
  '
}

# ns_layout_adopt_helpers <state-dir> <parent> — move each helper of <parent> that still sits in
# runs/ into runs/<parent>/helpers/<role>-<item>, so filing the shift files that folder with it.
# A helper already inside the shift is left where it is. Status 1 when a move fails.
ns_layout_adopt_helpers() {
  local _nsa_ns="$1" _nsa_parent="$2" _nsa_h _nsa_rel _nsa_role _nsa_item _nsa_dest
  [ -n "$_nsa_parent" ] || return 0
  while IFS= read -r _nsa_h; do
    [ -n "$_nsa_h" ] || continue
    [ "$(ns_layout_helper_field "$_nsa_ns" "$_nsa_h" parent 2>/dev/null)" = "$_nsa_parent" ] || continue
    _nsa_rel="$(ns_layout_run_dir "$_nsa_ns" "$_nsa_h")" || continue
    case "$_nsa_rel" in "runs/$_nsa_parent/helpers/"*) continue ;; esac
    [ "$_nsa_rel" = "runs/$_nsa_h" ] || continue
    _nsa_role="$(ns_layout_helper_field "$_nsa_ns" "$_nsa_h" role 2>/dev/null)" || _nsa_role=""
    case "$_nsa_role" in review) ;; *) _nsa_role=helper ;; esac
    _nsa_item="$(ns_layout_helper_field "$_nsa_ns" "$_nsa_h" item 2>/dev/null)" || continue
    case "$_nsa_item" in '' | *[!a-z0-9]*) continue ;; esac
    [ "$_nsa_h" = "$_nsa_parent-$_nsa_role-$_nsa_item" ] || continue
    _nsa_dest="$_nsa_ns/runs/$_nsa_parent/helpers/$_nsa_role-$_nsa_item"
    if [ -e "$_nsa_dest" ] || [ -L "$_nsa_dest" ]; then continue; fi
    mkdir -p "${_nsa_dest%/*}" || return 1
    mv "$_nsa_ns/$_nsa_rel" "$_nsa_dest" || return 1
  done <<HELPERS
$(ns_layout_runs "$_nsa_ns")
HELPERS
}

# ns_run_choose <state-dir> [name] — the run a command acts on, exported as NIGHTSHIFT_RUN: <name>
# when given, else the run NIGHTSHIFT_RUN already names, else the only run. Status 1 when the name
# is not a run of this workspace, 2 when there are several runs, or none, and no name; NS_RUN_ERR
# then says which and lists the runs. In a workspace that keeps one shift there is nothing to
# choose: status 0. Sets NS_RUN_ERR for the caller.
# shellcheck disable=SC2034
ns_run_choose() {
  local ns="$1" name="${2:-}" runs r
  NS_RUN_ERR=""
  ns_layout_per_run "$ns" punch-list || return 0
  [ -n "$name" ] || name="${NIGHTSHIFT_RUN-}"
  runs="$(ns_layout_runs "$ns" | tr '\n' ' ')"
  runs="${runs% }"
  if [ -n "$name" ]; then
    if ns_run_name_ok "$name" && ns_layout_run_dir "$ns" "$name" >/dev/null; then
      NIGHTSHIFT_RUN="$name"
      export NIGHTSHIFT_RUN
      return 0
    fi
    NS_RUN_ERR="no run named $name; runs: ${runs:-none}"
    return 1
  fi
  if ns_layout_run_set r "$ns"; then
    NIGHTSHIFT_RUN="$r"
    export NIGHTSHIFT_RUN
    return 0
  fi
  if [ -z "$runs" ]; then
    NS_RUN_ERR="no runs yet; start a plan with ns start-run"
  else
    NS_RUN_ERR="several runs and none named; name one with --run: $runs"
  fi
  return 2
}

# ns_layout_live <state-dir> — status 0 when a shift is armed and has not ended: in the run the
# caller names or the only run, or, in a workspace of several runs with none named, in any of them.
# The cheap check hooks make before they read anything else.
ns_layout_live() {
  local ns="$1" a e r
  if ns_layout_per_run "$ns" punch-list && ! ns_layout_run_set r "$ns"; then
    while IFS= read -r r; do
      [ -n "$r" ] || continue
      NIGHTSHIFT_RUN="$r" ns_layout_live "$ns" && return 0
    done <<RUNS
$(ns_layout_runs "$ns")
RUNS
    return 1
  fi
  ns_layout_set a "$ns" armed
  ns_layout_set e "$ns" ended
  [ -f "$a" ] || return 1
  if [ -f "$e" ] && [ ! -L "$e" ]; then return 1; fi
  return 0
}

# ns_select_session_run <state-dir> <session-id> — which run a hook works on, exported as
# NIGHTSHIFT_RUN when it can be told: a run already named stays named; otherwise the run whose
# session record names this session, and only while that run is armed and has not ended, else the
# one armed run no session has bound yet (the binding probe right after Start). A finished run's
# record is left as it is. With none of those, the resolver's own rule stands: the only run, or no
# run at all, which leaves a hook on a workspace of several runs off every shift.
ns_select_session_run() {
  local ns="$1" sid="$2" r s a line found="" unbound="" n=0
  [ -z "${NIGHTSHIFT_RUN-}" ] || return 0
  ns_layout_per_run "$ns" punch-list || return 0
  while IFS= read -r r; do
    [ -n "$r" ] || continue
    NIGHTSHIFT_RUN="$r" ns_layout_set s "$ns" session || continue
    NIGHTSHIFT_RUN="$r" ns_layout_set a "$ns" armed || continue
    if [ -n "$sid" ] && [ -f "$s" ] && [ ! -L "$s" ]; then
      line=""
      IFS= read -r line <"$s" || :
      # A finished run keeps its session record. It counts only while it is still the live run.
      if [ "${line%$'\r'}" = "$sid" ] && NIGHTSHIFT_RUN="$r" ns_layout_live "$ns"; then
        found="$r"
        break
      fi
    fi
    if [ -f "$a" ] && [ ! -e "$s" ] && [ ! -L "$s" ]; then
      unbound="$r"
      n=$((n + 1))
    fi
  done <<RUNS
$(ns_layout_runs "$ns")
RUNS
  [ -n "$found" ] || [ "$n" -ne 1 ] || found="$unbound"
  [ -n "$found" ] || return 0
  NIGHTSHIFT_RUN="$found"
  export NIGHTSHIFT_RUN
}

# ns_layout_helper_field <state-dir> <run> <field> — one `field=value` line of <run>'s helper record:
# `parent`, the run that started it, and `item`, the punch-list item it works. Status 1 when the run
# is no helper or the record has no such line.
ns_layout_helper_field() {
  local _nslh_f _nslh_line _nslh_dir
  ns_layout_rel_at _nslh_f "$NS_LAYOUT_VERSION" helper || return 1
  _nslh_dir="$(ns_layout_run_dir "$1" "$2")" || return 1
  _nslh_f="$1/$_nslh_dir/${_nslh_f#runs/\*/}"
  [ -f "$_nslh_f" ] && [ ! -L "$_nslh_f" ] || return 1
  while IFS= read -r _nslh_line || [ -n "$_nslh_line" ]; do
    _nslh_line="${_nslh_line%$'\r'}"
    case "$_nslh_line" in "$3="?*) printf '%s' "${_nslh_line#*=}"; return 0 ;; esac
  done <"$_nslh_f"
  return 1
}

# ns_layout_helper_parent_set <var> <state-dir> <run> — the run a helper reads its parent's keys
# from: the parent its helper record names, when that is a run folder name; otherwise <run> itself.
# <var> must not begin with _nslp.
ns_layout_helper_parent_set() {
  local _nslp_parent
  _nslp_parent="$(ns_layout_helper_field "$2" "$3" parent)" && ns_run_name_ok "$_nslp_parent" ||
    _nslp_parent="$3"
  printf -v "$1" '%s' "$_nslp_parent"
}

# ns_layout_rel_set <var> <state-dir> <key> [instance] — the path of <key> relative to the state
# directory, in that directory's layout. A per-run key (`runs/*/…`) takes its run from
# ns_layout_run_set, or `.unnamed` when no single run is named, and a key the table marks `parent`
# resolves in a helper run's parent; <instance> fills the remaining `*` of a family such as usage-*. Status 1 for a key this layout does not have. <var> must not begin
# with _nsl or __nsl.
ns_layout_rel_set() {
  local __nsl_v __nsl_name __nsl_rel __nsl_run __nsl_dir
  ns_layout_version_set __nsl_v "$2"
  __nsl_name="_NS_L${__nsl_v}_${3//-/_}"
  __nsl_rel="${!__nsl_name-}"
  [ -n "$__nsl_rel" ] || return 1
  case "$__nsl_rel" in
    'runs/*/'*)
      ns_layout_run_set __nsl_run "$2" || __nsl_run=.unnamed
      case "$NS_LAYOUT_PARENT_KEYS" in *" $3 "*) ns_layout_helper_parent_set __nsl_run "$2" "$__nsl_run" ;; esac
      if [ "$__nsl_run" != .unnamed ] && __nsl_dir="$(ns_layout_run_dir "$2" "$__nsl_run")"; then
        __nsl_rel="$__nsl_dir/${__nsl_rel#runs/\*/}"
      else
        __nsl_rel="runs/$__nsl_run/${__nsl_rel#runs/\*/}"
      fi
      ;;
  esac
  case "$__nsl_rel" in *'*'*) __nsl_rel="${__nsl_rel/\*/$4}" ;; esac
  printf -v "$1" '%s' "$__nsl_rel"
}

# ns_layout_rel_at <var> <version> <key> — the path <key> had in layout <version>, relative to the
# state directory, for code that must still find a file an older layout left behind. Status 1
# when that layout had no such key.
ns_layout_rel_at() {
  local __nsl_name __nsl_rel
  __nsl_name="_NS_L${2}_${3//-/_}"
  __nsl_rel="${!__nsl_name-}"
  [ -n "$__nsl_rel" ] || return 1
  printf -v "$1" '%s' "$__nsl_rel"
}

# ns_layout_set <var> <state-dir> <key> [instance] — the absolute path of <key>.
ns_layout_set() {
  local _nsl_path
  ns_layout_rel_set _nsl_path "$2" "$3" "${4-}" || return 1
  printf -v "$1" '%s/%s' "$2" "$_nsl_path"
}

# ns_layout_path <state-dir> <key> [instance] — print the absolute path of <key>.
ns_layout_path() {
  local _nsl_out
  ns_layout_set _nsl_out "$@" || return 1
  printf '%s' "$_nsl_out"
}

# ns_layout_name <state-dir> <key> — a state file as a message names it, `.nightshift/<path>` in
# that directory's layout.
ns_layout_name() {
  local _nsl_rel
  ns_layout_rel_set _nsl_rel "$1" "$2" || _nsl_rel="$2"
  printf '.nightshift/%s' "$_nsl_rel"
}

# The table is read once, whether the library or a hook loaded this file first.
if [ -z "${NS_LAYOUT_ROWS:-}" ]; then
  _ns_layout_dir="${BASH_SOURCE[0]%/*}"
  [ "$_ns_layout_dir" != "${BASH_SOURCE[0]}" ] || _ns_layout_dir=.
  _ns_layout_load "$_ns_layout_dir/state-layout.tsv"
  unset _ns_layout_dir
fi
