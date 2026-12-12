#!/usr/bin/env bash
# Moving a workspace's state into the current layout.
#
# The layout table is the whole plan. Every file found at an earlier path of a key moves to that
# key's current path, whichever layout the workspace started in, so one routine serves a legacy
# workspace, a version-1 one, a move that was cut short and a folder somebody tidied by hand; a
# second run finds nothing to do. A later layout change adds rows to the table, never a step here.
#
# ns_migrate_plan prints the plan as records and changes nothing; ns_migrate_apply computes the
# same plan and performs it. Nothing is deleted or overwritten: a file moves only onto a path that
# is empty, a copy already there with the same bytes is left where it is, and a destination that
# holds anything else refuses the whole run by name. The state-version marker is written last, so
# a run that stops part way is finished by running it again. Links are written again through
# migrate-links.awk, and so are old paths written as plain text in the punch list, the parking lot
# and the snag log.
#
# Callers: migrate-state, and Doctor and Setup to describe the move. Never a hook, Start, Status,
# Archive or recovery.

_ns_migrate_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_migrate_dir" != "${BASH_SOURCE[0]}" ] || _ns_migrate_dir=.
NS_MIGRATE_LINKS_AWK="$_ns_migrate_dir/migrate-links.awk"
NS_MIGRATE_JSON_AWK="$_ns_migrate_dir/rules-read.awk"
NS_MIGRATE_SCHEMA_PREVIOUS="$_ns_migrate_dir/rules-schema-previous.txt"
NS_MIGRATE_RULES_TEMPLATE="$_ns_migrate_dir/../config/nightshift-rules-template.json"
# The awk programs the migration runs, beside this file.
NS_MIGRATE_LIB="$_ns_migrate_dir"
unset _ns_migrate_dir

_NS_MIG_TAB="$(printf '\t')"

# The run folder a move into a per-run layout fills in, set by ns_migrate_plan; empty until then,
# and empty in a workspace whose runs/ already holds several runs, where _NS_MIGRATE_SEVERAL is 1.
_NS_MIGRATE_RUN=""
_NS_MIGRATE_SEVERAL=0

# _ns_migrate_cur <var> <key> — <key>'s path in the current layout, relative, with the run folder
# this migration moves into written where the layout has `runs/*/`. Status 1 for a key the current
# layout does not have. <var> must not begin with _nsmc.
_ns_migrate_cur() {
  local _nsmc_rel
  ns_layout_rel_at _nsmc_rel "$NS_LAYOUT_VERSION" "$2" || return 1
  case "$_nsmc_rel" in
    'runs/*/'*) _nsmc_rel="runs/${_NS_MIGRATE_RUN:-*}/${_nsmc_rel#runs/\*/}" ;;
  esac
  printf -v "$1" '%s' "$_nsmc_rel"
}

# _ns_migrate_run_name <workspace> — the run folder a workspace's live shift moves into: the only
# run folder when there is one, so a move cut short is finished in the same place; otherwise the
# name runs.layout gives the shift, from its punch-list title, its id and today's date. Status 1
# when runs/ already holds several runs.
_ns_migrate_run_name() {
  local ws="$1" ns n=0 r one="" p title="" id
  ns="$ws/.nightshift"
  while IFS= read -r r; do
    [ -n "$r" ] || continue
    n=$((n + 1))
    one="$r"
  done <<RUNS
$(ns_layout_runs "$ns")
RUNS
  [ "$n" -le 1 ] || return 1
  if [ "$n" -eq 1 ]; then
    printf '%s' "$one"
    return 0
  fi
  while IFS= read -r p; do
    case "$p" in '' | *'*'*) continue ;; esac
    if [ -f "$ns/$p" ] && [ ! -L "$ns/$p" ]; then
      title="$(ns_shift_name "$ns/$p")"
      break
    fi
  done <<ROWS
$(_ns_migrate_rows punch-list)
ROWS
  id="$(ns_ended_field "$ws" shiftId 2>/dev/null)"
  # Naming the run reads runs.layout. That read must not copy the rules file into the run
  # directory: the copy is not part of the plan, and a preview would no longer change nothing.
  ns_named_base "$(NS_RULES_NO_COPY=1 ns_runs_layout "$ws")" "$(date +%Y-%m-%d)" "${id:-unknown}" "$title"
}

# Every key that names a file or directory, table order.
_ns_migrate_keys() {
  printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' '$4 != "field" && $4 != "retired" && $4 != "stray" && !seen[$1]++ { print $1 }'
}

# _ns_migrate_index — every key's paths, oldest first, read from the layout table in one pass and
# kept in _NSMR_<key> variables (hyphens as underscores), so a lookup reads a variable instead of
# scanning the table. Rebuilt only when the table changes.
_ns_migrate_index() {
  local key path var
  [ "${_NS_MIGRATE_INDEX_OF-}" != "$NS_LAYOUT_ROWS" ] || return 0
  for var in ${_NS_MIGRATE_INDEX_VARS-}; do unset "$var"; done
  _NS_MIGRATE_INDEX_VARS=""
  while IFS="$_NS_RULES_TAB" read -r key path; do
    [ -n "$key" ] || continue
    var="_NSMR_${key//-/_}"
    case " $_NS_MIGRATE_INDEX_VARS " in *" $var "*) ;; *) _NS_MIGRATE_INDEX_VARS="$_NS_MIGRATE_INDEX_VARS $var" ;; esac
    printf -v "$var" '%s%s\n' "${!var-}" "$path"
  done <<ROWS
$(printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' '{ print $1 "\t" $3 }')
ROWS
  _NS_MIGRATE_INDEX_OF="$NS_LAYOUT_ROWS"
}

# _ns_migrate_rows <key> — every path <key> has had, oldest first.
_ns_migrate_rows() {
  local var="_NSMR_${1//-/_}"
  _ns_migrate_index
  printf '%s' "${!var-}"
}

# _ns_migrate_field_keys <kind> — the field or retired keys, table order.
_ns_migrate_field_keys() {
  printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' -v kind="$1" '$4 == kind && !seen[$1]++ { print $1 }'
}

# _ns_migrate_entry <ns> <rel> — status 0 when something, even a dangling link, is at <rel>.
_ns_migrate_entry() {
  [ -e "$1/$2" ] || [ -L "$1/$2" ]
}

# _ns_migrate_concrete <ns> <path> — a table path as this migration sees it, one per line: a file of
# one run names the run the move goes into, or, in a workspace of several runs, each run in turn.
# Prints nothing when there is no run, so a check skips the row.
_ns_migrate_concrete() {
  local r d
  case "$2" in
    'runs/*/'*)
      if [ -n "${_NS_MIGRATE_RUN:-}" ]; then
        printf 'runs/%s/%s\n' "$_NS_MIGRATE_RUN" "${2#runs/\*/}"
      elif [ "$_NS_MIGRATE_SEVERAL" -eq 1 ]; then
        while IFS= read -r r; do
          [ -n "$r" ] || continue
          d="$(ns_layout_run_dir "$1" "$r")" || continue
          printf '%s/%s\n' "$d" "${2#runs/\*/}"
        done <<RUNS
$(ns_layout_runs "$1")
RUNS
      fi
      ;;
    *) printf '%s\n' "$2" ;;
  esac
}

# _ns_migrate_concrete_rows <ns> <key> — every path <key> has had, each as _ns_migrate_concrete
# sees it.
_ns_migrate_concrete_rows() {
  local p
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    _ns_migrate_concrete "$1" "$p"
  done <<ROWS
$(_ns_migrate_rows "$2")
ROWS
}

# _ns_migrate_leftover <ns> <key> <cur> <version> — the first file found at an earlier path of a
# per-run key, outside runs/. In a workspace of several runs it has no single run to move into.
_ns_migrate_leftover() {
  local ns="$1" p e
  while IFS= read -r p; do
    if [ -z "$p" ] || [ "$p" = "$3" ]; then continue; fi
    case "$p" in runs/*) continue ;; esac
    case "$p" in
      *'*'*)
        # shellcheck disable=SC2231 # the family is a pattern on purpose
        for e in "$ns"/$p; do
          if _ns_migrate_entry "$ns" "${e#"$ns"/}" && ! _ns_migrate_claimed "${e#"$ns"/}" "$2" "$4"; then
            printf '%s' "${e#"$ns"/}"
            return 0
          fi
        done
        ;;
      *)
        if _ns_migrate_entry "$ns" "$p" && ! _ns_migrate_claimed "$p" "$2" "$4"; then
          printf '%s' "$p"
          return 0
        fi
        ;;
    esac
  done <<ROWS
$(_ns_migrate_rows "$2")
ROWS
}

# _ns_migrate_carry — `old<TAB>new` for every earlier path of every key, from the table: where a
# link written against any layout lands once each file is in its current place.
_ns_migrate_carry() {
  local key cur p
  while IFS= read -r key; do
    [ -n "$key" ] || continue
    _ns_migrate_cur cur "$key" || continue
    case "$cur" in *'*'*) continue ;; esac
    while IFS= read -r p; do
      if [ -z "$p" ] || [ "$p" = "$cur" ]; then continue; fi
      printf '%s\t%s\n' "$p" "$cur"
    done <<ROWS
$(_ns_migrate_rows "$key")
ROWS
  done <<KEYS
$(_ns_migrate_keys)
KEYS
}

# _ns_migrate_canon <ns> <rel> <carry> — a Markdown file with every relative link written as the
# state path it names, so a copy written from another directory reads the same.
_ns_migrate_canon() {
  local dir=""
  case "$2" in */*) dir="${2%/*}" ;; esac
  NS_MIG_EXISTS="" NS_MIG_MOVES="$3" NS_MIG_ROOT="$1" \
    awk -v dir="$dir" -v olddirs="" -v mode=canon -f "$NS_MIGRATE_LINKS_AWK" <"$1/$2"
}

# _ns_migrate_carried <moves> <from> <to> — status 0 when a folder move already planned takes <from>
# to <to>: a file inside a folder that moves whole goes with it and needs no move of its own.
_ns_migrate_carried() {
  local line src dst
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    src="${line%%"$_NS_MIG_TAB"*}"
    dst="${line#*"$_NS_MIG_TAB"}"
    case "$2" in
      "$src"/*) [ "$3" = "$dst${2#"$src"}" ] && return 0 ;;
    esac
  done <<MOVES
$1
MOVES
  return 1
}

# _ns_migrate_landing <moves> <to> — the path whose planned move puts something at <to>: the source
# of a move to <to> itself, or the file a planned folder move carries there. Empty when no planned
# move reaches <to>.
_ns_migrate_landing() {
  local line src dst
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    src="${line%%"$_NS_MIG_TAB"*}"
    dst="${line#*"$_NS_MIG_TAB"}"
    case "$2" in
      "$dst") printf '%s' "$src"; return 0 ;;
      "$dst"/*) printf '%s%s' "$src" "${2#"$dst"}"; return 0 ;;
    esac
  done <<MOVES
$1
MOVES
}

# _ns_migrate_claimed <path> <key> <version> — status 0 when <path> is the current path of a
# different key that this workspace's version already uses. A file there belongs to that key.
# A workspace still on an older layout has not grown the key, so the same path is still an
# earlier file of <key> and still moves.
_ns_migrate_claimed() {
  local path="$1" key="$2" ver="$3" other cur since
  case "$ver" in '' | *[!0-9]*) return 1 ;; esac
  while IFS= read -r other; do
    [ -n "$other" ] && [ "$other" != "$key" ] || continue
    _ns_migrate_cur cur "$other" || continue
    [ "$cur" = "$path" ] || continue
    since="$(printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' -v k="$other" -v lim="$NS_LAYOUT_VERSION" '
      $1 == k && $2 + 0 <= lim + 0 && $2 + 0 >= best { best = $2 + 0 }
      END { if (best != "") print best + 0 }
    ')"
    [ -n "$since" ] && [ "$ver" -ge "$since" ] && return 0
  done <<KEYS
$(_ns_migrate_keys)
KEYS
  return 1
}

# _ns_migrate_judge <ns> <from> <to> <carry> — how one earlier path meets its current path: move,
# same (its content is already there, a Markdown file's links read from where each copy sits),
# empty (an empty directory is left behind), or conflict.
_ns_migrate_judge() {
  local ns="$1" src="$1/$2" dst="$1/$3" parent
  parent="${dst%/*}"
  while [ "$parent" != "$ns" ] && [ -n "$parent" ]; do
    if { [ -e "$parent" ] || [ -L "$parent" ]; } && { [ ! -d "$parent" ] || [ -L "$parent" ]; }; then
      printf 'conflict'
      return 0
    fi
    parent="${parent%/*}"
  done
  if ! _ns_migrate_entry "$ns" "$3"; then
    printf 'move'
  elif [ -f "$src" ] && [ ! -L "$src" ] && [ -f "$dst" ] && [ ! -L "$dst" ] && cmp -s "$src" "$dst"; then
    printf 'same'
  elif [ -f "$src" ] && [ ! -L "$src" ] && [ -f "$dst" ] && [ ! -L "$dst" ] \
    && case "$2$3" in *.md*.md) true ;; *) false ;; esac \
    && [ "$(_ns_migrate_canon "$ns" "$2" "$4")" = "$(_ns_migrate_canon "$ns" "$3" "$4")" ]; then
    printf 'same'
  elif [ -d "$src" ] && [ ! -L "$src" ] && [ -d "$dst" ] && [ -z "$(ls -A "$src" 2>/dev/null)" ]; then
    printf 'empty'
  else
    printf 'conflict'
  fi
}

# _ns_migrate_json <mode> <file> [key] [value] — the bundled JSON reader in one of its modes. A
# document it cannot read prints nothing and fails: the reader's own error line is not a value.
_ns_migrate_json() {
  local out
  out="$(LC_ALL=C awk -v mode="$1" -v key="${3-}" -v value="${4-}" -f "$NS_MIGRATE_JSON_AWK" <"$2" 2>/dev/null)" || return 1
  [ -z "$out" ] || printf '%s\n' "$out"
}

# _ns_migrate_schema <ns> — a `schema` record when the rules file's $schema is a URL an earlier
# plugin wrote, before the schema moved; nothing otherwise. The current URL is the template's.
_ns_migrate_schema() {
  local ns="$1" rel cur want old
  _ns_migrate_cur rel rules || return 0
  if [ ! -f "$ns/$rel" ] || [ -L "$ns/$rel" ]; then return 0; fi
  cur="$(_ns_migrate_json canonat "$ns/$rel" "\$schema")"
  [ -n "$cur" ] || return 0
  want="$(_ns_migrate_json canonat "$NS_MIGRATE_RULES_TEMPLATE" "\$schema")"
  want="${want#\"}"
  want="${want%\"}"
  [ -n "$want" ] || return 0
  while IFS= read -r old; do
    old="${old%$'\r'}"
    [ -n "$old" ] || continue
    if [ "$cur" = "\"$old\"" ]; then
      printf 'schema\t%s\t%s\t%s\n' "$rel" "$old" "$want"
      return 0
    fi
  done <"$NS_MIGRATE_SCHEMA_PREVIOUS"
  return 0
}

# _ns_migrate_live_file <ns> <key> — where a file key sits right now, relative: its current path
# when that exists, else the first earlier one that does. Empty when neither does.
_ns_migrate_live_file() {
  local cur p
  _ns_migrate_cur cur "$2"
  if _ns_migrate_entry "$1" "$cur"; then
    printf '%s' "$cur"
    return 0
  fi
  while IFS= read -r p; do
    if [ -z "$p" ] || [ "$p" = "$cur" ]; then continue; fi
    if _ns_migrate_entry "$1" "$p"; then
      printf '%s' "$p"
      return 0
    fi
  done <<EOF
$(_ns_migrate_rows "$2")
EOF
}

# ns_migrate_plan <workspace> — the plan as records, one per line, tab separated:
#   state <version>                  where the workspace starts
#   refuse <reason>                  the run cannot apply until this is resolved
#   move <from> <to>                 a rename onto an empty path
#   leave <from> <to> same|empty     already done: the same content, or an empty directory, stay put
#   conflict <from> <to> [why]       a destination that holds something else
#   rename <file> <from> <to>        a settings block that moves to its current name
#   drop <file> <from> <to>          an earlier block whose value is already under its current name
#   retire <file> <path>             a setting no version reads any more
#   link <file> <old> <new>          a relative link written again so it resolves
#   relink <file> <old> <new>        a link to a file this plan moves, written to its new place
#   path <file> <old> <new>          a plain-text path in the punch list, parking lot or snag log
#   ignore <file> <line>             a line the receipts repository needs to leave run/ out
#   unknown <path>                   something that is not a Nightshift file, left in place
#   stray <path>                     a file an earlier plugin wrote by mistake, left in place
#   note <text>                      what the owner should know about a move
#   marker <from> <to>               the state-version written last
# Status 0 printed · 2 no usable state directory.
ns_migrate_plan() {
  local ws="$1" ns kind ver key cur p prefix suffix parent lead name inst to verdict groups land
  local moves="" work armed pid start fields file fkey fcur fold oldv newv doc line key2
  local archive_root f rel d known strays carry
  ns="$ws/.nightshift"
  kind="$(ns_state_kind "$ws")"
  case "$kind" in
    absent)
      printf 'refuse\tno .nightshift/ at %s - run Setup first\n' "$ws"
      return 2
      ;;
    future | malformed)
      printf 'refuse\t%s\n' "$(ns_state_refuse_message "$kind")"
      return 2
      ;;
  esac
  ver="$(ns_state_version "$ws")"
  printf 'state\t%s\n' "$ver"
  # Built here, outside the $(...) lookups below, so each of them reads it instead of rebuilding it.
  _ns_migrate_index
  _NS_MIGRATE_RUN=""
  _NS_MIGRATE_SEVERAL=0
  if ns_layout_rel_at p "$NS_LAYOUT_VERSION" punch-list && case "$p" in 'runs/*/'*) true ;; *) false ;; esac; then
    if ! _NS_MIGRATE_RUN="$(_ns_migrate_run_name "$ws")"; then
      _NS_MIGRATE_RUN=""
      _NS_MIGRATE_SEVERAL=1
    fi
  fi

  # Nothing moves under a running shift, a live watchman or a held lock: each of them may be
  # writing to a path this is about to take away.
  armed=0
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    if [ -f "$ns/$p" ] && [ "$armed" -eq 0 ]; then
      printf 'refuse\tthe shift is armed (%s) - clock out, or run Reset, first\n' "$p"
      armed=1
    fi
  done <<EOF
$(_ns_migrate_concrete_rows "$ns" armed)
EOF
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    if [ ! -f "$ns/$p" ] || [ -L "$ns/$p" ]; then continue; fi
    fields="$(ns_watchman_pidfile_read "$ns/$p" 2>/dev/null || true)"
    pid="${fields%%$'\t'*}"
    fields="${fields#*$'\t'}"
    start="${fields%%$'\t'*}"
    case "$pid" in '' | *[!0-9]*) continue ;; esac
    if ns_recorded_process "$pid" "$start"; then
      printf 'refuse\ta watchman is running (pid %s, %s) - stop it with Stop or Reset first\n' "$pid" "$p"
    fi
  done <<EOF
$(_ns_migrate_concrete_rows "$ns" watchman)
EOF
  for key in lock lease-lock; do
    while IFS= read -r p; do
      [ -n "$p" ] || continue
      if _ns_migrate_entry "$ns" "$p"; then
        printf 'refuse\ta lock is held (%s) - let the operation finish, or run Reset if nothing is running\n' "$p"
      fi
    done <<EOF
$(_ns_migrate_concrete_rows "$ns" "$key")
EOF
  done

  # Every file found at an earlier path of its key, bound for its current one.
  carry="$(_ns_migrate_carry)"
  while IFS= read -r key; do
    [ -n "$key" ] || continue
    _ns_migrate_cur cur "$key" || continue
    # Several runs leave no single run for a per-run file still at an earlier path: it stays, named.
    if [ "$_NS_MIGRATE_SEVERAL" -eq 1 ]; then
      case "$cur" in
        'runs/*/'*)
          p="$(_ns_migrate_leftover "$ns" "$key" "$cur" "$ver")"
          [ -z "$p" ] || printf 'note\t%s stays: runs/ holds several runs, so it has no single run to move into\n' "$p"
          continue
          ;;
      esac
    fi
    while IFS= read -r p; do
      if [ -z "$p" ] || [ "$p" = "$cur" ]; then continue; fi
      case "$p" in
        *'*'*)
          prefix="${p%%\**}"
          suffix="${p#*\*}"
          parent=""
          lead="$prefix"
          case "$prefix" in */*) parent="${prefix%/*}" lead="${prefix##*/}" ;; esac
          while IFS= read -r name; do
            [ -n "$name" ] || continue
            case "$name" in "$lead"*"$suffix") ;; *) continue ;; esac
            # A family's * never matches a leading dot, as a shell pattern would not.
            if [ -z "$lead" ]; then case "$name" in .*) continue ;; esac; fi
            inst="${name#"$lead"}"
            inst="${inst%"$suffix"}"
            [ -n "$inst" ] || continue
            rel="${parent:+$parent/}$name"
            to="${cur%%\**}$inst${cur#*\*}"
            _ns_migrate_claimed "$rel" "$key" "$ver" && continue
            _ns_migrate_carried "$moves" "$rel" "$to" && continue
            # A destination an earlier planned move fills is judged against what will land there.
            land="$(_ns_migrate_landing "$moves" "$to")"
            verdict="$(_ns_migrate_judge "$ns" "$rel" "${land:-$to}" "$carry")"
            case "$verdict" in
              move) printf 'move\t%s\t%s\n' "$rel" "$to"; moves="$moves$rel$_NS_MIG_TAB$to
" ;;
              same | empty) printf 'leave\t%s\t%s\t%s\n' "$rel" "$to" "$verdict" ;;
              *) printf 'conflict\t%s\t%s\n' "$rel" "$to" ;;
            esac
          done <<NAMES
$(_ns_migrate_ls "$ns${parent:+/$parent}")
NAMES
          ;;
        *)
          _ns_migrate_entry "$ns" "$p" || continue
          _ns_migrate_claimed "$p" "$key" "$ver" && continue
          _ns_migrate_carried "$moves" "$p" "$cur" && continue
          # A destination an earlier planned move fills is judged against what will land there.
          land="$(_ns_migrate_landing "$moves" "$cur")"
          verdict="$(_ns_migrate_judge "$ns" "$p" "${land:-$cur}" "$carry")"
          case "$verdict" in
            move) printf 'move\t%s\t%s\n' "$p" "$cur"; moves="$moves$p$_NS_MIG_TAB$cur
" ;;
            same | empty) printf 'leave\t%s\t%s\t%s\n' "$p" "$cur" "$verdict" ;;
            *) printf 'conflict\t%s\t%s\n' "$p" "$cur" ;;
          esac
          ;;
      esac
    done <<EOF
$(_ns_migrate_rows "$key")
EOF
  done <<EOF
$(_ns_migrate_keys)
EOF

  # Settings blocks under their current names, then settings no version reads. The document is
  # read wherever it sits now and judged as it will be once the renames are made.
  work="$(mktemp -d "${TMPDIR:-/tmp}/ns-migrate.XXXXXX")" || return 2
  while IFS= read -r fkey; do
    [ -n "$fkey" ] || continue
    fold=""
    fcur=""
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      fold="${fold:+$fold }$fcur"
      fcur="$line"
    done <<EOF
$(_ns_migrate_rows "$fkey")
EOF
    file="${fcur%%#*}"
    newv="${fcur#*#}"
    rel="$(_ns_migrate_live_file "$ns" "$file")"
    if [ -z "$rel" ] || [ ! -f "$ns/$rel" ] || [ -L "$ns/$rel" ]; then continue; fi
    _ns_migrate_cur to "$file"
    doc="$work/$file.json"
    [ -f "$doc" ] || cp "$ns/$rel" "$doc" 2>/dev/null || continue
    if ! _ns_migrate_json canon "$doc" >/dev/null; then
      printf 'conflict\t%s\t%s\tis not readable JSON, so its settings cannot be checked\n' "$rel" "$to"
      continue
    fi
    for oldv in $fold; do
      oldv="${oldv#*#}"
      [ -n "$(_ns_migrate_json canonat "$doc" "$oldv")" ] || continue
      if [ -z "$(_ns_migrate_json canonat "$doc" "$newv")" ]; then
        printf 'rename\t%s\t%s\t%s\n' "$to" "$oldv" "$newv"
        _ns_migrate_json renamekey "$doc" "$oldv" "$newv" >"$doc.next" && mv "$doc.next" "$doc"
      elif [ "$(_ns_migrate_json canonat "$doc" "$oldv")" = "$(_ns_migrate_json canonat "$doc" "$newv")" ]; then
        printf 'drop\t%s\t%s\t%s\n' "$to" "$oldv" "$newv"
        _ns_migrate_json dropkey "$doc" "$oldv" >"$doc.next" && mv "$doc.next" "$doc"
      else
        printf 'conflict\t%s\t%s\tholds both %s and %s with different values\n' "$rel" "$to" "$oldv" "$newv"
      fi
    done
  done <<EOF
$(_ns_migrate_field_keys field)
EOF
  while IFS= read -r key2; do
    [ -n "$key2" ] || continue
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      file="${line%%#*}"
      p="${line#*#}"
      doc="$work/$file.json"
      if [ ! -f "$doc" ]; then
        rel="$(_ns_migrate_live_file "$ns" "$file")"
        if [ -z "$rel" ] || [ ! -f "$ns/$rel" ] || [ -L "$ns/$rel" ]; then continue; fi
        cp "$ns/$rel" "$doc" 2>/dev/null || continue
      fi
      [ -n "$(_ns_migrate_json canonat "$doc" "$p")" ] || continue
      _ns_migrate_cur to "$file"
      printf 'retire\t%s\t%s\n' "$to" "$p"
    done <<EOF
$(_ns_migrate_rows "$key2")
EOF
  done <<EOF
$(_ns_migrate_field_keys retired)
EOF
  rm -rf "$work"

  # Links that would stop resolving once the moves are made, written again so they do, and old
  # paths written as plain text in the punch list, the parking lot and the snag log.
  _ns_migrate_links "$ws" "$moves" plan

  # A plan record left in staging by a run that took its plan with it joins that run.
  _ns_migrate_plan_records "$ws"

  # The receipts repository leaves the runtime's directory out, as Setup writes it: anchored, so
  # the run records filed under each archive folder stay in.
  _ns_migrate_cur f gitignore
  if _ns_migrate_cur d run && [ -f "$ns/$f" ] && [ ! -L "$ns/$f" ] \
    && ! grep -qxF "/$d/" "$ns/$f" 2>/dev/null; then
    printf 'ignore\t%s\t/%s/\n' "$f" "$d"
  fi

  # A rules file written before the schema moved points its $schema at the old URL; it is written
  # again so an editor keeps validating the file.
  _ns_migrate_schema "$ns"

  # Anything this layout has no name for stays where it is, and is named so nothing is a surprise.
  # The policy read would copy rules into the run directory. That copy is not part of the plan.
  archive_root="$(NS_RULES_NO_COPY=1 ns_archive "$ws" root)"
  [ -n "$archive_root" ] || _ns_migrate_cur archive_root archive
  known="$(printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' '$4 != "field" && $4 != "retired" && $4 != "stray" { print $3 }')"
  strays="$(printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' '$4 == "stray" { print $3 }')"
  groups="$(printf '%s' "$NS_LAYOUT_ROWS" | awk -F '\t' '$4 == "group" { print $3 }')"
  while IFS= read -r rel; do
    [ -n "$rel" ] || continue
    [ "$rel" != "$archive_root" ] || continue
    if _ns_migrate_known "$rel" "$strays"; then
      printf 'stray\t%s\n' "$rel"
      continue
    fi
    _ns_migrate_known "$rel" "$known" || { printf 'unknown\t%s\n' "$rel"; continue; }
    # A folder that holds only other keys: anything else inside it is named too.
    if [ -d "$ns/$rel" ] && [ ! -L "$ns/$rel" ] && _ns_migrate_known "$rel" "$groups"; then
      while IFS= read -r f; do
        [ -n "$f" ] || continue
        _ns_migrate_known "$rel/$f" "$known" || printf 'unknown\t%s\n' "$rel/$f"
      done <<NAMES
$(_ns_migrate_ls "$ns/$rel")
NAMES
    fi
  done <<NAMES
$(_ns_migrate_ls "$ns")
NAMES

  _ns_migrate_cur d scheduled-log
  case "$moves" in
    *"$_NS_MIG_TAB$d
"*)
      printf 'note\ta schedule registered before this move still appends to scheduled.log; print it again with Schedule\n' ;;
  esac
  _ns_migrate_cur f receipts-repo
  if [ -d "$ns/$f" ] && [ -n "$moves" ]; then
    printf 'note\tthe receipts repository shows each move once you commit; run/ is left out of it from now on\n'
  fi
  if [ "$kind" = legacy ]; then
    printf 'marker\t%s\t%s\n' "$ver" "$NS_STATE_VERSION"
  fi
  return 0
}

# _ns_migrate_plan_records <workspace> — a move record for each plan record still in staging whose
# plan has left it: into the live run its last `started` line names, or into the one archive folder
# that holds that run's filed page, plus a relink record for the run page that links to it. A record
# whose run has no single such folder stays, and is named.
_ns_migrate_plan_records() {
  local ws="$1" ns="$1/.nightshift" dir to plans page_rel root f key run rdir dest page old n cand found
  ns_layout_rel_at dir "$NS_LAYOUT_VERSION" plan-records || return 0
  ns_layout_rel_at to "$NS_LAYOUT_VERSION" run-plan-record || return 0
  ns_layout_rel_at plans "$NS_LAYOUT_VERSION" plans || return 0
  ns_layout_rel_at page_rel "$NS_LAYOUT_VERSION" run-page || return 0
  [ -d "$ns/$dir" ] && [ ! -L "$ns/$dir" ] || return 0
  root="$(NS_RULES_NO_COPY=1 ns_archive "$ws" root)"
  [ -n "$root" ] || _ns_migrate_cur root archive
  for f in "$ns/$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    key="${f##*/}"
    key="${key%.md}"
    # A plan still staged keeps its record beside it.
    if _ns_migrate_entry "$ns" "$plans/$key.md"; then continue; fi
    run="$(ns_plan_record_run "$f")" || continue
    ns_run_name_ok "$run" || continue
    if rdir="$(ns_layout_run_dir "$ns" "$run")" && [ -d "$ns/$rdir" ]; then
      dest="$rdir/${to#runs/\*/}"
      page="$rdir/${page_rel#runs/\*/}"
    else
      n=0
      found=""
      case "$root" in /* | ../* | */../* | ..) ;; *)
        for cand in "$ns/$root"/*/runs/"$run"/"${page_rel#runs/\*/}"; do
          [ -f "$cand" ] && [ ! -L "$cand" ] || continue
          n=$((n + 1))
          found="${cand#"$ns"/}"
        done
        ;;
      esac
      if [ "$n" -ne 1 ]; then
        printf 'note\t%s/%s.md stays: run %s has no single live or filed folder to take it\n' "$dir" "$key" "$run"
        continue
      fi
      page="$found"
      dest="${found%/*}/${to#runs/\*/}"
    fi
    case "$(_ns_migrate_judge "$ns" "$dir/$key.md" "$dest" "")" in
      move) printf 'move\t%s\t%s\n' "$dir/$key.md" "$dest" ;;
      same) printf 'leave\t%s\t%s\tsame\n' "$dir/$key.md" "$dest"; continue ;;
      *) printf 'conflict\t%s\t%s\n' "$dir/$key.md" "$dest"; continue ;;
    esac
    [ -f "$ns/$page" ] && [ ! -L "$ns/$page" ] || continue
    old="$(ns_relative_path "$ns/${page%/*}" "$f")"
    if grep -qF "]($old)" "$ns/$page"; then
      printf 'relink\t%s\t%s\t%s\n' "$page" "$old" "$(ns_relative_path "$ns/${page%/*}" "$ns/$dest")"
    fi
  done
}

# _ns_migrate_ls <dir> — the names in a directory, dot names included, one per line in byte order,
# so both runtimes list a directory the same way whatever the locale.
_ns_migrate_ls() {
  local e
  for e in "$1"/* "$1"/.[!.]* "$1"/..?*; do
    [ -e "$e" ] || [ -L "$e" ] || continue
    printf '%s\n' "${e##*/}"
  done | LC_ALL=C sort
}

# _ns_migrate_known <rel> <known-paths> — status 0 when <rel> is a path some layout gives a key,
# or an instance of a family such as usage-*.
_ns_migrate_known() {
  local rel="$1" p
  while IFS= read -r p; do
    [ -n "$p" ] || continue
    case "$p" in
      *'*'*)
        # shellcheck disable=SC2254 # the family is a pattern on purpose
        case "$rel" in $p) return 0 ;; esac
        ;;
      *) [ "$rel" = "$p" ] && return 0 ;;
    esac
  done <<EOF
$2
EOF
  return 1
}

# _ns_migrate_links <workspace> <moves> <plan|apply> — the Markdown files under the state directory
# with a link that would not resolve once the moves are made, and, in the punch list, the parking
# lot and the snag log, an old path written as plain text. `plan` prints link and path records;
# `apply` rewrites each file in place.
_ns_migrate_links() {
  local ws="$1" moves="$2" mode="$3" ns exists f rel now dir olddirs key cur p out base
  local tmp carry inside textpaths first second third behind
  ns="$ws/.nightshift"
  # A current layout keeps the short names its templates were written with. Plain text is rewritten
  # while the marker is still behind (including a run that already moved the file and stopped before
  # the marker), and when this run is moving the file.
  behind=0
  [ "$(ns_state_kind "$ws")" = current ] || behind=1
  # A link is carried by the table, not by this run's moves: every earlier path of a key reaches
  # its current one, so a run that finishes an interrupted one repoints what the first one moved.
  carry="$(_ns_migrate_carry)"
  # What exists once the moves are made: every path now, carried through the moves.
  exists="$(find "$ns" -mindepth 1 -name .git -prune -o -print 2>/dev/null | while IFS= read -r p; do
    printf '%s\n' "${p#"$ns"/}"
  done | NS_MIG_MOVES="$moves" awk -f "$NS_MIGRATE_LIB/migrate-paths-after.awk" | sort -u)"
  find "$ns" -name .git -prune -o -type f -name '*.md' -print 2>/dev/null | LC_ALL=C sort | while IFS= read -r f; do
    [ -L "$f" ] && continue
    rel="${f#"$ns"/}"
    case "$rel" in *.original.md) continue ;; esac
    now="$(printf '%s\n' "$rel" | NS_MIG_MOVES="$moves" awk -f "$NS_MIGRATE_LIB/migrate-path-after.awk")"
    [ "$mode" = plan ] || now="$rel"
    dir=""
    case "$now" in */*) dir="${now%/*}" ;; esac
    olddirs="$dir"
    case "$rel" in */*) p="${rel%/*}" ;; *) p="" ;; esac
    [ "$p" = "$dir" ] || olddirs="$olddirs$_NS_MIG_TAB$p"
    # A file with a key may have been written in any directory an earlier layout gave it, and so
    # may a file inside a keyed folder (a receipt in receipts/): that folder's earlier paths hold it.
    while IFS= read -r key; do
      [ -n "$key" ] || continue
      _ns_migrate_cur cur "$key" || continue
      case "$now" in
        "$cur") inside="" ;;
        "$cur"/*) inside="${now#"$cur"}" ;;
        *) continue ;;
      esac
      while IFS= read -r p; do
        case "$p" in '' | *'*'*) continue ;; esac
        p="$p$inside"
        case "$p" in */*) p="${p%/*}" ;; *) p="" ;; esac
        case "$_NS_MIG_TAB$olddirs$_NS_MIG_TAB" in *"$_NS_MIG_TAB$p$_NS_MIG_TAB"*) ;; *) olddirs="$olddirs$_NS_MIG_TAB$p" ;; esac
      done <<ROWS
$(_ns_migrate_rows "$key")
ROWS
    done <<KEYS
$(_ns_migrate_keys)
KEYS
    # Only the three records the model reads as the shift's own notes: a path written in any
    # other file is prose the model brings up to date, not a rewrite this can make blindly.
    textpaths=0
    if [ "$behind" -eq 1 ] || [ "$rel" != "$now" ]; then
      for key in punch-list parking-lot snag-log; do
        _ns_migrate_cur cur "$key" || continue
        [ "$now" = "$cur" ] && textpaths=1
      done
    fi
    out="$(NS_MIG_EXISTS="$exists" NS_MIG_MOVES="$carry" NS_MIG_ROOT="$ns" \
      awk -v dir="$dir" -v olddirs="$olddirs" -v mode=plan -v textpaths="$textpaths" -f "$NS_MIGRATE_LINKS_AWK" <"$f")"
    [ -n "$out" ] || continue
    base="${now##*/}"
    if [ "$mode" = plan ]; then
      printf '%s\n' "$out" | while IFS="$_NS_MIG_TAB" read -r first second third; do
        if [ "$first" = plain ] && [ -n "$third" ]; then
          printf 'path\t%s\t%s\t%s\n' "$now" "$second" "$third"
        else
          printf 'link\t%s\t%s\t%s\n' "$now" "$first" "$second"
        fi
      done
      continue
    fi
    tmp="${f%/*}/.$base.migrate.$$"
    if ! NS_MIG_EXISTS="$exists" NS_MIG_MOVES="$carry" NS_MIG_ROOT="$ns" \
      awk -v dir="$dir" -v olddirs="$olddirs" -v mode=apply -v textpaths="$textpaths" -f "$NS_MIGRATE_LINKS_AWK" <"$f" >"$tmp" \
      || ! mv "$tmp" "$f"; then
      rm -f "$tmp"
      return 3
    fi
  done
}

# ns_migrate_render <preview|apply> — the plan records on stdin as lines an owner reads.
ns_migrate_render() {
  awk -F '\t' -v mode="$1" -f "$NS_MIGRATE_LIB/migrate-render.awk"
}

# ns_migrate_offer <plan-file> <preview-command> — the move a plan makes, in one line for Doctor
# and Setup: each file with its old and new path, what else it changes, and the command that
# previews it. Status 1 when the plan changes nothing.
ns_migrate_offer() {
  awk -F '\t' -v cmd="$2" -v version="$NS_STATE_VERSION" -f "$NS_MIGRATE_LIB/migrate-offer.awk" "$1"
}

# ns_migrate_apply <workspace> <plan-file> — perform a plan ns_migrate_plan wrote. The caller has
# checked it holds no refuse or conflict record.
# Return: 0 done · 3 a move or write failed (whatever finished stands; running it again completes it)
ns_migrate_apply() {
  local ws="$1" plan="$2" ns kind a b c d moves="" tmp
  ns="$ws/.nightshift"
  while IFS="$_NS_MIG_TAB" read -r kind a b c; do
    case "$kind" in
      move)
        _ns_migrate_entry "$ns" "$b" && return 3
        mkdir -p "$ns/${b%/*}" 2>/dev/null || [ "${b%/*}" = "$b" ] || return 3
        mv "$ns/$a" "$ns/$b" || return 3
        moves="$moves$a$_NS_MIG_TAB$b
"
        ;;
    esac
  done <"$plan"
  while IFS="$_NS_MIG_TAB" read -r kind a b c; do
    [ "$kind" = relink ] || continue
    tmp="$ns/${a%/*}/.${a##*/}.migrate.$$"
    if ! awk -v o="]($b)" -v n="]($c)" -f "$NS_MIGRATE_LIB/migrate-relink.awk" "$ns/$a" >"$tmp" || [ ! -s "$tmp" ] || ! mv "$tmp" "$ns/$a"; then
      rm -f "$tmp"
      return 3
    fi
  done <"$plan"
  while IFS="$_NS_MIG_TAB" read -r kind a b c; do
    case "$kind" in
      rename | drop | retire)
        tmp="$ns/${a%/*}/.${a##*/}.migrate.$$"
        [ "${a%/*}" != "$a" ] || tmp="$ns/.$a.migrate.$$"
        case "$kind" in
          rename) _ns_migrate_json renamekey "$ns/$a" "$b" "$c" >"$tmp" ;;
          drop | retire) _ns_migrate_json dropkey "$ns/$a" "$b" >"$tmp" ;;
        esac
        if [ ! -s "$tmp" ] || ! mv "$tmp" "$ns/$a"; then
          rm -f "$tmp"
          return 3
        fi
        ;;
    esac
  done <"$plan"
  if grep -q "^link$_NS_MIG_TAB" "$plan" || grep -q "^path$_NS_MIG_TAB" "$plan"; then
    _ns_migrate_links "$ws" "" apply || return 3
  fi
  while IFS="$_NS_MIG_TAB" read -r kind a b c; do
    [ "$kind" = ignore ] || continue
    # A last line without its newline would otherwise run into the one added.
    if [ -s "$ns/$a" ] && [ -n "$(tail -c 1 "$ns/$a")" ]; then
      printf '\n' >>"$ns/$a" || return 3
    fi
    printf '%s\n' "$b" >>"$ns/$a" || return 3
  done <"$plan"
  while IFS="$_NS_MIG_TAB" read -r kind a b c; do
    [ "$kind" = schema ] || continue
    # Only the URL changes, in place, so the owner's layout of the file stands.
    tmp="$ns/.${a##*/}.migrate.$$"
    if ! LC_ALL=C awk -v old="\"$b\"" -v new="\"$c\"" -f "$NS_MIGRATE_LIB/migrate-apply.awk" "$ns/$a" >"$tmp" || [ ! -s "$tmp" ] || ! mv "$tmp" "$ns/$a"; then
      rm -f "$tmp"
      return 3
    fi
  done <"$plan"
  d="$(awk -F '\t' '$1 == "marker" { print $3 }' "$plan")"
  if [ -n "$d" ]; then
    ns_write_state_version "$ws" "$d" || return 3
  fi
  return 0
}
